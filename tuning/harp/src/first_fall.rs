//! How much more than its decay says a fundamental falls at first, on both
//! harps.

use chiff::HarpKind;
use chiff::Micros;
use chiff::tuning::harp::without_first_fall;
use chiff_tune::least_squares::fit;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::db;
use chiff_tune::measure::spectrum::power_spectrum;
use rustfft::num_complex::Complex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::f64::consts::TAU;

use crate::notes::hz_of;

/// When the fundamental is measured, in s after the pluck.
const AT: [f64; 14] = [
    0.032, 0.042, 0.052, 0.062, 0.072, 0.092, 0.112, 0.142, 0.172, 0.212, 0.262, 0.332, 0.412,
    0.512,
];

/// The first of them, whose median levels the notes, before most of the fall.
const LEVELLED: usize = 4;

/// Fundamentals softer than this at first, in dB of a full-scale sine, are
/// left out.
const SOFTEST: f64 = -60.0;

/// The deviation in dB from which on more counts little.
const OFF: f64 = 6.0;

/// The level of a note's fundamental at each of [`AT`], in dB.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fundamental {
    /// Its MIDI key.
    pub key: u8,
    /// Its levels.
    pub levels: Vec<f64>,
}

/// The fundamental of the note on `key` in `channels`, their powers averaged.
pub fn measure(channels: &[Audio], key: u8) -> Fundamental {
    let rate = f64::from(channels[0].rate);
    let start = channels.iter().map(|c| speaks(&c.samples, rate)).min();
    let start = start.unwrap_or(0);
    let hz = pitch(channels, start, hz_of(key));
    // Long enough to leave out the second partial and the body's rumble.
    let width = if hz > 150.0 {
        (2.2 / hz).clamp(0.007, 0.012)
    } else {
        2.0 / hz
    };
    let half = (4.0 * width * rate) as isize;
    let level = |at: f64| {
        let middle = start as isize + (at * rate) as isize;
        let of = |x: &[f64]| {
            let (mut sum, mut whole) = (Complex::new(0.0, 0.0), 0.0);
            // Nothing before the pluck counts as silence.
            for i in (middle - half).max(start as isize)..middle + half {
                let t = (i - middle) as f64 / rate;
                let w = (-0.5 * (t / width).powi(2)).exp();
                let v = x.get(i as usize).copied().unwrap_or(0.0);
                sum += Complex::from_polar(w * v, -TAU * hz * t);
                whole += w;
            }
            (2.0 * sum / whole).norm_sqr()
        };
        let sum: f64 = channels.iter().map(|c| of(&c.samples)).sum();
        db(sum / channels.len() as f64)
    };
    Fundamental {
        key,
        levels: AT.map(level).to_vec(),
    }
}

/// Where a note sets in: a quarter of its loudest in the first second, over
/// 5 ms each.
fn speaks(x: &[f64], rate: f64) -> usize {
    let over = (0.005 * rate) as usize;
    let mut sums = vec![0.0];
    for v in x {
        sums.push(sums[sums.len() - 1] + v * v);
    }
    let powers: Vec<f64> = (over..sums.len())
        .map(|i| sums[i] - sums[i - over])
        .collect();
    let first = &powers[..powers.len().min(rate as usize)];
    let most = first.iter().copied().fold(0.0, f64::max);
    let from = first.iter().position(|&p| p > most / 16.0).unwrap_or(0);
    from + over / 2
}

/// The loudest pitch within a third of a semitone of `hz` in the 2 s from
/// `start` on.
fn pitch(channels: &[Audio], start: usize, hz: f64) -> f64 {
    let rate = f64::from(channels[0].rate);
    let size = (2.0 * rate) as usize;
    let padded = (4 * size).next_power_of_two();
    let mut power = vec![0.0; padded / 2 + 1];
    for c in channels {
        let of = power_spectrum(&c.samples, start as isize, size, padded);
        for (sum, p) in power.iter_mut().zip(of) {
            *sum += p;
        }
    }
    let bin = |hz: f64| (hz * padded as f64 / rate) as usize;
    let loudest = (bin(0.98 * hz)..=bin(1.02 * hz)).max_by(|&a, &b| power[a].total_cmp(&power[b]));
    loudest.unwrap_or(bin(hz)) as f64 * rate / padded as f64
}

/// One harp's recorded fundamentals, and the keys its first fall is fitted at.
pub struct Side<'a> {
    /// The harp.
    pub kind: HarpKind,
    /// Its notes.
    pub notes: Vec<&'a Fundamental>,
    /// The keys, at least two.
    pub keys: Vec<f64>,
}

/// How many dB the fundamentals of each of `sides` fall more at first, at
/// each of its keys, and the time to 1/e of that fall in s, which they share:
/// what is left of the notes once chiff's, falling evenly, are taken away.
pub fn fitted(sides: &[Side<'_>]) -> (Vec<Vec<f64>>, f64) {
    let more: Vec<Vec<(f64, Vec<f64>)>> = sides.iter().map(Side::more).collect();
    let count: usize = sides.iter().map(|s| s.keys.len()).sum();
    let mut start = vec![3.0; count];
    let mut bounds = vec![(0.0, 15.0); count];
    start.push(0.06f64.ln());
    bounds.push((0.02f64.ln(), 0.15f64.ln()));
    // The drops of each side.
    let shared_out = |x: &[f64]| -> Vec<Vec<f64>> {
        let mut drops = x[..count].iter().copied();
        let own = |side: &Side<'_>| drops.by_ref().take(side.keys.len()).collect();
        sides.iter().map(own).collect()
    };
    let x = fit(&start, &bounds, |x| {
        let lasts = x[count].exp();
        let mut left = Vec::new();
        for ((side, more), drops) in sides.iter().zip(&more).zip(shared_out(x)) {
            for (key, more) in more {
                let drop = side.at(&drops, *key);
                let of = AT.iter().zip(more);
                let of: Vec<f64> = of.map(|(&at, m)| m - fallen(drop, at, lasts)).collect();
                let whole = of[..LEVELLED].iter().sum::<f64>() / LEVELLED as f64;
                left.extend(of.iter().map(|v| (v - whole) / OFF));
            }
        }
        left
    });
    (shared_out(&x), x[count].exp())
}

/// What a fundamental that falls `drop` dB more at first has fallen of them
/// `at` s after the pluck, as chiff's `synth/plucked.rs` has it.
fn fallen(drop: f64, at: f64, lasts: f64) -> f64 {
    let left = 10f64.powf(-drop / 20.0);
    20.0 * (left + (1.0 - left) * (-at / lasts).exp()).log10()
}

impl Side<'_> {
    /// The key of each note clear enough and how much louder than chiff's its
    /// fundamental is at each of [`AT`], in dB.
    fn more(&self) -> Vec<(f64, Vec<f64>)> {
        let mut own = BTreeMap::new();
        let mut found = Vec::new();
        for note in &self.notes {
            if note.levels[..5].iter().all(|&l| l < SOFTEST) {
                continue;
            }
            let own = own.entry(note.key).or_insert_with(|| self.own(note.key));
            let both = note.levels.iter().zip(&own.levels);
            found.push((f64::from(note.key), both.map(|(a, b)| a - b).collect()));
        }
        found
    }

    /// chiff's note on `key` without its first fall.
    fn own(&self, key: u8) -> Fundamental {
        let rate = 48_000;
        let samples = without_first_fall(self.kind, hz_of(key), Micros(3_000_000), rate);
        let samples = samples.iter().map(|&v| f64::from(v)).collect();
        measure(&[Audio { samples, rate }], key)
    }

    /// `drops`, one at each of the keys, at `key`.
    fn at(&self, drops: &[f64], key: f64) -> f64 {
        let i = self.keys.partition_point(|&k| k <= key);
        let i = i.clamp(1, self.keys.len() - 1);
        let (a, b) = (self.keys[i - 1], self.keys[i]);
        let t = ((key - a) / (b - a)).clamp(0.0, 1.0);
        drops[i - 1] + (drops[i] - drops[i - 1]) * t
    }
}
