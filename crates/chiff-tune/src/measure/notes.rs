//! Held notes cut out of singing, each measured: its pitch, harmonic
//! levels up to 6.5 kHz, the noise between the harmonics, its vibrato and,
//! at phrase starts, its attack. Ported from Tontreffer's
//! `tool/voice_fit/extract.dart`.

use std::f64::consts::SQRT_2;

use serde::{Deserialize, Serialize};

use super::pitch::{SearchRange, Track};
use super::spectrum::Harmonics;
use super::{cents, median, parabolic_offset};

/// The rate notes are measured at; recordings above 1.5 times it are
/// halved towards it (`Audio::halved_to`).
pub const RATE: u32 = 22_050;

/// The pitch track's hop in seconds, as the extract counts it.
pub const HOP_S: f64 = 0.01;

/// Harmonics are measured below this, in Hz.
pub const TOP_HZ: f64 = 6500.0;

/// Where the pitch is searched for, in Hz.
pub const RANGE: SearchRange = SearchRange {
    min_hz: 60.0,
    max_hz: 1400.0,
    voice_low_hz: None,
    voice_high_hz: None,
};

/// A held note and its measures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    /// Where it starts, in seconds.
    pub start: f64,
    /// How long it is held, in seconds.
    pub length: f64,
    /// Its pitch in Hz: the median over the note but its first and last
    /// 6 frames.
    pub f0: f64,
    /// The noise between its harmonics, see [`Harmonics::noise_db`].
    pub noise_db: f64,
    /// Its vibrato rate in Hz, where the pitch swings clearly at 3.5 to
    /// 8 Hz.
    pub vibrato_rate: Option<f64>,
    /// How far its pitch swings, in cents (√2 times its RMS about the
    /// trend), where the pitch track holds at least 0.8 s.
    pub vibrato_cents: Option<f64>,
    /// The time in ms its level takes to rise from 10 to 50 % of the held
    /// level, at a phrase start.
    pub attack_ms: Option<f64>,
    /// The time in ms its level would take to reach the held level at its
    /// steepest rise, at a phrase start.
    pub attack_slope_ms: Option<f64>,
    /// The time in ms from the first voiced frame until the pitch swing
    /// reaches half of [`Note::vibrato_cents`], where it has a rate.
    pub vibrato_delay_ms: Option<f64>,
    /// Whether it starts a phrase: at least 30 unvoiced frames before it,
    /// or within the first 30 frames.
    pub phrase_start: bool,
    /// Harmonic levels, see [`Harmonics::levels`].
    pub harmonics: Vec<Option<f64>>,
}

/// The held notes of `x` at `rate` Hz: runs of at least 0.35 s whose
/// pitch, smoothed over 200 ms (one vibrato cycle), stays within 60 cents
/// of the run's median.
pub fn notes(x: &[f64], rate: u32) -> Vec<Note> {
    let hop = (HOP_S * f64::from(rate)).round() as usize;
    let track = Track::of(x, rate, hop, &RANGE);
    let frames = track.len();
    let hz = &track.hz;
    const HALF: usize = 10;
    let smooth: Vec<Option<f64>> = (0..frames)
        .map(|f| {
            let near: Vec<f64> = (f.saturating_sub(HALF)..=(f + HALF).min(frames - 1))
                .filter_map(|g| hz[g].map(f64::ln))
                .collect();
            (hz[f].is_some() && near.len() > HALF)
                .then(|| (near.iter().sum::<f64>() / near.len() as f64).exp())
        })
        .collect();
    let mut found = Vec::new();
    let mut f = 0;
    while f < frames {
        let Some(first) = smooth[f] else {
            f += 1;
            continue;
        };
        let begin = f;
        let mut pitches = vec![first];
        f += 1;
        while let Some(s) = smooth.get(f).copied().flatten() {
            if cents(s, median(&pitches).unwrap_or(s)).abs() >= 60.0 {
                break;
            }
            pitches.push(s);
            f += 1;
        }
        let end = f;
        if (end - begin) as f64 * HOP_S < 0.35 {
            continue;
        }
        let silent = (0..begin)
            .rev()
            .take_while(|&g| hz[g].is_none())
            .take(30)
            .count();
        let phrase_start = silent >= 30 || begin < 30;
        found.extend(measure(x, &track, begin, end, phrase_start));
    }
    found
}

fn measure(x: &[f64], track: &Track, begin: usize, end: usize, phrase_start: bool) -> Option<Note> {
    let (hz, hop, rate) = (&track.hz, track.hop, track.rate);
    let (a, b) = (begin + TRIM, end - TRIM);
    let raw: Vec<f64> = hz[a..b].iter().flatten().copied().collect();
    let f0 = median(&raw)?;
    let spectrum = spectrum(x, rate, hop, a, b, f0);
    let (vibrato_cents, vibrato_rate, vibrato_delay_ms) = vibrato(hz, begin, a, b, f0);
    let (mut attack_ms, mut attack_slope_ms) = (None, None);
    if phrase_start {
        let first = first_voiced(hz, begin);
        let levels: Vec<f64> = track.level_db[a..b].to_vec();
        let held = 10f64.powf(median(&levels)? / 20.0);
        let from = (first * hop + 1024) as isize - (0.1 * f64::from(rate)).round() as isize;
        (attack_ms, attack_slope_ms) = attack_times(x, rate, from, b * hop, held);
    }
    Some(Note {
        start: (begin * hop) as f64 / f64::from(rate),
        length: ((end - begin) * hop) as f64 / f64::from(rate),
        f0,
        noise_db: spectrum.noise_db,
        vibrato_rate,
        vibrato_cents,
        attack_ms,
        attack_slope_ms,
        vibrato_delay_ms,
        phrase_start,
        harmonics: spectrum.levels,
    })
}

/// `note` of `x` at `rate` Hz measured again as at `f0` (an octave
/// corrected): its pitch, harmonic levels and noise; the rest as it was.
pub fn at_pitch(x: &[f64], rate: u32, note: &Note, f0: f64) -> Note {
    let hop = (HOP_S * f64::from(rate)).round() as usize;
    let frames = |seconds: f64| (seconds * f64::from(rate) / hop as f64).round() as usize;
    let begin = frames(note.start);
    let end = begin + frames(note.length);
    let a = begin + TRIM;
    let spectrum = spectrum(x, rate, hop, a, end.saturating_sub(TRIM).max(a), f0);
    Note {
        f0,
        noise_db: spectrum.noise_db,
        harmonics: spectrum.levels,
        ..note.clone()
    }
}

const TRIM: usize = 6;

/// The harmonics of frames `a` to `b` about their middle, at most 0.6 s.
fn spectrum(x: &[f64], rate: u32, hop: usize, a: usize, b: usize, f0: f64) -> Harmonics {
    let span = ((b - a) * hop).min((0.6 * f64::from(rate)).round() as usize);
    let mid = ((a + b) / 2 * hop + 1024) as isize - (span / 2) as isize;
    Harmonics::at(x, rate, mid, span, f0, TOP_HZ)
}

/// The first frame of the voiced run that holds `begin`.
fn first_voiced(hz: &[Option<f64>], begin: usize) -> usize {
    let mut first = begin;
    while first > 0 && hz[first - 1].is_some() {
        first -= 1;
    }
    first
}

/// The slope and mean of `points` (frame, cents).
fn trend(points: &[(f64, f64)]) -> (f64, f64, f64) {
    let n = points.len() as f64;
    let mt = points.iter().map(|p| p.0).sum::<f64>() / n;
    let mc = points.iter().map(|p| p.1).sum::<f64>() / n;
    let (mut sxy, mut sxx) = (0.0, 0.0);
    for (t, c) in points {
        sxy += (t - mt) * (c - mc);
        sxx += (t - mt) * (t - mt);
    }
    let slope = if sxx == 0.0 { 0.0 } else { sxy / sxx };
    (slope, mt, mc)
}

/// Vibrato extent, rate and delay of the note held from frame `begin`,
/// measured over frames `a` to `b`: from the pitch over at least 0.8 s,
/// after its linear trend.
fn vibrato(
    hz: &[Option<f64>],
    begin: usize,
    a: usize,
    b: usize,
    f0: f64,
) -> (Option<f64>, Option<f64>, Option<f64>) {
    let track: Vec<(f64, f64)> = (a..b)
        .filter_map(|g| hz[g].map(|h| (g as f64, cents(h, f0))))
        .collect();
    if (track.len() as f64 * HOP_S) < 0.8 {
        return (None, None, None);
    }
    let n = track.len();
    let (slope, mt, mc) = trend(&track);
    let d: Vec<f64> = track
        .iter()
        .map(|(t, c)| c - mc - slope * (t - mt))
        .collect();
    let energy: f64 = d.iter().map(|v| v * v).sum();
    let ac = |lag: usize| -> f64 {
        let s: f64 = (0..d.len().saturating_sub(lag))
            .map(|i| d[i] * d[i + lag])
            .sum();
        if energy == 0.0 { 0.0 } else { s / energy }
    };
    let shortest = (1.0 / (8.0 * HOP_S)).floor() as usize;
    let longest = (1.0 / (3.5 * HOP_S)).ceil() as usize;
    let (mut best_lag, mut best) = (0, 0.0);
    for lag in shortest..=longest {
        let r = ac(lag);
        if r > best {
            best = r;
            best_lag = lag;
        }
    }
    let extent = (energy / n as f64).sqrt() * SQRT_2;
    if best > 0.3 && best_lag > shortest && best_lag < longest {
        let lag =
            best_lag as f64 + parabolic_offset(ac(best_lag - 1), ac(best_lag), ac(best_lag + 1));
        let rate = 1.0 / (lag * HOP_S);
        (
            Some(extent),
            Some(rate),
            vibrato_delay(hz, begin, b, f0, extent),
        )
    } else {
        (Some(extent), None, None)
    }
}

/// Time in ms from the first voiced frame before `begin` until the pitch
/// swing over 0.25 s, without its linear trend, first reaches half the
/// note's `extent` in cents.
fn vibrato_delay(
    hz: &[Option<f64>],
    begin: usize,
    end: usize,
    f0: f64,
    extent: f64,
) -> Option<f64> {
    let first = first_voiced(hz, begin);
    const SPAN: usize = 25;
    let mut g = first;
    while g + SPAN <= end {
        let points: Vec<(f64, f64)> = (g..g + SPAN)
            .filter_map(|k| hz[k].map(|h| (k as f64, cents(h, f0))))
            .collect();
        if points.len() >= SPAN / 2 {
            let (slope, mt, mc) = trend(&points);
            let rms = (points
                .iter()
                .map(|(t, c)| (c - mc - slope * (t - mt)).powi(2))
                .sum::<f64>()
                / points.len() as f64)
                .sqrt();
            if rms * SQRT_2 >= 0.5 * extent {
                return Some(1000.0 * (g as f64 + SPAN as f64 / 2.0 - first as f64) * HOP_S);
            }
        }
        g += 1;
    }
    None
}

/// Attack of the note in `x` from `from` to `to`: the time in ms its level
/// takes to rise from 10 to 50 % of `held`, and the time it would take to
/// reach `held` at its steepest rise; 10 ms RMS every 1 ms.
fn attack_times(
    x: &[f64],
    rate: u32,
    from: isize,
    to: usize,
    held: f64,
) -> (Option<f64>, Option<f64>) {
    let window = (0.01 * f64::from(rate)).round() as usize;
    let step = (0.001 * f64::from(rate)).round() as usize;
    let mut env = Vec::new();
    let mut i = from.max(0) as usize;
    while i + window < x.len() && i < to {
        let s: f64 = x[i..i + window].iter().map(|v| v * v).sum();
        env.push((s / window as f64).sqrt() / held);
        i += step;
    }
    let Some(t10) = env.iter().position(|&e| e >= 0.1) else {
        return (None, None);
    };
    let Some(t50) = env[t10..].iter().position(|&e| e >= 0.5).map(|p| t10 + p) else {
        return (None, None);
    };
    let mut steepest = 0.0f64;
    let mut i = t10;
    while i + 5 < env.len() && env[i] < 0.9 {
        steepest = steepest.max((env[i + 5] - env[i]) / 5.0);
        i += 1;
    }
    (
        Some((t50 - t10) as f64),
        (steepest > 0.0).then(|| 1.0 / steepest),
    )
}
