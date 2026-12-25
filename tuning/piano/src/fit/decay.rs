//! How the partials die away: each piano's median curves, their mean, and
//! the two falling parts per point of the tables that follow it.

use super::grid::{COLUMNS, POINTS, ROWS, Squares, point, smooth, table};
use super::{Note, Source, median_of};
use chiff::tuning::{PIANO_KEYS as KEYS, PIANO_NUMBERS as NUMBERS, PianoTable};
use chiff_tune::measure::plucked::TIMES;
use std::f64::consts::LN_10;

/// The time the curves are read against, 0.1 s after the strike.
const FROM: usize = super::AT;

/// The level at each of [`TIMES`] against that at [`FROM`], per point of the
/// tables; NaN where it is not known, or most have sunk into the noise.
pub(super) type Curves = Vec<[f64; TIMES.len()]>;

/// The median curves of `notes`, one piano's, around each point.
pub(super) fn curves(notes: &[&Note], source: &Source) -> Curves {
    /// How near a partial has to lie, in keys and in octaves of its number.
    const NEAR: (f64, f64) = (3.5, 0.18);
    // A level that has sunk is lower than any other: minus infinity.
    let mut seen: Vec<(f64, f64, [f64; TIMES.len()])> = Vec::new();
    for note in notes.iter().filter(|n| n.layer >= source.falls_from) {
        for (i, partial) in note.partials.iter().enumerate() {
            let (Some(level), Some(noise)) = (partial.levels[FROM], partial.between[FROM]) else {
                continue;
            };
            if partial.hz < source.from_hz || level <= noise + 12.0 {
                continue;
            }
            let curve = std::array::from_fn(|t| match (partial.levels[t], partial.between[t]) {
                (Some(l), Some(b)) if l > b + 5.0 => l - level,
                (Some(_), _) => f64::NEG_INFINITY,
                (None, _) => f64::NAN,
            });
            seen.push((f64::from(note.key), ((i + 1) as f64).log2(), curve));
        }
    }
    let mut curves = vec![[f64::NAN; TIMES.len()]; POINTS];
    for (row, key) in KEYS.iter().enumerate() {
        for (column, n) in NUMBERS.iter().enumerate() {
            let near = |x: f64, reach: f64| -0.5 * (x / reach).powi(2);
            let weighed: Vec<_> = seen
                .iter()
                .map(|(k, octaves, curve)| {
                    let weight = near(k - key, NEAR.0) + near(octaves - n.log2(), NEAR.1);
                    (weight.exp(), curve)
                })
                .filter(|(weight, _)| *weight >= 0.1)
                .collect();
            let own = &mut curves[point(row, column)];
            for (t, own) in own.iter_mut().enumerate() {
                let values = weighed.iter().map(|(w, curve)| (curve[t], *w));
                let known: Vec<_> = values.filter(|(v, _)| !v.is_nan()).collect();
                if known.iter().map(|(_, w)| w).sum::<f64>() >= 1.2 {
                    *own = Some(median_of(known))
                        .filter(|m| m.is_finite())
                        .unwrap_or(f64::NAN);
                }
            }
            // Once most have sunk, they stay so.
            if let Some(sunk) = own[FROM..].iter().position(|v| v.is_nan()) {
                own[FROM + sunk..].fill(f64::NAN);
            }
        }
    }
    curves
}

/// The mean of the pianos' curves: of their slopes from each time to the
/// next, so that one ending sooner makes no step.
pub(super) fn mean(pianos: &[Curves]) -> Curves {
    (0..POINTS)
        .map(|at| {
            let mut curve = [0.0; TIMES.len()];
            for t in 1..TIMES.len() {
                let slopes = pianos.iter().map(|p| p[at][t] - p[at][t - 1]);
                let slopes: Vec<f64> = slopes.filter(|s| s.is_finite()).collect();
                curve[t] = curve[t - 1] + slopes.iter().sum::<f64>() / slopes.len() as f64;
            }
            let from = curve[FROM];
            curve.map(|v| v - from)
        })
        .collect()
}

/// The tables of the two parts, as unknowns: the logarithms of both losses,
/// then where the slower starts.
#[derive(Debug, Clone)]
pub(super) struct Falls(Vec<f64>);

impl Falls {
    pub(super) fn new(fast: &PianoTable, slow: &PianoTable, rest: &PianoTable) -> Falls {
        let tables = [fast, slow, rest].into_iter().flatten().flatten();
        Falls(tables.copied().collect())
    }

    pub(super) fn tables(&self) -> [PianoTable; 3] {
        std::array::from_fn(|i| table(&self.0[i * POINTS..][..POINTS]))
    }

    /// The faster part not slower than the other, the slower starting 3 dB
    /// down or lower.
    pub(super) fn held(mut self) -> Falls {
        for at in 0..POINTS {
            self.0[at] = self.0[at].max(self.0[POINTS + at] + 0.1);
            self.0[2 * POINTS + at] = self.0[2 * POINTS + at].min(-3.0);
        }
        self
    }

    /// The curve at one point, and at each time how it changes with the
    /// three unknowns there.
    fn curve(&self, at: usize) -> [(f64, [f64; 3]); TIMES.len()] {
        let (fast, slow) = (self.0[at].exp(), self.0[POINTS + at].exp());
        let rest = self.0[2 * POINTS + at];
        let share = 10f64.powf(rest.min(-0.5) / 10.0);
        let levels = TIMES.map(|t| {
            let (one, other) = ((-2.0 * fast * t).exp(), (-2.0 * slow * t).exp());
            let power = (1.0 - share) * one + share * other;
            let to_db = 10.0 / LN_10 / power;
            let by_rest = if rest < -0.5 {
                share * LN_10 / 10.0
            } else {
                0.0
            };
            let changes = [
                -to_db * (1.0 - share) * one * 2.0 * t * fast,
                -to_db * share * other * 2.0 * t * slow,
                to_db * (other - one) * by_rest,
            ];
            (10.0 * power.log10(), changes)
        });
        let (from, first) = levels[FROM];
        levels.map(|(level, changes)| {
            let changes = std::array::from_fn(|i| changes[i] - first[i]);
            (level - from, changes)
        })
    }

    /// The curves they give.
    pub(super) fn curves(&self) -> Curves {
        (0..POINTS)
            .map(|at| self.curve(at).map(|(level, _)| level))
            .collect()
    }

    /// The falls near these that follow `wanted`, as smooth a change of these
    /// as `stiff` asks (Levenberg and Marquardt).
    pub(super) fn follow(&self, wanted: &Curves, stiff: f64) -> Falls {
        let mut best = self.clone();
        let (mut squares, mut error) = self.asked(&best, wanted, stiff);
        let mut damping = 1e-2;
        for _ in 0..80 {
            let step = squares.solve(1e-9, damping);
            let next = Falls(best.0.iter().zip(&step).map(|(x, d)| x + d).collect());
            let (next_squares, next_error) = self.asked(&next, wanted, stiff);
            if next_error < error {
                let done = error - next_error < 1e-7 * error;
                (best, squares, error) = (next, next_squares, next_error);
                damping = f64::max(damping / 4.0, 1e-9);
                if done {
                    break;
                }
            } else {
                damping *= 5.0;
                if damping > 1e8 {
                    break;
                }
            }
        }
        best
    }

    /// The step asked of `falls` and how far they are off, squared.
    fn asked(&self, falls: &Falls, wanted: &Curves, stiff: f64) -> (Squares, f64) {
        /// How far a curve may be off in dB; more counts ever less.
        const OFF: f64 = 1.5;
        let mut squares = Squares::new(3 * POINTS);
        let mut error = 0.0;
        for (at, wanted) in wanted.iter().enumerate() {
            let curve = falls.curve(at);
            for ((level, changes), wanted) in curve.iter().zip(wanted).skip(1) {
                if !wanted.is_finite() {
                    continue;
                }
                let off = (level - wanted) / OFF;
                let bent = 4.0 * (off / 4.0).atan();
                let slope = 1.0 / (1.0 + (off / 4.0).powi(2)) / OFF;
                let line = (0..3).map(|i| (i * POINTS + at, slope * changes[i]));
                squares.add(&line.collect(), -bent, 1.0);
                error += bent * bent;
            }
            // The faster part no slower than the other.
            let excess = falls.0[POINTS + at] - falls.0[at] + 0.15;
            if excess > 0.0 {
                let line = vec![(POINTS + at, 5.0), (at, -5.0)];
                squares.add(&line, -5.0 * excess, 1.0);
                error += (5.0 * excess).powi(2);
            }
        }
        let shift: Vec<f64> = falls.0.iter().zip(&self.0).map(|(x, y)| x - y).collect();
        for (part, (even, near)) in [(1.2, 0.5), (1.2, 0.5), (0.12, 0.07)]
            .into_iter()
            .enumerate()
        {
            let mut lines = smooth(stiff * even, stiff * even);
            lines.extend((0..ROWS * COLUMNS).map(|at| vec![(at, near)]));
            for line in lines {
                let line = line.iter().map(|&(i, x)| (part * POINTS + i, x)).collect();
                let off = super::grid::dot(&line, &shift);
                squares.add(&line, -off, 1.0);
                error += off * off;
            }
        }
        (squares, error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn even(value: f64) -> PianoTable {
        [[value; COLUMNS]; ROWS]
    }

    #[test]
    fn it_finds_the_falls_of_a_curve() {
        let true_ones = Falls::new(&even(1.5), &even(-0.7), &even(-14.0));
        let start = Falls::new(&even(1.0), &even(-0.2), &even(-10.0));
        let found = start.follow(&true_ones.curves(), 1.0).curves();
        for (found, wanted) in found.iter().zip(true_ones.curves()) {
            for (found, wanted) in found.iter().zip(wanted) {
                assert!((found - wanted).abs() < 0.8, "{found} {wanted}");
            }
        }
    }
}
