//! How a stop sounds as a whole: how loud against the others, how much
//! treble it has as it dies away, and how two 8′ strings add up.

use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::plucked::{Plucked, TIMES, onset};
use chiff_tune::measure::spectrum::power_spectrum;
use chiff_tune::measure::{db, median};
use serde::{Deserialize, Serialize};

/// The stretches of a note its treble is measured in: their names, and from
/// when in s for how long.
const STRETCHES: [(&str, f64, f64); 3] = [
    ("attack", 0.0, 0.1),
    ("early", 0.1, 0.3),
    ("late", 0.4, 0.4),
];

/// The treble: what lies above so many Hz, by name.
const TREBLES: [(&str, f64); 2] = [("above_2k", 2000.0), ("above_5k", 5000.0)];

/// A share of the treble counts as no weaker than this, in dB: below, it is
/// hardly heard and recorded noise hides it.
const FAINTEST: f64 = -45.0;

/// The lowest key of each register but the first, as played.
const REGISTERS: [u8; 4] = [0, 48, 60, 72];

/// Up to here in Hz the sound counts.
const HIGHEST: f64 = 16_000.0;

/// Seconds after the attack whose power is a note's level.
const LEVEL_OVER: f64 = 0.3;

/// The places in [`TIMES`] two strings together are compared at.
const TOGETHER_AT: [(&str, usize); 3] = [("100ms", 2), ("300ms", 4), ("800ms", 6)];

/// The places in [`TIMES`] their weakest moment is looked for, 0.1 to 1.2 s.
const WEAKEST_WITHIN: core::ops::RangeInclusive<usize> = 2..=7;

/// As many partials tell how two strings add up, up to so many Hz.
const ADDING: usize = 16;
const ADDING_TO: f64 = 9000.0;

/// A note as a whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Whole {
    /// Its level at first, in dB.
    pub level: f64,
    /// In each of [`STRETCHES`] the share of each of [`TREBLES`] in the
    /// sound, in dB; none where the recording ends before.
    treble: Vec<Option<Vec<f64>>>,
}

impl Whole {
    /// The note of a string at `hz` in `channels`, their powers averaged.
    pub fn of(channels: &[Audio], hz: f64) -> Whole {
        let start = channels.iter().map(|c| onset(&c.samples)).min();
        let start = start.unwrap_or(0);
        let at = |c: &Audio, seconds: f64| (seconds * f64::from(c.rate)) as usize;
        let levels = channels.iter().map(|c| {
            let x = &c.samples[start..c.samples.len().min(start + at(c, LEVEL_OVER))];
            x.iter().map(|v| v * v).sum::<f64>() / x.len().max(1) as f64
        });
        let treble = STRETCHES.map(|(_, from, long)| {
            let mut all = 0.0;
            let mut above = vec![0.0; TREBLES.len()];
            for c in channels {
                let (from, long) = (start + at(c, from), at(c, long));
                if from + long > c.samples.len() {
                    return None;
                }
                let padded = long.next_power_of_two() * 2;
                let power = power_spectrum(&c.samples, from as isize, long, padded);
                let bin = f64::from(c.rate) / padded as f64;
                for (k, power) in power.iter().enumerate() {
                    let f = k as f64 * bin;
                    if (0.8 * hz..=HIGHEST).contains(&f) {
                        all += power;
                        for (above, (_, lowest)) in above.iter_mut().zip(TREBLES) {
                            *above += if f > lowest { *power } else { 0.0 };
                        }
                    }
                }
            }
            let shares = above.iter().map(|v| db(v / all).max(FAINTEST));
            Some(shares.collect())
        });
        Whole {
            level: db(levels.sum::<f64>() / channels.len().max(1) as f64),
            treble: treble.into(),
        }
    }
}

fn mean(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

fn tenths(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// The register of `key`, by its place in [`REGISTERS`].
fn register(key: u8) -> usize {
    REGISTERS.iter().filter(|&&low| low <= key).count() - 1
}

/// The treble of `stop` as each of `instruments` has it, each its notes by
/// the key played: by register, the mean over the note's length, and by
/// stretch, the mean over the keyboard; each register the median of its
/// notes, then the mean of the instruments.
pub fn treble(stop: &str, instruments: &[Vec<(u8, &Whole)>]) -> Vec<(String, f64)> {
    let mut fields = Vec::new();
    for (t, (name, _)) in TREBLES.iter().enumerate() {
        let share = |s: usize, r: usize| -> Option<f64> {
            let medians: Vec<f64> = instruments
                .iter()
                .filter_map(|notes| {
                    let own = notes.iter().filter(|(key, _)| register(*key) == r);
                    let shares = own.filter_map(|(_, w)| w.treble[s].as_ref().map(|v| v[t]));
                    median(&shares.collect::<Vec<_>>())
                })
                .collect();
            mean(&medians)
        };
        let (stretches, registers) = (0..STRETCHES.len(), 0..REGISTERS.len());
        for r in registers.clone() {
            let shares: Vec<f64> = stretches.clone().filter_map(|s| share(s, r)).collect();
            if let Some(value) = mean(&shares) {
                let low = REGISTERS[r];
                fields.push((format!("{name}_by_key.{stop}.from_{low}"), tenths(value)));
            }
        }
        for s in stretches {
            let shares: Vec<f64> = registers.clone().filter_map(|r| share(s, r)).collect();
            if let Some(value) = mean(&shares) {
                let when = STRETCHES[s].0;
                fields.push((format!("{name}_by_time.{stop}.{when}"), tenths(value)));
            }
        }
    }
    fields
}

/// How many dB louder the notes of `one` are than those of `other` on about
/// the same keys, by register, each a median.
pub fn louder(one: &[(u8, &Whole)], other: &[(u8, &Whole)]) -> [Option<f64>; REGISTERS.len()] {
    let near = |key: u8| {
        let near = other.iter().min_by_key(|(k, _)| k.abs_diff(key));
        near.filter(|(k, _)| k.abs_diff(key) <= 1)
    };
    core::array::from_fn(|r| {
        let own = one.iter().filter(|(key, _)| register(*key) == r);
        let louder = own.filter_map(|(key, w)| near(*key).map(|(_, o)| w.level - o.level));
        median(&louder.collect::<Vec<_>>()).map(tenths)
    })
}

/// The levels of `stop` against another, `by_register` or one for all keys.
pub fn levels(
    stop: &str,
    louder: [Option<f64>; REGISTERS.len()],
    by_register: bool,
) -> Vec<(String, f64)> {
    if by_register {
        let each = REGISTERS.iter().zip(louder);
        each.filter_map(|(low, l)| l.map(|l| (format!("level.{stop}.from_{low}"), l)))
            .collect()
    } else {
        let known: Vec<f64> = louder.into_iter().flatten().collect();
        let level = mean(&known).map(|l| (format!("level.{stop}"), tenths(l)));
        level.into_iter().collect()
    }
}

/// How much stronger in dB two strings plucked together are than the powers
/// of the two alone add up to: at each of [`TOGETHER_AT`] each partial, the
/// median over all partials of all notes, and by register their overtones
/// together, at the weakest moment of the usual note. 0 where the strings
/// drift apart at random; well below where their overtones cancel at once
/// and the note goes dull.
pub fn together(both: &[&Plucked], one: &[&Plucked], other: &[&Plucked]) -> Vec<(String, f64)> {
    let on = |notes: &[&Plucked], key: u8| notes.iter().find(|n| n.key == key).copied().cloned();
    let power = |level: f64| 10f64.powf(level / 10.0);
    let mut stronger = vec![Vec::new(); TIMES.len()];
    let mut overtones = vec![vec![Vec::new(); TIMES.len()]; REGISTERS.len()];
    for both in both {
        let (Some(one), Some(other)) = (on(one, both.key), on(other, both.key)) else {
            continue;
        };
        for at in 0..TIMES.len() {
            let partials = both.partials.iter().zip(&one.partials).zip(&other.partials);
            let partials = partials.take(ADDING).filter(|((b, _), _)| b.hz < ADDING_TO);
            let powers: Vec<(f64, f64)> = partials
                .filter_map(|((both, one), other)| {
                    let alone = power(one.level(at)?) + power(other.level(at)?);
                    Some((power(both.level(at)?), alone))
                })
                .collect();
            stronger[at].extend(powers.iter().map(|(both, alone)| db(both / alone)));
            if powers.len() > 2 {
                let (both_sum, alone) = powers[1..]
                    .iter()
                    .fold((0.0, 0.0), |sum, p| (sum.0 + p.0, sum.1 + p.1));
                overtones[register(both.key)][at].push(db(both_sum / alone));
            }
        }
    }
    let mut fields = Vec::new();
    for (name, at) in TOGETHER_AT {
        let value = median(&stronger[at]);
        fields.extend(value.map(|v| (format!("together.{name}"), tenths(v))));
    }
    for (low, times) in REGISTERS.iter().zip(&overtones) {
        let least = WEAKEST_WITHIN.filter_map(|at| median(&times[at]));
        if let Some(value) = least.reduce(f64::min) {
            fields.push((format!("together_least.from_{low}"), tenths(value)));
        }
    }
    fields
}

/// The gains of `one` and `other` in `mix`, by least squares: chiff sets
/// every note to the same loudness, so what a stop adds shows only in a
/// registration of both.
pub fn gains(mix: &[f64], one: &[f64], other: &[f64]) -> (f64, f64) {
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let (aa, ab, bb) = (dot(one, one), dot(one, other), dot(other, other));
    let (am, bm) = (dot(one, mix), dot(other, mix));
    let whole = aa * bb - ab * ab;
    ((am * bb - bm * ab) / whole, (bm * aa - am * ab) / whole)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn tone(partials: &[(f64, f64)]) -> Audio {
        let samples = (0..44_100).map(|i| {
            let t = f64::from(i) / 44_100.0;
            partials
                .iter()
                .map(|(hz, a)| a * (TAU * hz * t).cos())
                .sum()
        });
        Audio {
            samples: samples.collect(),
            rate: 44_100,
        }
    }

    #[test]
    fn hears_the_treble_and_its_loss() {
        let bright = Whole::of(
            &[tone(&[(440.0, 0.5), (3000.0, 0.05), (6000.0, 0.05)])],
            440.0,
        );
        let dull = Whole::of(&[tone(&[(440.0, 0.5), (3000.0, 0.05)])], 440.0);
        let shares = |w: &Whole| w.treble[1].clone().unwrap();
        assert!((shares(&bright)[0] + 17.0).abs() < 0.3, "{bright:?}");
        assert!((shares(&bright)[1] + 20.0).abs() < 0.3, "{bright:?}");
        assert_eq!(shares(&dull)[1], FAINTEST);
        let fields = treble("x", &[vec![(50, &bright)]]);
        assert!(fields.iter().any(|(f, _)| f == "above_5k_by_time.x.late"));
    }

    #[test]
    fn finds_the_gains_of_a_mix() {
        let (a, b) = (tone(&[(440.0, 0.5)]), tone(&[(440.0, 0.1), (660.0, 0.4)]));
        let mix = a.samples.iter().zip(&b.samples);
        let mix: Vec<f64> = mix.map(|(a, b)| 0.7 * a + 0.4 * b).collect();
        let (one, other) = gains(&mix, &a.samples, &b.samples);
        assert!((one - 0.7).abs() < 1e-6 && (other - 0.4).abs() < 1e-6);
    }
}
