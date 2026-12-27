//! What the recorded plucks say together: how a string sounds on the whole, how
//! it stands to its neighbours, and how much one pluck differs from another.

use crate::partials::Swing;
use chiff_tune::measure::{db, median};
use std::collections::BTreeMap;

/// A recorded pluck: its key and the swings of its string.
pub type Pluck = (u8, Vec<Swing>);

/// When partials are compared, in s after the onset.
const AT: f64 = 0.06;

/// Partials this many dB below the note count as so weak, no weaker.
const WEAKEST: f64 = -45.0;

/// Added to a loss before its logarithm is taken, per s, so that the slowest
/// ones count as alike.
const LEAST_LOSS: f64 = 0.3;

/// The most a partial is moved, in dB, and in the logarithm of its loss.
const MOST: (f64, f64) = (15.0, 0.7);

/// The partials whose spread is told apart; those above have that of the
/// others together.
pub const APART: usize = 12;

/// Of each partial of a note its level in dB at [`AT`] against the whole, and
/// the logarithm of its loss.
type Shape = BTreeMap<u32, (f64, f64)>;

fn shape(swings: &[Swing]) -> Shape {
    let mut sums: BTreeMap<u32, (f64, f64)> = BTreeMap::new();
    for s in swings {
        let power = (s.size * (-s.loss * AT).exp()).powi(2);
        let sum = sums.entry(s.partial).or_default();
        sum.0 += power;
        sum.1 += power * (s.loss + LEAST_LOSS).ln();
    }
    let whole: f64 = sums.values().map(|sum| sum.0).sum();
    let of = |(n, (power, losses))| (n, (db(power / whole).max(WEAKEST), losses / power));
    sums.into_iter()
        .filter(|sum| sum.1.0 > 0.0)
        .map(of)
        .collect()
}

/// `swings` with each partial moved `share` of the way to what `to` says of it.
fn moved(swings: &[Swing], to: impl Fn(u32) -> Option<(f64, f64)>, share: f64) -> Vec<Swing> {
    let own = shape(swings);
    let towards = |s: &Swing| {
        let (Some(from), Some(to)) = (own.get(&s.partial), to(s.partial)) else {
            return *s;
        };
        let level = (share * (to.0 - from.0)).clamp(-MOST.0, MOST.0);
        let loss = (share * (to.1 - from.1)).clamp(-MOST.1, MOST.1);
        Swing {
            size: s.size * 10f64.powf(level / 20.0),
            loss: ((s.loss + LEAST_LOSS) * loss.exp() - LEAST_LOSS).max(0.1),
            ..*s
        }
    };
    swings.iter().map(towards).collect()
}

/// The string between its plucks: the first, its partials as strong and falling
/// as fast as those of all on average.
pub fn between(plucks: &[&[Swing]]) -> Vec<Swing> {
    let shapes: Vec<Shape> = plucks.iter().map(|p| shape(p)).collect();
    let mean = |n: u32| {
        let of: Option<Vec<(f64, f64)>> = shapes.iter().map(|s| s.get(&n).copied()).collect();
        let of = of?;
        let count = of.len() as f64;
        let sum = of.iter().fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
        Some((sum.0 / count, sum.1 / count))
    };
    moved(plucks[0], mean, 1.0)
}

/// `strings` each moved `share` of the way to the mean of those less than
/// `within` semitones off, itself among them, the nearest counting most;
/// partials that fewer than three of them have stay.
pub fn evened(strings: &[Pluck], share: f64, within: f64) -> Vec<Pluck> {
    let shapes: Vec<(u8, Shape)> = strings.iter().map(|(key, s)| (*key, shape(s))).collect();
    let around = |key: u8, n: u32| {
        let mut sum = (0.0, 0.0);
        let (mut whole, mut count) = (0.0, 0);
        for (other, shape) in &shapes {
            let weight = 1.0 - f64::from(other.abs_diff(key)) / within;
            if let Some(partial) = shape.get(&n)
                && weight > 0.0
            {
                sum = (sum.0 + weight * partial.0, sum.1 + weight * partial.1);
                whole += weight;
                count += 1;
            }
        }
        (count >= 3).then_some((sum.0 / whole, sum.1 / whole))
    };
    let even = |(key, s): &Pluck| (*key, moved(s, |n| around(*key, n), share));
    strings.iter().map(even).collect()
}

/// How much one pluck of a string differs from its others.
#[derive(Debug, Clone, Default)]
pub struct Spread {
    /// The standard deviation of the level of each partial, in dB; the last
    /// goes for those above, too.
    pub levels: Vec<f64>,
    /// That of the logarithm of a partial's loss.
    pub losses: f64,
}

/// The spread between two plucks each of the same string, equally strong: from
/// the quartiles of their differences, so that a partial taken apart wrongly
/// hardly counts.
pub fn spread(pairs: &[(&[Swing], &[Swing])]) -> Spread {
    let mut found: BTreeMap<usize, (Vec<f64>, Vec<f64>)> = BTreeMap::new();
    for (one, other) in pairs {
        let (one, other) = (shape(one), shape(other));
        for (n, a) in &one {
            if let Some(b) = other.get(n)
                && a.0.min(b.0) > WEAKEST
            {
                let at = found.entry((*n as usize).min(APART + 1)).or_default();
                at.0.push(b.0 - a.0);
                at.1.push(b.1 - a.1);
            }
        }
    }
    let (levels, losses): (Vec<f64>, Vec<f64>) = found
        .values()
        .map(|(levels, losses)| (deviation(levels), deviation(losses)))
        .unzip();
    Spread {
        levels,
        losses: median(&losses).unwrap_or(0.0),
    }
}

/// The standard deviation of one of two values, by the quartiles of their
/// `differences`, as if those were normal.
fn deviation(differences: &[f64]) -> f64 {
    let mut sorted = differences.to_vec();
    sorted.sort_by(f64::total_cmp);
    let at = |share: f64| sorted[(share * (sorted.len() - 1) as f64).round() as usize];
    (at(0.75) - at(0.25)) / 1.349 / 2f64.sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string(levels: &[f64], loss: f64) -> Vec<Swing> {
        let swing = |(i, &level): (usize, &f64)| Swing {
            partial: i as u32 + 1,
            ratio: i as f64 + 1.0,
            loss,
            size: 10f64.powf(level / 20.0),
            phase: 0.25,
        };
        levels.iter().enumerate().map(swing).collect()
    }

    fn against(swings: &[Swing]) -> f64 {
        db(swings[1].size.powi(2)) - db(swings[0].size.powi(2))
    }

    #[test]
    fn lies_between_its_plucks() {
        let (one, other) = (string(&[0.0, -10.0], 1.0), string(&[0.0, -20.0], 4.0));
        let mean = between(&[&one, &other]);
        assert!((against(&mean) + 15.0).abs() < 1.0, "{}", against(&mean));
        assert!(mean.iter().all(|s| s.loss > 1.5 && s.loss < 3.0));
        assert_eq!(between(&[&one]).len(), 2);
        assert!((against(&between(&[&one])) + 10.0).abs() < 1e-9);
    }

    /// One that stands out comes half way, the others hardly move.
    #[test]
    fn draws_a_string_to_its_neighbours() {
        let strings: Vec<Pluck> = (60..=70)
            .map(|key| {
                let second = if key == 65 { 0.0 } else { -20.0 };
                (key, string(&[0.0, second], 2.0))
            })
            .collect();
        let even = evened(&strings, 0.5, 6.0);
        let out = against(&even[5].1);
        assert!((-10.0..-7.0).contains(&out), "{out}");
        assert!((against(&even[0].1) + 20.0).abs() < 1.5);
        let as_was = evened(&strings, 0.0, 6.0);
        assert!((against(&as_was[5].1)).abs() < 1e-9);
        // Too few around.
        let far = evened(&strings[4..6], 1.0, 6.0);
        assert!((against(&far[1].1)).abs() < 1e-9);
    }

    #[test]
    fn measures_how_much_plucks_differ() {
        let plucks: Vec<_> = (0..200)
            .map(|i| {
                // Evenly from -4 to 4 dB, half of it between the quartiles.
                let off = 4.0 * (f64::from(i) / 99.5 - 1.0);
                (string(&[0.0, -30.0], 1.0), string(&[0.0, -30.0 + off], 1.0))
            })
            .collect();
        let pairs: Vec<_> = plucks.iter().map(|(a, b)| (&a[..], &b[..])).collect();
        let spread = spread(&pairs);
        assert!(spread.levels[0] < 0.05 && spread.losses < 1e-9);
        assert!((spread.levels[1] - 4.0 / 1.349 / 2f64.sqrt()).abs() < 0.1);
    }
}
