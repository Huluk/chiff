//! Smooth tables over keys and partials that follow scattered values.

use chiff::tuning::{PIANO_KEYS as KEYS, PIANO_NUMBERS as NUMBERS, PianoTable};

pub(super) const ROWS: usize = KEYS.len();
pub(super) const COLUMNS: usize = NUMBERS.len();
pub(super) const POINTS: usize = ROWS * COLUMNS;

/// A line of a linear system: which unknowns it holds, each with its factor.
pub(super) type Line = Vec<(usize, f64)>;

/// The point of a table at `row` and `column`, as an unknown.
pub(super) fn point(row: usize, column: usize) -> usize {
    row * COLUMNS + column
}

pub(super) fn table(values: &[f64]) -> PianoTable {
    std::array::from_fn(|row| std::array::from_fn(|column| values[point(row, column)]))
}

pub(super) fn hz_of(key: f64) -> f64 {
    440.0 * 2f64.powf((key - 69.0) / 12.0)
}

/// Where partial `n` of `key` lies between a table's points, as chiff reads
/// it, but held beyond the ends.
pub(super) fn between(key: f64, n: f64) -> Line {
    let place = |points: &[f64], value: f64, octaves: bool| {
        let i = points.partition_point(|&p| p <= value).max(1) - 1;
        let i = i.min(points.len() - 2);
        let share = if octaves {
            (value / points[i]).ln() / (points[i + 1] / points[i]).ln()
        } else {
            (value - points[i]) / (points[i + 1] - points[i])
        };
        (i, share.clamp(0.0, 1.0))
    };
    let (row, down) = place(&KEYS, key, false);
    let (column, along) = place(&NUMBERS, n, true);
    vec![
        (point(row, column), (1.0 - down) * (1.0 - along)),
        (point(row + 1, column), down * (1.0 - along)),
        (point(row, column + 1), (1.0 - down) * along),
        (point(row + 1, column + 1), down * along),
    ]
}

pub(super) fn dot(line: &Line, values: &[f64]) -> f64 {
    line.iter().map(|&(i, factor)| factor * values[i]).sum()
}

/// Least squares, gathered line by line.
pub(super) struct Squares {
    size: usize,
    matrix: Vec<f64>,
    right: Vec<f64>,
}

impl Squares {
    pub(super) fn new(size: usize) -> Squares {
        Squares {
            size,
            matrix: vec![0.0; size * size],
            right: vec![0.0; size],
        }
    }

    /// Asks that `line` give `value`, counting `weight`.
    pub(super) fn add(&mut self, line: &Line, value: f64, weight: f64) {
        for &(i, a) in line {
            self.right[i] += weight * a * value;
            for &(j, b) in line {
                self.matrix[i * self.size + j] += weight * a * b;
            }
        }
    }

    /// The unknowns, each held to 0 by `ridge`, and by `share` of what else
    /// holds it (by Cholesky's decomposition).
    pub(super) fn solve(&self, ridge: f64, share: f64) -> Vec<f64> {
        let n = self.size;
        let mut a = self.matrix.clone();
        for i in 0..n {
            a[i * n + i] += ridge + share * a[i * n + i];
        }
        for i in 0..n {
            for j in 0..=i {
                let (row, other) = (&a[i * n..][..j], &a[j * n..][..j]);
                let sum: f64 = row.iter().zip(other).map(|(x, y)| x * y).sum();
                let left = a[i * n + j] - sum;
                a[i * n + j] = if i == j {
                    left.max(1e-300).sqrt()
                } else {
                    left / a[j * n + j]
                };
            }
        }
        let mut x = self.right.clone();
        for i in 0..n {
            let sum: f64 = (0..i).map(|k| a[i * n + k] * x[k]).sum();
            x[i] = (x[i] - sum) / a[i * n + i];
        }
        for i in (0..n).rev() {
            let sum: f64 = (i + 1..n).map(|k| a[k * n + i] * x[k]).sum();
            x[i] = (x[i] - sum) / a[i * n + i];
        }
        x
    }
}

/// How evenly a table is to run: `keys` against bends from key to key,
/// `numbers` from partial to partial; its last partial and its top key
/// going on flat.
pub(super) fn smooth(keys: f64, numbers: f64) -> Vec<Line> {
    let mut lines = Vec::new();
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let at = point(row, column);
            if row > 0 && row + 1 < ROWS {
                lines.push(bend(at - COLUMNS, at, at + COLUMNS, keys));
            }
            if column > 0 && column + 1 < COLUMNS {
                lines.push(bend(at - 1, at, at + 1, numbers));
            }
            if column + 1 == COLUMNS {
                lines.push(vec![(at, 0.5 * numbers), (at - 1, -0.5 * numbers)]);
            }
            if row + 1 == ROWS {
                lines.push(vec![(at, 0.3 * keys), (at - COLUMNS, -0.3 * keys)]);
            }
        }
    }
    lines
}

pub(super) fn bend(before: usize, at: usize, after: usize, weight: f64) -> Line {
    vec![(before, weight), (at, -2.0 * weight), (after, weight)]
}

/// A value read off a piano for partial `n` of `key`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Reading {
    /// Which of the pianos, and how much it counts among them.
    pub piano: usize,
    pub share: f64,
    pub key: f64,
    pub n: f64,
    pub value: f64,
    /// How much it counts among its piano's.
    pub weight: f64,
}

/// The table that follows `readings`, held by the `smooth` lines, however
/// many readings each piano has; those over 5 off count less, as if off in
/// proportion.
pub(super) fn follow(readings: &[Reading], smooth: &[Line], ridge: f64) -> Vec<f64> {
    let pianos = readings.iter().map(|r| r.piano + 1).max().unwrap_or(0);
    let mut counts = vec![0.0; pianos];
    for r in readings {
        counts[r.piano] += r.weight;
    }
    let weigh = |r: &Reading| r.share * r.weight / counts[r.piano];
    let all: f64 = readings.iter().map(weigh).sum();
    let lines: Vec<Line> = readings.iter().map(|r| between(r.key, r.n)).collect();
    let mut trust = vec![1.0; readings.len()];
    let mut values = vec![0.0; POINTS];
    for _ in 0..12 {
        let mut squares = Squares::new(POINTS);
        for ((r, line), trust) in readings.iter().zip(&lines).zip(&trust) {
            squares.add(line, r.value, 600.0 * weigh(r) / all * trust);
        }
        for line in smooth {
            squares.add(line, 0.0, 1.0);
        }
        values = squares.solve(ridge, 0.0);
        for ((r, line), trust) in readings.iter().zip(&lines).zip(&mut trust) {
            *trust = 1.0 / f64::max(1.0, (dot(line, &values) - r.value).abs() / 5.0);
        }
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_solves() {
        let mut squares = Squares::new(3);
        // 2x + y = 5, y - z = 1, x + z = 3 and one more that they fulfil.
        squares.add(&vec![(0, 2.0), (1, 1.0)], 5.0, 1.0);
        squares.add(&vec![(1, 1.0), (2, -1.0)], 1.0, 2.0);
        squares.add(&vec![(0, 1.0), (2, 1.0)], 3.0, 0.5);
        let x = squares.solve(0.0, 0.0);
        for (x, wanted) in x.iter().zip([1.0, 3.0, 2.0]) {
            assert!((x - wanted).abs() < 1e-9, "{x} {wanted}");
        }
    }

    #[test]
    fn it_follows_most_and_not_the_odd_one() {
        let mut readings = Vec::new();
        for key in 24..=102 {
            for n in 1..=40 {
                let (key, n) = (f64::from(key), f64::from(n));
                let odd = if key == 60.0 && n == 5.0 { 60.0 } else { 0.0 };
                readings.push(Reading {
                    piano: 0,
                    share: 1.0,
                    key,
                    n,
                    value: -0.1 * key - 6.0 * n.log2() + odd,
                    weight: 1.0,
                });
            }
        }
        let table = follow(&readings, &smooth(0.6, 0.3), 1e-6);
        let at = dot(&between(60.0, 5.0), &table);
        assert!((at - (-6.0 - 6.0 * 5f64.log2())).abs() < 0.6, "{at}");
    }
}
