//! A body fitted as few resonances over a smooth curve.

use crate::curve::{Squares, place, read, weight};
use crate::strings::points;
use chiff_tune::{Error, Result};
use std::f64::consts::{PI, TAU};

/// The Hz the smooth part is given at.
pub const RADIATION: [f64; 13] = [
    70.0, 100.0, 150.0, 220.0, 320.0, 480.0, 750.0, 1200.0, 2000.0, 3200.0, 5000.0, 7500.0, 10000.0,
];

/// The rate the resonances are computed at.
const RATE: f64 = 24_000.0;

/// What a body radiates.
pub struct Body {
    /// In dB at [`RADIATION`], against the strongest of all.
    pub radiation: [f64; 13],
    /// Each resonance's peak against the radiation around it, negative in
    /// opposite phase.
    pub gains: Vec<f64>,
}

/// The response at `at` Hz of a resonance at `hz` of quality `q`, about 1 at
/// its peak.
fn resonance(at: f64, hz: f64, q: f64) -> [f64; 2] {
    let radius = (-PI * hz / q / RATE).exp();
    let angle = TAU * hz / RATE;
    let (b, a1, a2) = (
        (1.0 - radius) * 2.0 * angle.sin(),
        -2.0 * radius * angle.cos(),
        radius * radius,
    );
    let turn = -TAU * at / RATE;
    let re = 1.0 + a1 * turn.cos() + a2 * (2.0 * turn).cos();
    let im = a1 * turn.sin() + a2 * (2.0 * turn).sin();
    let size = re * re + im * im;
    [b * re / size, -b * im / size]
}

/// The level in dB of the resonances `at` a point with `gains`, and how it
/// changes with each.
fn level(at: &[[f64; 2]], gains: &[f64]) -> (f64, Vec<f64>) {
    let sum = |part: usize| at.iter().zip(gains).map(|(h, g)| h[part] * g).sum::<f64>();
    let (re, im) = (1.0 + sum(0), sum(1));
    let size = re.hypot(im);
    let slope = 20.0 / 10f64.ln() / (size + 1e-3) / size.max(1e-9);
    let slopes = at.iter().map(|h| slope * (re * h[0] + im * h[1]));
    (20.0 * (size + 1e-3).log10(), slopes.collect())
}

/// The body of `target`, in dB at [`points`], with resonances at `modes`, as
/// Hz and quality; `stiff`, how little its smooth part bends. The best of the
/// fits from each combination of a weak and a strong gain in either phase.
pub fn fitted(target: &[f64], modes: &[(f64, f64)], stiff: f64) -> Result<Body> {
    const GAINS: [f64; 4] = [2.0, 6.0, -2.0, -6.0];
    let starts = 2 * GAINS.len().pow(modes.len() as u32 - 1);
    let hz = points();
    let at: Vec<Vec<[f64; 2]>> = hz
        .iter()
        .map(|&at| modes.iter().map(|&(hz, q)| resonance(at, hz, q)).collect())
        .collect();
    let best = (0..starts)
        .filter_map(|start| {
            let gain = |mode: u32| GAINS[start / GAINS.len().pow(mode) % GAINS.len()];
            // The sign of all tells nothing: the first is positive.
            let last = GAINS[start / GAINS.len().pow(modes.len() as u32 - 1)];
            let rest = (0..modes.len() as u32 - 1).map(gain);
            let gains = std::iter::once(last).chain(rest).collect();
            from(target, &hz, &at, stiff, gains)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let (_, mut radiation, gains) = best.ok_or_else(|| Error::new("no body".to_string()))?;
    let whole = hz
        .iter()
        .zip(&at)
        .map(|(&hz, at)| read(&RADIATION, &radiation, hz) + level(at, &gains).0);
    let top = whole.fold(f64::MIN, f64::max);
    radiation.iter_mut().for_each(|r| *r -= top);
    Ok(Body { radiation, gains })
}

/// The fit from `gains` on: its cost, radiation and gains.
fn from(
    target: &[f64],
    hz: &[f64],
    at: &[Vec<[f64; 2]>],
    stiff: f64,
    mut gains: Vec<f64>,
) -> Option<(f64, [f64; 13], Vec<f64>)> {
    let count = RADIATION.len();
    // The recordings hold little below the lowest string.
    let counts = |hz: f64| if hz < 82.0 { 0.1 } else { 1.0 };
    let mut radiation = [-20.0; 13];
    let mut cost = f64::INFINITY;
    let mut before = (radiation, gains.clone());
    for _ in 0..50 {
        let mut squares = Squares::new(count + gains.len(), 1e-4);
        squares.unbent(0, count, stiff);
        squares.hold(count..count + gains.len(), 0.3);
        // The step from here on: what is smooth stays so.
        for (i, row) in squares.a.iter().enumerate().take(count) {
            let bent: f64 = row.iter().zip(&radiation).map(|(a, r)| a * r).sum();
            squares.b[i] = 1e-4 * radiation[i] - bent;
        }
        cost = 0.0;
        for ((&hz, at), target) in hz.iter().zip(at).zip(target) {
            let (level, slopes) = level(at, &gains);
            let error = target - read(&RADIATION, &radiation, hz) - level;
            let usual = weight(error / 3.0);
            cost += counts(hz) / usual;
            let (i, t) = place(&RADIATION, hz);
            let mut unknowns = vec![(i, 1.0 - t), (i + 1, t)];
            unknowns.extend(slopes.iter().enumerate().map(|(m, s)| (count + m, *s)));
            squares.ask(&unknowns, error, counts(hz) * usual);
        }
        let bends = radiation.windows(3).map(|r| r[0] - 2.0 * r[1] + r[2]);
        cost += stiff / 18.0 * bends.map(|b| b * b).sum::<f64>();
        before = (radiation, gains.clone());
        let step = chiff_tune::least_squares::solve(squares.a, squares.b)?;
        for (r, step) in radiation.iter_mut().zip(&step) {
            *r += step;
        }
        for (g, step) in gains.iter_mut().zip(&step[count..]) {
            *g += step.clamp(-2.0, 2.0);
        }
    }
    cost.is_finite().then_some((cost, before.0, before.1))
}

/// `body` with what lies around `from` Hz moved to `to` Hz.
pub fn moved(body: &[f64], from: f64, to: f64) -> Vec<f64> {
    let hz = points();
    let nodes = [60.0, 0.6 * from, from, 2.2 * from, 20_000.0];
    hz.iter()
        .map(|&at| {
            let share = read(&nodes, &[0.0, 1.0, 1.0, 0.0, 0.0], at);
            read(&hz, body, at * (to / from).powf(-share))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body made of two resonances over a slope is found again.
    #[test]
    fn finds_the_resonances() {
        let modes = [(104.0, 18.0), (192.0, 13.0)];
        let made: Vec<f64> = points()
            .into_iter()
            .map(|hz| {
                let at = modes.map(|(mode, q)| resonance(hz, mode, q));
                -3.0 * (hz / 70.0).log2() + level(&at, &[5.0, -8.0]).0
            })
            .collect();
        let body = fitted(&made, &modes, 0.5).unwrap();
        assert!((body.gains[0] - 5.0).abs() < 0.5, "{:?}", body.gains);
        assert!((body.gains[1] + 8.0).abs() < 0.8, "{:?}", body.gains);
        let falls = body.radiation[7] - body.radiation[12];
        assert!((falls - 9.2).abs() < 0.5, "{falls}");
    }

    #[test]
    fn moves_a_peak() {
        let peak = |at: f64| move |hz: f64| -(12.0 * (hz / at).log2()).powi(2).min(400.0);
        let body: Vec<f64> = points().into_iter().map(peak(187.0)).collect();
        let moved = moved(&body, 187.0, 200.0);
        let top = (0..moved.len()).max_by(|&a, &b| moved[a].total_cmp(&moved[b]));
        let hz = points()[top.unwrap()];
        assert!((hz / 200.0 - 1.0).abs() < 0.04, "{hz}");
        assert_eq!(moved.last(), body.last());
    }
}
