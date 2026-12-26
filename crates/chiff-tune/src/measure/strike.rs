//! The start of a struck note: how soon it is there in each band, and what
//! sounds below its fundamental, the body of the instrument struck along
//! with its strings. chiff's own notes are measured the same way.

use serde::{Deserialize, Serialize};

use super::audio::{Audio, Biquad};
use super::spectrum::power_spectrum;
use super::{db, median};

/// The bands the body is heard in, below the fundamental, in Hz.
pub const BODY: [(f64, f64); 3] = [(50.0, 100.0), (100.0, 200.0), (200.0, 350.0)];

/// The spans after the strike its levels are read over, in ms.
pub const BODY_MS: [(u32, u32); 7] = [
    (10, 30),
    (30, 60),
    (60, 100),
    (100, 160),
    (160, 250),
    (250, 400),
    (400, 600),
];

/// The bands of the attack, in Hz, and the spans of its levels, in ms.
pub const ATTACK: [(f64, f64); 4] = [
    (40.0, 250.0),
    (250.0, 1000.0),
    (1000.0, 3000.0),
    (3000.0, 9000.0),
];
pub const ATTACK_MS: [(u32, u32); 3] = [(0, 5), (5, 15), (15, 40)];

/// The body is read in bands that end this far below the fundamental.
const BELOW: f64 = 1.5;

/// The spectrum of the body is kept from here to there in Hz, a value each
/// [`STEP`], of notes from [`ALONE`] Hz up.
const SPECTRUM: (f64, f64) = (50.0, 450.0);
const STEP: f64 = 2.5;
const ALONE: f64 = 650.0;

/// A note's start; levels in dB against its first 0.3 s.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Strike {
    /// By band of [`BODY`], over [`BODY_MS`]; None where the fundamental is
    /// too near.
    pub body: Vec<Option<Vec<f64>>>,
    /// By band of [`ATTACK`], over [`ATTACK_MS`].
    pub attack: Vec<Vec<f64>>,
    /// The body's spectrum over 20 to 420 ms; empty of lower notes.
    pub spectrum: Vec<f32>,
}

/// The start of the note at `hz` in `channels`, recordings of it at once,
/// their powers averaged; it starts where it first reaches 3 % of its peak.
pub fn measure(channels: &[Audio], hz: f64) -> Strike {
    let rate = channels.first().map_or(1, |c| c.rate);
    let length = channels.iter().map(|c| c.samples.len()).min().unwrap_or(0);
    let powers = |run: &dyn Fn(&mut [f64])| -> Vec<f64> {
        let mut sum = vec![0.0; length.min(2 * rate as usize)];
        for channel in channels {
            let mut own = channel.samples[..sum.len()].to_vec();
            run(&mut own);
            for (sum, v) in sum.iter_mut().zip(own) {
                *sum += v * v / channels.len() as f64;
            }
        }
        sum
    };
    let plain = powers(&|_| {});
    let peak = plain.iter().copied().fold(0.0, f64::max);
    let start = plain.iter().position(|&p| p > 9e-4 * peak).unwrap_or(0);
    let mean = |power: &[f64], (from, to): (u32, u32)| {
        let sample = |ms: u32| start + (ms as usize * rate as usize) / 1000;
        let part = power.get(sample(from)..sample(to).min(power.len()));
        let part = part.unwrap_or_default();
        part.iter().sum::<f64>() / part.len().max(1) as f64
    };
    let whole = mean(&plain, (0, 300)).max(1e-20);
    // No lower than a recording's noise ever is.
    let level = |power: f64| db(power / whole).max(-120.0);
    let band = |(low, high): (f64, f64), sections: u32, below: Option<f64>| {
        let mut filters = Biquad::steep_high_pass(low, rate, sections);
        filters.extend(Biquad::steep_low_pass(high, rate, sections));
        filters.extend(
            below
                .into_iter()
                .flat_map(|hz| Biquad::steep_low_pass(hz, rate, 4)),
        );
        powers(&|x| filters.iter().for_each(|filter| filter.run(x)))
    };
    let body = BODY.map(|edges| {
        (edges.1 * BELOW <= hz).then(|| {
            let power = band(edges, 3, Some(hz / 1.4));
            BODY_MS.map(|span| level(mean(&power, span))).to_vec()
        })
    });
    let attack = ATTACK.map(|edges| {
        let power = band(edges, 1, None);
        ATTACK_MS.map(|span| level(mean(&power, span))).to_vec()
    });
    let spectrum = if hz < ALONE {
        Vec::new()
    } else {
        let size = (0.4 * f64::from(rate)) as usize;
        let from = start + (0.02 * f64::from(rate)) as usize;
        let padded = (f64::from(rate) / STEP).round() as usize;
        let mut sum = vec![0.0; padded / 2 + 1];
        for channel in channels {
            let own = power_spectrum(&channel.samples, from as isize, size, padded);
            for (sum, p) in sum.iter_mut().zip(own) {
                *sum += p;
            }
        }
        let bins = (SPECTRUM.0 / STEP) as usize..=(SPECTRUM.1 / STEP) as usize;
        sum[bins].iter().map(|&p| db(p) as f32).collect()
    };
    Strike {
        body: body.to_vec(),
        attack: attack.to_vec(),
        spectrum,
    }
}

/// How alike the bodies of `strikes` sound, from 0 to 1: the median
/// correlation of their spectra, note to note.
pub fn likeness<'a>(strikes: impl Iterator<Item = &'a Strike>) -> Option<f64> {
    let spectra: Vec<&[f32]> = strikes
        .map(|s| s.spectrum.as_slice())
        .filter(|s| !s.is_empty())
        .collect();
    let mut pairs = Vec::new();
    for (i, one) in spectra.iter().enumerate() {
        pairs.extend(spectra[..i].iter().map(|other| correlation(one, other)));
    }
    median(&pairs)
}

fn correlation(a: &[f32], b: &[f32]) -> f64 {
    let mean = |x: &[f32]| x.iter().map(|&v| f64::from(v)).sum::<f64>() / x.len() as f64;
    let (ma, mb) = (mean(a), mean(b));
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (&x, &y) in a.iter().zip(b) {
        let (x, y) = (f64::from(x) - ma, f64::from(y) - mb);
        ab += x * y;
        aa += x * x;
        bb += y * y;
    }
    ab / (aa * bb).sqrt().max(1e-30)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const RATE: u32 = 48_000;

    /// A tone at 800 Hz that swells over 10 ms after 0.1 s of silence, and a
    /// body at `body` Hz 20 dB below it, falling by 1/e in 0.1 s.
    fn struck(body: f64) -> Audio {
        let sample = |i: usize| {
            let t = i as f64 / f64::from(RATE) - 0.1;
            if t < 0.0 {
                return 0.0;
            }
            let tone = (t / 0.01).min(1.0) * (TAU * 800.0 * t).sin();
            tone + 0.1 * (-t / 0.1).exp() * (TAU * body * t).sin()
        };
        Audio {
            samples: (0..RATE as usize).map(sample).collect(),
            rate: RATE,
        }
    }

    #[test]
    fn it_reads_the_body_and_the_attack() {
        let strike = measure(&[struck(140.0)], 800.0);
        let body = strike.body[1].as_ref().unwrap();
        // 45 ms in: 3.9 dB of its fall.
        assert!((body[1] + 24.0).abs() < 2.0, "{body:?}");
        // From 130 to 205 ms: 75 ms on, 6.5 dB.
        assert!((body[3] - body[4] - 6.5).abs() < 1.0, "{body:?}");
        let attack = &strike.attack[1];
        assert!(attack[0] < attack[1] - 6.0 && attack[1] < attack[2] + 1.0);
    }

    #[test]
    fn it_reads_no_body_next_to_the_fundamental() {
        let strike = measure(&[struck(140.0)], 440.0);
        assert!(strike.body[1].is_some() && strike.body[2].is_none());
        assert!(strike.spectrum.is_empty());
    }

    #[test]
    fn like_bodies_are_alike() {
        let of = |body| measure(&[struck(body)], 800.0);
        let likeness = |a, b| likeness([&of(a), &of(b)].into_iter()).unwrap();
        assert!(likeness(140.0, 141.0) > likeness(140.0, 300.0) + 0.3);
    }
}
