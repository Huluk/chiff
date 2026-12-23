//! Single notes held by an instrument, recorded one after another at known
//! pitches: the levels of their harmonics once they have built up, how fast
//! they rise and when each harmonic sets in. After Tontreffer's
//! `tool/sound/measure.dart` (`harmonics`, `attack`, `bloom`), in its
//! windows; what differs: the pitch is looked for near the known one, the
//! partials are taken as harmonic, and a note ends where the next begins.

use rustfft::num_complex::Complex;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

use super::audio::Audio;
use super::spectrum::{hann, power_spectrum};
use super::{db, median};
use crate::{Result, fail};

/// Harmonics are measured up to here in Hz, and in high notes further:
/// [`count`].
pub const TOP: f64 = 7000.0;

/// How many harmonics of a note at `hz` are measured: those up to [`TOP`],
/// or 24 where these lie below 20 kHz.
pub fn count(hz: f64) -> usize {
    f64::max(TOP / hz, f64::min(24.0, 20_000.0 / hz)) as usize
}

/// How far a note may lie from its known pitch, as a ratio: a little over
/// half a semitone.
const REACH: f64 = 1.035;

/// One note measured.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Held {
    /// Its pitch in Hz.
    pub hz: f64,
    /// Each of its [`count`] harmonics in dB against the loudest, from 0.4 to
    /// 1 s after the onset; None where none stands clear.
    pub levels: Vec<Option<f64>>,
    /// What lies between the harmonics up to 12 kHz against them, in dB.
    pub noise_db: f64,
    /// Milliseconds from 10 to 90 % of its loudest 10 ms within 0.5 s.
    pub rise_ms: Option<f64>,
    /// When each harmonic first reaches a tenth of its level over 0.3 to
    /// 0.6 s, in ms from the onset; None where none stands clear then.
    pub onsets_ms: Vec<Option<f64>>,
}

/// The notes of `audio`, each from 20 ms before it starts to the next:
/// where the level over 50 ms stays above 5 % of the loudest for at least
/// half a second.
pub fn split(audio: &Audio) -> Vec<Audio> {
    let window = audio.rate as usize / 20;
    let level: Vec<f64> = audio.samples.chunks_exact(window).map(rms).collect();
    let threshold = 0.05 * level.iter().copied().fold(0.0, f64::max);
    let mut starts = Vec::new();
    let mut at = 0;
    for run in level.chunk_by(|a, b| (*a > threshold) == (*b > threshold)) {
        if run[0] > threshold && run.len() >= 10 {
            starts.push((at * window).saturating_sub(audio.rate as usize / 50));
        }
        at += run.len();
    }
    let ends = starts.iter().skip(1).copied().chain([audio.samples.len()]);
    starts
        .iter()
        .zip(ends)
        .map(|(&from, to)| Audio {
            samples: audio.samples[from..to].to_vec(),
            rate: audio.rate,
        })
        .collect()
}

/// `note`, known to be near `hz`, measured.
pub fn measure(note: &Audio, hz: f64) -> Result<Held> {
    let peak = note.samples.iter().fold(0.0f64, |p, v| p.max(v.abs()));
    let onset = note.samples.iter().position(|v| v.abs() >= 0.05 * peak);
    let x = &note.samples[onset.unwrap_or(0)..];
    let at = |seconds: f64| (seconds * f64::from(note.rate)).round() as usize;
    if x.len() < at(1.0) {
        return fail(format!("a note near {hz:.0} Hz shorter than 1 s"));
    }
    let hz = pitch(x, note.rate, hz);
    let (found, noise_db) = harmonics(x, note.rate, hz, 0.4, 1.0);
    let loudest = found.iter().flatten().map(|p| p.power).fold(0.0, f64::max);
    if loudest == 0.0 {
        return fail(format!("no harmonics at {hz:.0} Hz"));
    }
    Ok(Held {
        hz,
        levels: found
            .iter()
            .map(|p| p.as_ref().map(|p| db(p.power / loudest)))
            .collect(),
        noise_db,
        rise_ms: rise(x, note.rate),
        onsets_ms: onsets(x, note.rate, hz),
    })
}

fn rms(x: &[f64]) -> f64 {
    (x.iter().map(|v| v * v).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

/// The peak of the spectrum from 0.05 to 0.55 s near `hz`.
fn pitch(x: &[f64], rate: u32, hz: f64) -> f64 {
    let (from, size) = (rate as isize / 20, rate as usize / 2);
    let padded = (4 * size).next_power_of_two();
    let power = power_spectrum(x, from, size, padded);
    let bin_hz = f64::from(rate) / padded as f64;
    let bins = (hz / REACH / bin_hz) as usize..=(hz * REACH / bin_hz).ceil() as usize;
    bins.max_by(|&a, &b| power[a].total_cmp(&power[b]))
        .map_or(hz, |k| k as f64 * bin_hz)
}

struct Found {
    hz: f64,
    power: f64,
}

/// The harmonics of `x` between `from` and `to` seconds, each the peak near
/// where those found so far place it, those no higher than ten times the
/// median nearby missing; and what lies between them against them in dB.
fn harmonics(x: &[f64], rate: u32, hz: f64, from: f64, to: f64) -> (Vec<Option<Found>>, f64) {
    let size = ((to - from) * f64::from(rate)).round() as usize;
    let start = (from * f64::from(rate)).round() as isize;
    let power = power_spectrum(x, start, size, (4 * size).next_power_of_two());
    let bin_hz = f64::from(rate) / (2 * (power.len() - 1)) as f64;
    let half = (0.04 * hz / bin_hz).ceil() as usize;
    let mut found: Vec<Option<Found>> = Vec::new();
    let (mut weighted, mut weights) = (0.0, 0.0);
    for n in (1..=count(hz)).map(|n| n as f64) {
        let spacing = if found.iter().flatten().count() < 4 {
            hz
        } else {
            weighted / weights
        };
        let lo = ((n * spacing - 0.25 * hz) / bin_hz).floor() as usize;
        let hi = ((n * spacing + 0.25 * hz) / bin_hz).ceil() as usize;
        if hi + half >= power.len() {
            break;
        }
        let peak = (lo..=hi)
            .max_by(|&a, &b| power[a].total_cmp(&power[b]))
            .unwrap_or(lo);
        let nearby = median(&power[lo..=hi]).unwrap_or(0.0);
        found.push((power[peak] > 10.0 * nearby).then(|| Found {
            hz: peak as f64 * bin_hz,
            power: power[peak.saturating_sub(half)..=peak + half].iter().sum(),
        }));
        if let Some(Some(p)) = found.last() {
            weighted += n * p.hz;
            weights += n * n;
        }
    }
    let (mut tone, mut noise) = (0.0, 0.0);
    let top = f64::min(12_000.0, (found.len() as f64 + 0.5) * hz);
    for (k, p) in power.iter().enumerate() {
        let at = k as f64 * bin_hz;
        if (50.0..top).contains(&at) {
            let near = found
                .iter()
                .flatten()
                .any(|f| (at - f.hz).abs() < 0.25 * hz);
            *(if near { &mut tone } else { &mut noise }) += p;
        }
    }
    (found, db(noise / tone))
}

/// Milliseconds in which the level over 5 ms rises from 10 to 90 % of the
/// loudest 10 ms within 0.5 s.
fn rise(x: &[f64], rate: u32) -> Option<f64> {
    let ms = |t: usize| (t as f64 * f64::from(rate) / 1000.0).round() as usize;
    let level = |from: usize, to: usize| rms(&x[ms(from).min(x.len())..ms(to).min(x.len())]);
    let top = (0..50)
        .map(|w| level(10 * w, 10 * w + 10))
        .fold(0.0, f64::max);
    let reach = |share: f64| (0..500).find(|&t| level(t, t + 5) >= share * top);
    Some(reach(0.9)? as f64 - reach(0.1)? as f64)
}

/// When each harmonic first reaches a tenth of its median level over 0.3 to
/// 0.6 s, in ms at the middle of windows of three periods, 20 ms at least.
fn onsets(x: &[f64], rate: u32, hz: f64) -> Vec<Option<f64>> {
    const HOP: f64 = 0.005;
    let rate_hz = f64::from(rate);
    let seconds = f64::max(0.02, 3.0 / hz);
    let window = hann((seconds * rate_hz).round() as usize);
    let (found, _) = harmonics(x, rate, hz, 0.3, 0.6);
    found
        .iter()
        .map(|p| {
            let p = p.as_ref()?;
            let turn: Vec<Complex<f64>> = window
                .iter()
                .enumerate()
                .map(|(i, w)| Complex::from_polar(*w, -TAU * p.hz * i as f64 / rate_hz))
                .collect();
            let levels: Vec<f64> = (0..=120)
                .map(|k| {
                    let from = (f64::from(k) * HOP * rate_hz).round() as usize;
                    let sum: Complex<f64> = x[from.min(x.len())..]
                        .iter()
                        .zip(&turn)
                        .map(|(v, t)| t * v)
                        .sum();
                    db(sum.norm_sqr())
                })
                .collect();
            let steady = median(&levels[60..])?;
            let first = levels.iter().position(|&l| l >= steady - 20.0)?;
            Some(1000.0 * (first as f64 * HOP + seconds / 2.0))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44_100;

    /// Harmonics of `hz` at `levels` dB, all rising over `rise` seconds as
    /// a raised cosine, the third `late` seconds after the others.
    fn note(hz: f64, levels: &[f64], rise: f64, late: f64) -> Vec<f64> {
        let fade = |t: f64| 0.5 - 0.5 * (TAU / 2.0 * (t / rise).clamp(0.0, 1.0)).cos();
        (0..RATE as usize * 3 / 2)
            .map(|i| {
                let t = i as f64 / f64::from(RATE);
                levels
                    .iter()
                    .enumerate()
                    .map(|(k, db)| {
                        let n = (k + 1) as f64;
                        let on = if k == 2 { fade(t - late) } else { fade(t) };
                        0.2 * on * 10f64.powf(db / 20.0) * (TAU * n * hz * t + n).sin()
                    })
                    .sum()
            })
            .collect()
    }

    #[test]
    fn a_scale_splits_into_its_notes() {
        let gap = vec![0.0; RATE as usize / 2];
        let tone = |hz| note(hz, &[0.0, -10.0], 0.05, 0.0);
        let samples = [gap.clone(), tone(200.0), gap.clone(), tone(212.0), gap].concat();
        let notes = split(&Audio {
            samples,
            rate: RATE,
        });
        assert_eq!(notes.len(), 2);
        let found = measure(&notes[1], 210.0).unwrap();
        assert!((found.hz - 212.0).abs() < 0.5, "{}", found.hz);
    }

    #[test]
    fn known_levels_rise_and_delay_read_back() {
        let levels = [0.0, -30.0, -6.0, -40.0, -12.0];
        let audio = Audio {
            samples: note(200.0, &levels, 0.1, 0.06),
            rate: RATE,
        };
        let held = measure(&audio, 203.0).unwrap();
        for (found, want) in held.levels.iter().zip(levels) {
            assert!((found.unwrap() - want).abs() < 0.5, "{found:?} {want}");
        }
        assert!(held.levels[5..].iter().all(|l| l.is_none_or(|l| l < -70.0)));
        let rise = held.rise_ms.unwrap();
        assert!((45.0..90.0).contains(&rise), "{rise}");
        let delay = held.onsets_ms[2].unwrap() - held.onsets_ms[0].unwrap();
        assert!((delay - 60.0).abs() <= 10.0, "{delay}");
        assert!(held.noise_db < -50.0, "{}", held.noise_db);
    }
}
