//! One recorded note of a harp taken apart into its partials, each as the two
//! ways a string swings: near each other in pitch, one often dying away sooner
//! than the other, so that they beat.
//!
//! Where a partial lies is read off a spectrum; how fast its two swings turn
//! and fall, off how it goes on by itself, moved down to 0 Hz (matrix pencil);
//! how loud they start and in which phase, for all partials at once, off the
//! samples themselves.

use chiff_tune::least_squares::solve;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::spectrum::{hann, power_spectrum};
use rustfft::num_complex::Complex;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

use crate::notes::hz_of;

type C = Complex<f64>;

/// Partials are looked for up to here, in Hz.
const TOP: f64 = 10_500.0;

/// How long after the onset the swings are read from, and how long their
/// starts are fitted, in s.
const AFTER: f64 = 0.004;
const FITTED: f64 = 0.6;

/// How long a partial is followed, in s, and down to how many dB below its
/// start.
const FOLLOWED: f64 = 1.1;
const DEPTH: f64 = 38.0;

/// The most points a partial is followed at.
const POINTS: usize = 150;

/// The least a swing loses, per s: at 0 Hz, and more per Hz; less is the noise
/// it is read from. And the most.
const LEAST: (f64, f64) = (0.3, 0.001);
const MOST: f64 = 150.0;

/// How far off its partial a swing may lie, as a share of the string's pitch.
const OFF: f64 = 0.3;

/// The loss of a partial too short to follow, per s.
const SHORT: f64 = 60.0;

/// Two swings whose turns and losses differ by less than this per s are one.
const ALIKE: f64 = 2.0;

/// One of the ways a partial of a string swings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Swing {
    /// The partial's number.
    pub partial: u32,
    /// Its pitch as a multiple of the string's.
    pub ratio: f64,
    /// How fast it falls, per s, its size by e^-`loss`.
    pub loss: f64,
    /// Its size at the onset.
    pub size: f64,
    /// Its phase at the onset, a cosine's, in turns.
    pub phase: f64,
}

/// Where a note in `x` sets in: where it is half as loud, over 1 ms, as it gets
/// in the 90 ms after it is first heard.
pub fn onset(x: &[f64], rate: f64) -> usize {
    let over = (0.001 * rate) as usize;
    let mut sums = vec![0.0];
    for v in x {
        sums.push(sums[sums.len() - 1] + v * v);
    }
    // At i, the ms around it.
    let power: Vec<f64> = (0..x.len())
        .map(|i| sums[(i + over / 2 + 1).min(x.len())] - sums[i.saturating_sub(over / 2)])
        .collect();
    let most = |p: &[f64]| p.iter().copied().fold(0.0, f64::max);
    let first = &power[..power.len().min((2.0 * rate) as usize)];
    let heard = first.iter().position(|&p| p > 0.09 * most(first));
    let heard = heard.unwrap_or(0);
    let near = &power[heard..power.len().min(heard + (0.09 * rate) as usize)];
    let half = near.iter().position(|&p| p > 0.25 * most(near));
    heard + half.unwrap_or(0)
}

/// The note on `key` in `x`, taken apart.
pub fn measure(audio: &Audio, key: u8) -> Vec<Swing> {
    apart(audio, key).1
}

/// As [`measure`], and the Hz of its first partial.
pub fn apart(audio: &Audio, key: u8) -> (f64, Vec<Swing>) {
    let rate = f64::from(audio.rate);
    let x = &audio.samples;
    let start = onset(x, rate);
    let own = loudest(x, rate, start + (0.09 * rate) as usize, 0.5, {
        let hz = hz_of(key);
        (0.96 * hz, 1.04 * hz)
    });
    let from = start + (AFTER * rate) as usize;
    let mut poles = Vec::new();
    let mut stiffness = 2e-4;
    for partial in 1.. {
        let n = f64::from(partial);
        let stiff = |b: f64| ((1.0 + b * n * n) / (1.0 + b)).sqrt();
        let near = n * own * stiff(stiffness);
        if near >= TOP {
            break;
        }
        let hz = loudest(x, rate, from, 0.25, (near - 0.12 * own, near + 0.12 * own));
        if matches!(partial, 3 | 5 | 8 | 12) && hz > n * own {
            stiffness = (((hz / (n * own)).powi(2) - 1.0) / (n * n)).max(1e-6);
        }
        let (z, step) = followed(&x[from.min(x.len())..], rate, hz, own);
        let mut ways = turns(&z);
        // Too much alike to tell apart in the time they are fitted: one.
        if let [a, b] = ways[..]
            && (a / b).ln().norm() < ALIKE * step
        {
            ways = vec![(a + b) / 2.0];
        }
        if ways.is_empty() {
            poles.push((partial, hz, SHORT));
        }
        for way in ways {
            let off = way.arg() / TAU / step;
            if off.abs() < OFF * own {
                let loss = (-way.norm().ln() / step).clamp(LEAST.0 + LEAST.1 * hz, MOST);
                poles.push((partial, hz + off, loss));
            }
        }
    }
    let starts = starts(x, rate, start, &poles);
    let swings = poles.iter().zip(starts);
    let swing = |(&(partial, hz, loss), start): (&(u32, f64, f64), C)| Swing {
        partial,
        ratio: hz / own,
        loss,
        size: start.norm(),
        phase: start.arg() / TAU,
    };
    (own, swings.map(swing).collect())
}

/// The loudest pitch in `span`, over `seconds` from `from` on.
fn loudest(x: &[f64], rate: f64, from: usize, seconds: f64, span: (f64, f64)) -> f64 {
    let size = (seconds * rate) as usize;
    let padded = (8 * size).next_power_of_two();
    let power = power_spectrum(x, from as isize, size, padded);
    let bin = |hz: f64| (hz * padded as f64 / rate) as usize;
    let bins = bin(span.0)..=bin(span.1).min(power.len() - 1);
    let most = bins.max_by(|&a, &b| power[a].total_cmp(&power[b]));
    most.unwrap_or(0) as f64 * rate / padded as f64
}

/// The partial at `hz` of the note on `own` Hz in `x`, moved down to 0 Hz, until
/// it is [`DEPTH`] below its start; and the time between its points in s.
fn followed(x: &[f64], rate: f64, hz: f64, own: f64) -> (Vec<C>, f64) {
    let width = (4.0 / own * rate) as usize;
    let window = hann(width);
    let whole: f64 = window.iter().sum();
    let step = ((rate / own / 2.2) as usize).max(1);
    let x = &x[..x.len().min((FOLLOWED * rate) as usize)];
    let mut points: Vec<C> = (0..x.len().saturating_sub(width))
        .step_by(step)
        .map(|at| {
            let turned = x[at..at + width].iter().zip(&window).enumerate();
            let sum: C = turned
                .map(|(i, (v, w))| C::from_polar(v * w, -TAU * hz * (at + i) as f64 / rate))
                .sum();
            sum / whole
        })
        .collect();
    let first = points.iter().take(3).map(|z| z.norm()).fold(0.0, f64::max);
    let floor = first * 10f64.powf(-DEPTH / 20.0);
    if let Some(end) = points.iter().position(|z| z.norm() < floor) {
        points.truncate(end);
    }
    let every = (points.len() / POINTS).max(1);
    if every > 1 {
        let means = points.chunks_exact(every);
        points = means.map(|c| c.iter().sum::<C>() / every as f64).collect();
    }
    (points, (step * every) as f64 / rate)
}

/// By what the two swings in `z` turn from point to point, none of too few
/// points: the two strongest directions of its stretches, and how one stretch
/// follows from the one before.
fn turns(z: &[C]) -> Vec<C> {
    let length = (z.len() / 3).max(2);
    if z.len() < length + 4 || z.len() < 10 {
        return Vec::new();
    }
    let wide = length + 1;
    let mut products = vec![vec![C::ZERO; wide]; wide];
    for stretch in z.windows(wide) {
        for (row, a) in products.iter_mut().zip(stretch) {
            for (sum, b) in row.iter_mut().zip(stretch) {
                *sum += a * b.conj();
            }
        }
    }
    let dot = |a: &[C], b: &[C]| -> C { a.iter().zip(b).map(|(a, b)| a.conj() * b).sum() };
    let unit = |v: &mut Vec<C>| {
        let size = dot(v, v).re.sqrt().max(1e-300);
        v.iter_mut().for_each(|v| *v /= size);
    };
    // Subspace iteration, from a level stretch and a rising one.
    let mut two: [Vec<C>; 2] = [
        vec![C::ONE; wide],
        (0..wide)
            .map(|i| C::new(i as f64 - length as f64 / 2.0, 0.0))
            .collect(),
    ];
    for _ in 0..300 {
        for v in &mut two {
            *v = products
                .iter()
                .map(|row| row.iter().zip(&*v).map(|(a, b)| a * b).sum())
                .collect();
        }
        unit(&mut two[0]);
        let along = dot(&two[0], &two[1]);
        let first = two[0].clone();
        two[1]
            .iter_mut()
            .zip(first)
            .for_each(|(v, f)| *v -= along * f);
        unit(&mut two[1]);
    }
    // The matrix m by which their later rows follow from the earlier ones.
    let (early, late) = (|i: usize| &two[i][..length], |i: usize| &two[i][1..]);
    let a = [
        [0, 1].map(|j| dot(early(0), early(j))),
        [0, 1].map(|j| dot(early(1), early(j))),
    ];
    let b = [
        [0, 1].map(|j| dot(early(0), late(j))),
        [0, 1].map(|j| dot(early(1), late(j))),
    ];
    let det = a[0][0] * a[1][1] - a[0][1] * a[1][0];
    let m = |i: usize, j: usize| {
        let other = 1 - i;
        (a[other][other] * b[i][j] - a[i][other] * b[other][j]) / det
    };
    let (trace, product) = (m(0, 0) + m(1, 1), m(0, 0) * m(1, 1) - m(0, 1) * m(1, 0));
    let root = (trace * trace / 4.0 - product).sqrt();
    vec![trace / 2.0 + root, trace / 2.0 - root]
}

/// How each of `poles`, `(partial, Hz, loss)`, starts at the onset `start` in
/// `x`: together nearest to its samples, by least squares.
fn starts(x: &[f64], rate: f64, start: usize, poles: &[(u32, f64, f64)]) -> Vec<C> {
    let from = (AFTER * rate) as usize;
    let until = ((FITTED * rate) as usize).min(x.len() - start);
    let mut columns = Vec::with_capacity(2 * poles.len());
    for &(_, hz, loss) in poles {
        let turn = C::from_polar((-loss / rate).exp(), TAU * hz / rate);
        let mut now = C::from_polar(
            (-loss * from as f64 / rate).exp(),
            TAU * hz * from as f64 / rate,
        );
        let (mut re, mut im) = (Vec::new(), Vec::new());
        for _ in from..until {
            re.push(now.re);
            im.push(-now.im);
            now *= turn;
        }
        columns.extend([re, im]);
    }
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let count = columns.len();
    let mut products = vec![vec![0.0; count]; count];
    for i in 0..count {
        for j in 0..=i {
            products[i][j] = dot(&columns[i], &columns[j]);
            products[j][i] = products[i][j];
        }
    }
    // Held together a little, so that two swings alike do not start large and
    // against each other.
    let mean = (0..count).map(|i| products[i][i]).sum::<f64>() / count as f64;
    for (i, row) in products.iter_mut().enumerate() {
        row[i] += 1e-6 * mean;
    }
    let sound = &x[start + from..start + until];
    let right = columns.iter().map(|c| dot(c, sound)).collect();
    let found = solve(products, right).unwrap_or_else(|| vec![0.0; count]);
    let (pairs, _) = found.as_chunks::<2>();
    pairs.iter().map(|&[re, im]| C::new(re, im)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two swings a partial, close together, are found again: where they lie,
    /// how fast they fall and how they start.
    #[test]
    fn finds_the_swings_of_a_string() {
        let (rate, own) = (48_000, hz_of(64));
        let swing = |partial: u32, off: f64, loss: f64, size: f64, phase: f64| Swing {
            partial,
            ratio: f64::from(partial) * 2f64.powf(off / 1200.0),
            loss,
            size,
            phase,
        };
        let made = [
            swing(1, 0.0, 3.0, 0.5, 0.1),
            swing(1, 9.0, 1.0, 0.2, 0.6),
            swing(2, 0.0, 6.0, 0.2, 0.3),
            swing(2, -6.0, 2.0, 0.1, 0.2),
            swing(3, 1.0, 9.0, 0.1, 0.9),
        ];
        let at = |t: f64| -> f64 {
            let one = |s: &Swing| {
                s.size * (-s.loss * t).exp() * (TAU * (own * s.ratio * t + s.phase)).cos()
            };
            made.iter().map(one).sum()
        };
        let before = 4_800;
        let sample = |i: usize| match i.checked_sub(before) {
            Some(i) => at(i as f64 / f64::from(rate)),
            None => 0.0,
        };
        let samples: Vec<f64> = (0..2 * rate as usize).map(sample).collect();
        let began = onset(&samples, f64::from(rate));
        assert!(began.abs_diff(before) < 96, "{began}");
        let found = measure(&Audio { samples, rate }, 64);
        // Against the loudest swing, by which the string's pitch is read.
        let loudest = found.iter().max_by(|a, b| a.size.total_cmp(&b.size));
        let pitch = loudest.unwrap().ratio;
        for s in &made {
            let near = found.iter().filter(|f| f.partial == s.partial);
            let off = |f: &Swing| (f.ratio / pitch / s.ratio - 1.0).abs();
            let near = near.min_by(|a, b| off(a).total_cmp(&off(b))).unwrap();
            assert!(off(near) < 3e-4, "{s:?} {near:?}");
            assert!(
                (near.loss - s.loss).abs() < 0.15 * s.loss + 0.2,
                "{s:?} {near:?}"
            );
            assert!((near.size / s.size - 1.0).abs() < 0.15, "{s:?} {near:?}");
        }
        let others = found.iter().filter(|s| s.partial > 3);
        let loudest = others.map(|s| s.size).fold(0.0, f64::max);
        assert!(loudest < 0.01, "{loudest}");
    }
}
