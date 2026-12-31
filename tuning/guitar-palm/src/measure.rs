//! The partials of a plucked note, muted or open: how loud each starts and
//! how fast it falls.

use chiff_tune::measure::db;
use chiff_tune::measure::spectrum::{hann, power_spectrum};
use serde::{Deserialize, Serialize};

/// Partials are measured up to here in Hz, and at most this many.
const HIGHEST: f64 = 8000.0;
const PARTIALS: u32 = 60;

/// A partial is followed in steps of this many s, for so long at most, down
/// to so many dB below its start.
const STEP: f64 = 0.005;
const FOLLOWED: f64 = 0.3;
const DOWN: f64 = 25.0;

/// It is clear where it stands so many dB above what sounds beside it.
const CLEAR: f64 = 8.0;

/// The shortest window in s, and the periods of the note it holds.
const WINDOW: f64 = 0.02;
const PERIODS: f64 = 3.0;

/// The size of the transforms.
const PADDED: usize = 1 << 13;

/// One partial of a note.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Partial {
    pub hz: f64,
    /// Its level as the string slips off, in dB; that of the noise around it
    /// where it does not stand out.
    pub start: f64,
    /// How fast it falls, per s; none where it is not clear for long enough.
    pub loss: Option<f64>,
}

/// One note.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub key: u8,
    pub partials: Vec<Partial>,
}

pub fn hz_of(key: u8) -> f64 {
    440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0)
}

/// Where `x` starts to sound: the first sample over a tenth of the loudest of
/// its first 0.1 s.
fn onset(x: &[f64], rate: f64) -> usize {
    let first = &x[..x.len().min((0.1 * rate) as usize)];
    let peak = first.iter().fold(0.0, |m: f64, v| m.max(v.abs()));
    first.iter().position(|v| v.abs() > 0.1 * peak).unwrap_or(0)
}

/// The note of `key` that `x` starts with, on a string of inharmonicity
/// `stiffness` there; none if it is too short.
pub fn note(x: &[f64], rate: u32, key: u8, stiffness: f64) -> Option<Note> {
    let (hz, second) = (hz_of(key), f64::from(rate));
    let x = &x[onset(x, second)..];
    let window = hann((WINDOW.max(PERIODS / hz) * second) as usize);
    let hop = STEP * second;
    let count = (x.len().checked_sub(window.len())? as f64 / hop) as usize;
    let count = count.min((FOLLOWED / STEP) as usize);
    if count < 8 {
        return None;
    }
    let spectra: Vec<Vec<f64>> = (0..count)
        .map(|k| {
            let from = (k as f64 * hop) as isize;
            power_spectrum(x, from, window.len(), PADDED)
        })
        .collect();
    let bin = |hz: f64| (hz * PADDED as f64 / second).round() as usize;
    let place = |n: f64| n * hz * ((1.0 + stiffness * n * n) / (1.0 + stiffness)).sqrt();
    let partials = (1..=PARTIALS).map(f64::from).map_while(|n| {
        let at = place(n);
        let reach = (0.015 * at).min(0.3 * hz);
        let beside = place(n + 0.5);
        if beside > HIGHEST {
            return None;
        }
        let (from, to) = (bin(at - reach), bin(at + reach));
        let noise = bin(beside - 0.1 * hz)..=bin(beside + 0.1 * hz);
        let levels: Vec<(f64, f64)> = spectra
            .iter()
            .map(|power| {
                let peak = power[from..=to].iter().fold(1e-20, |m: f64, &v| m.max(v));
                let noise = &power[noise.clone()];
                let noise = noise.iter().sum::<f64>() / noise.len() as f64;
                (db(peak), db(noise + 1e-20))
            })
            .collect();
        Some(partial(at, &levels, &window, second))
    });
    Some(Note {
        key,
        partials: partials.collect(),
    })
}

/// The partial at `hz` of these `levels`, each with that beside it, one a
/// [`STEP`].
fn partial(hz: f64, levels: &[(f64, f64)], window: &[f64], second: f64) -> Partial {
    let first = levels[0].0;
    let clear = levels
        .iter()
        .take_while(|(level, beside)| level - beside > CLEAR && *level > first - DOWN);
    let clear: Vec<f64> = clear.map(|l| l.0).collect();
    if clear.len() < 4 {
        return Partial {
            hz,
            start: first,
            loss: None,
        };
    }
    // The line through the levels.
    let count = clear.len() as f64;
    let middle = (count - 1.0) / 2.0;
    let mean = clear.iter().sum::<f64>() / count;
    let (mut across, mut along) = (0.0, 0.0);
    for (k, level) in clear.iter().enumerate() {
        let k = k as f64 - middle;
        across += k * (level - mean);
        along += k * k;
    }
    let slope = across / along / STEP;
    let loss = (-slope * f64::ln(10.0) / 20.0).max(0.0);
    // What of it the first window holds, the partial falling in it.
    let held: f64 = window
        .iter()
        .enumerate()
        .map(|(i, w)| w * (-loss * i as f64 / second).exp())
        .sum();
    let held = held / window.iter().sum::<f64>();
    Partial {
        hz,
        start: mean - slope * STEP * middle - 2.0 * db(held),
        loss: Some(loss),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn finds_starts_and_losses() {
        let rate = 24_000;
        let hz = hz_of(52);
        let x: Vec<f64> = (0..rate / 2)
            .map(|i| {
                let t = f64::from(i) / f64::from(rate);
                let of = |n: f64| 0.1 / n * (-(5.0 + 5.0 * n) * t).exp() * (TAU * n * hz * t).sin();
                (1..=10).map(|n| of(f64::from(n))).sum()
            })
            .collect();
        let found = note(&x, rate, 52, 0.0).unwrap();
        for (n, partial) in (1..=10).map(f64::from).zip(&found.partials) {
            let loss = partial.loss.unwrap();
            assert!((loss / (5.0 + 5.0 * n) - 1.0).abs() < 0.08, "{n}: {loss}");
            let off = partial.start - found.partials[0].start + 20.0 * n.log10();
            assert!(off.abs() < 1.0, "{n}: {off}");
        }
    }
}
