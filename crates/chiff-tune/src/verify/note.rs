//! What is measured of a sound, and what fails of it.

use super::hearing::{Heard, heard};
use super::loudness::{Loudness, MAX_PEAK};
use crate::measure::audio::Biquad;
use crate::measure::db;
use crate::measure::spectrum::power_spectrum;

/// The loudness chiff sets every note to, in LUFS.
const NOTE_LOUDNESS: f64 = -16.0;

/// What a sound may measure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// How far above note loudness, in LU.
    pub loudness: f64,
    /// How far below it, in LU.
    pub softer: f64,
    /// How long it may take to render, in times the plain tone at C4.
    pub times: f64,
    /// How long it may take to render, in ms.
    pub cap_ms: f64,
    /// The share of frames heard off, see [`Heard::gross`].
    pub gross: f64,
    /// How far off the others may be on average, in cents.
    pub cents: f64,
    /// How far the fundamental may lie below the loudest partial, in dB.
    pub fundamental_db: f64,
    /// How much the brightness may change to the next semitone, in percent.
    pub brightness_step: f64,
    /// How much the fundamental's level may, in dB.
    pub fundamental_step: f64,
}

/// What is measured of a sound.
#[derive(Debug, Clone, PartialEq)]
pub struct Measured {
    /// Its loudness.
    pub loudness: Loudness,
    /// Its highest sample in dBFS.
    pub peak_db: f64,
    /// How it was heard without vibrato.
    pub heard: Heard,
    /// Its fundamental against the loudest of partials 1 to 8, in dB.
    pub fundamental_db: f64,
    /// The mean number of its partials 1 to 16, weighted by their power.
    pub brightness: f64,
    /// What is wrong with its samples.
    pub edges: Vec<String>,
}

/// The first `seconds` of `x`.
pub fn start_of(x: &[f32], rate: u32, seconds: f64) -> &[f32] {
    &x[..x.len().min((seconds * f64::from(rate)).round() as usize)]
}

/// How a sound's pitch is listened to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Listening {
    /// From how many seconds after its first sample that is not 0.
    pub from: f64,
    /// By its fundamental alone: a room of its own can leave one harmonic
    /// so much louder than the others that the detector takes it for the
    /// pitch.
    pub by_fundamental: bool,
    /// Up to how many seconds after its start.
    pub until: f64,
}

impl Default for Listening {
    fn default() -> Listening {
        Listening {
            from: 0.0,
            by_fundamental: false,
            until: 0.8,
        }
    }
}

impl Listening {
    /// How `x` is heard, meant to sound at `hz`.
    pub fn hears(&self, x: &[f32], rate: u32, hz: f64) -> Heard {
        let x = start_of(x, rate, self.until);
        let silent = x.iter().take_while(|s| **s == 0.0).count();
        let from = silent + (self.from * f64::from(rate)).round() as usize;
        let x = &x[from.min(x.len())..];
        if !self.by_fundamental {
            return heard(x, rate, hz);
        }
        let mut low: Vec<f64> = x.iter().map(|&s| f64::from(s)).collect();
        let filter = Biquad::butterworth_low_pass(1.2 * hz, rate);
        filter.run(&mut low);
        filter.run(&mut low);
        let low: Vec<f32> = low.iter().map(|&s| s as f32).collect();
        heard(&low, rate, hz)
    }
}

impl Measured {
    /// `sound` measured, meant to sound at `hz`; its pitch and partials in
    /// `steady`, the same without vibrato, the pitch as `listening` says.
    pub fn of(sound: &[f32], steady: &[f32], rate: u32, hz: f64, listening: Listening) -> Measured {
        let (loudness, peak_db, edges) = levels(sound, rate);
        let partials = partials(steady, rate, hz);
        let loudest = partials.iter().take(8).copied().fold(0.0, f64::max);
        let total: f64 = partials.iter().sum();
        let weighted: f64 = partials
            .iter()
            .zip(1..)
            .map(|(p, n)| p * f64::from(n))
            .sum();
        Measured {
            loudness,
            peak_db,
            heard: listening.hears(steady, rate, hz),
            fundamental_db: db(partials.first().copied().unwrap_or(0.0) / loudest),
            brightness: weighted / total,
            edges,
        }
    }

    /// What fails of it.
    pub fn problems(&self, limits: &Limits) -> Vec<String> {
        let mut problems = level_problems(&self.loudness, self.peak_db, &self.edges, limits);
        problems.extend(pitch_problem(&self.heard, limits));
        if !within(self.fundamental_db, -limits.fundamental_db, f64::INFINITY) {
            problems.push(format!("fundamental {:.0} dB", self.fundamental_db));
        }
        problems
    }

    /// How much brighter `next` is, in percent.
    pub fn brightening(&self, next: &Measured) -> f64 {
        100.0 * (next.brightness / self.brightness - 1.0)
    }

    /// What jumps from it to `next`, a semitone higher.
    pub fn jumps(&self, next: &Measured, limits: &Limits) -> Vec<String> {
        let brighter = self.brightening(next);
        let louder = next.fundamental_db - self.fundamental_db;
        let mut jumps = Vec::new();
        if !within(brighter, -limits.brightness_step, limits.brightness_step) {
            jumps.push(format!("brightness {brighter:+.0} %"));
        }
        if !within(louder, -limits.fundamental_step, limits.fundamental_step) {
            jumps.push(format!("fundamental {louder:+.0} dB"));
        }
        jumps
    }
}

fn within(value: f64, low: f64, high: f64) -> bool {
    (low..=high).contains(&value)
}

/// The loudness of `x`, its peak in dBFS and what is wrong with its samples.
pub fn levels(x: &[f32], rate: u32) -> (Loudness, f64, Vec<String>) {
    let mut edges = Vec::new();
    if x.iter().any(|s| !s.is_finite()) {
        edges.push("has NaN or infinite samples".to_string());
    }
    for (what, sample) in [("starts", x.first()), ("ends", x.last())] {
        if let Some(sample) = sample.filter(|s| s.abs() > 1e-3) {
            edges.push(format!("{what} at {sample}"));
        }
    }
    let (mut peak, mut sum, mut squares) = (0.0f64, 0.0, 0.0);
    for &s in x {
        let s = f64::from(s);
        peak = peak.max(s.abs());
        sum += s;
        squares += s * s;
    }
    let count = x.len().max(1) as f64;
    let offset = (sum / count).abs() / (squares / count).sqrt();
    if offset > 3.2e-3 {
        edges.push(format!("DC offset {:.0} dB", 20.0 * offset.log10()));
    }
    (Loudness::of(x, rate, peak), 20.0 * peak.log10(), edges)
}

/// What fails of a sound's levels and edges.
pub fn level_problems(
    loudness: &Loudness,
    peak_db: f64,
    edges: &[String],
    limits: &Limits,
) -> Vec<String> {
    let off = loudness.good - NOTE_LOUDNESS;
    let mut problems = Vec::new();
    if !within(off, -limits.softer, limits.loudness) {
        problems.push(format!("loudness {:.1} LUFS", loudness.good));
    }
    if !within(peak_db, f64::NEG_INFINITY, 20.0 * MAX_PEAK.log10() + 0.01) {
        problems.push(format!("peak {peak_db:.1} dBFS"));
    }
    problems.extend(edges.iter().cloned());
    problems
}

/// What fails of how a sound was heard.
pub fn pitch_problem(heard: &Heard, limits: &Limits) -> Option<String> {
    (heard.gross > limits.gross || !within(heard.cents, -limits.cents, limits.cents)).then(|| {
        format!(
            "pitch: {:.0} % of frames off, the rest {:+.1} cents",
            100.0 * heard.gross,
            heard.cents
        )
    })
}

/// The power of partials 1 to 16 of `x` at `hz` over 0.1 to 0.5 s, each the
/// highest within 3 % of its harmonic, as stretched strings run sharp.
fn partials(x: &[f32], rate: u32, hz: f64) -> Vec<f64> {
    const PADDED: usize = 32_768;
    let x: Vec<f64> = x.iter().map(|&s| f64::from(s)).collect();
    let samples = |seconds: f64| (seconds * f64::from(rate)).round();
    let power = power_spectrum(&x, samples(0.1) as isize, samples(0.4) as usize, PADDED);
    let bin_hz = f64::from(rate) / PADDED as f64;
    (1..=16)
        .map(|n| f64::from(n) * hz)
        .take_while(|at| at * 1.03 < f64::from(rate) / 2.0)
        .map(|at| {
            let from = (at * 0.97 / bin_hz).floor() as usize;
            let to = (at * 1.03 / bin_hz).ceil() as usize;
            power[from..=to.min(power.len() - 1)]
                .iter()
                .copied()
                .fold(0.0, f64::max)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::LIMITS;
    use super::*;

    const RATE: u32 = 48_000;

    /// 1.5 s of partials of the given amplitudes at `hz`, faded at both ends.
    fn tone(hz: f64, amplitudes: &[f64]) -> Vec<f32> {
        let count = RATE as usize * 3 / 2;
        (0..count)
            .map(|i| {
                let t = i as f64 / f64::from(RATE);
                let fade = (i.min(count - 1 - i) as f64 / 480.0).min(1.0);
                let sum: f64 = amplitudes
                    .iter()
                    .zip(1..)
                    .map(|(a, n)| a * (2.0 * std::f64::consts::PI * hz * f64::from(n) * t).sin())
                    .sum();
                (fade * sum) as f32
            })
            .collect()
    }

    fn problems(sound: &[f32], hz: f64) -> String {
        Measured::of(sound, sound, RATE, hz, Listening::default())
            .problems(&LIMITS)
            .join("; ")
    }

    #[test]
    fn a_clean_tone_passes_and_each_fault_is_named() {
        let clean = tone(440.0, &[0.217, 0.108]);
        assert_eq!(problems(&clean, 440.0), "");
        let quiet: Vec<f32> = clean.iter().map(|s| 0.8 * s).collect();
        assert!(problems(&quiet, 440.0).contains("loudness"));
        assert!(problems(&clean, 444.0).contains("cents"));
        assert!(problems(&clean, 220.0).contains("100 % of frames off"));
        let offset: Vec<f32> = clean.iter().map(|s| s + 0.001).collect();
        assert!(problems(&offset, 440.0).contains("DC offset"));
        let mut broken = clean.clone();
        broken[1000] = f32::NAN;
        assert!(problems(&broken, 440.0).contains("NaN"));
        assert!(problems(&clean[..30_000], 440.0).contains("ends at"));
        assert!(problems(&tone(440.0, &[0.01, 0.2]), 440.0).contains("fundamental"));
        assert!(problems(&tone(440.0, &[1.0]), 440.0).contains("peak"));
        assert_ne!(problems(&[0.0; 72_000], 440.0), "");
        assert_ne!(problems(&[], 440.0), "");
    }

    #[test]
    fn a_late_start_is_not_off_its_pitch() {
        let mut late = vec![0.0; 4800];
        late.extend(tone(440.0, &[0.2]));
        assert!(heard(&late, RATE, 440.0).gross > 0.0);
        let listening = Listening::default();
        assert_eq!(listening.hears(&late, RATE, 440.0).gross, 0.0);
        assert_eq!(listening.hears(&[0.0; 9000], RATE, 440.0).gross, 1.0);
    }

    #[test]
    fn a_fundamental_is_heard_below_a_loud_harmonic() {
        let x = tone(110.0, &[0.03, 0.0, 0.0, 0.0, 0.0, 0.3]);
        let by_fundamental = Listening {
            by_fundamental: true,
            ..Listening::default()
        };
        assert!(Listening::default().hears(&x, RATE, 110.0).gross > 0.5);
        assert_eq!(by_fundamental.hears(&x, RATE, 110.0).gross, 0.0);
        assert_eq!(by_fundamental.hears(&x, RATE, 104.0).gross, 1.0);
    }

    #[test]
    fn a_jump_to_the_next_semitone_is_named() {
        let measured = |amplitudes: &[f64]| {
            let x = tone(440.0, amplitudes);
            Measured::of(&x, &x, RATE, 440.0, Listening::default())
        };
        let (dull, bright) = (measured(&[0.2, 0.02]), measured(&[0.07, 0.2]));
        assert!(dull.jumps(&dull, &LIMITS).is_empty());
        assert_eq!(dull.jumps(&bright, &LIMITS).len(), 2);
    }
}
