//! Partials as sine and cosine parts: with a fast flutter, and off the whole
//! harmonics.

use core::f64::consts::PI;

use super::band_noise;
use crate::random::{Random, seed_for, shuffle};

/// Rate in Hz of the control points of a partial's level with a
/// [`FastFlutter`], whose fluctuation it carries up to a few hundred Hz.
pub(super) const FAST_CONTROL_RATE: f64 = 1000.0;

/// A fast flutter of each partial: its level and phase
/// fluctuating at random from `low` to `high` Hz, each partial on its
/// own course, partial n by `depths[n - 1]` of its level RMS and as many
/// radians RMS, those beyond the list by its last.
pub(crate) struct FastFlutter {
    pub(crate) depths: Vec<f64>,
    pub(crate) low: f64,
    pub(crate) high: f64,
}

/// The partials of `amplitudes` below the `below`th as
/// [`add_quadrature_partials`] takes them: their `gains`, if any, at
/// `points` control points at `control_rate`, times 1 + d m, with d p of
/// that a quarter period ahead. d is the partial's depth in `flutter`, m
/// and p noise of RMS 1 in its band over the first `measured` points,
/// drawn from `seed`.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::type_complexity)]
pub(super) fn flutter_fast(
    amplitudes: &[f64],
    flutter: &FastFlutter,
    gains: &[Option<Vec<f64>>],
    phases: Option<&[f64]>,
    below: f64,
    points: usize,
    measured: usize,
    control_rate: u32,
    seed: i64,
) -> (Vec<Option<Vec<f64>>>, Vec<Option<Vec<f64>>>) {
    let FastFlutter { depths, low, high } = flutter;
    let mut sines = vec![None; amplitudes.len()];
    let mut cosines = vec![None; amplitudes.len()];
    let mut n = 0;
    while n < amplitudes.len() && ((n + 1) as f64) < below {
        if amplitudes[n] == 0.0 {
            n += 1;
            continue;
        }
        let phase = phases.map_or(0.0, |phases| phases[n]);
        let a = amplitudes[n] * phase.cos();
        let b = amplitudes[n] * phase.sin();
        let depth = if depths.is_empty() {
            0.0
        } else {
            depths[n.min(depths.len() - 1)]
        };
        let course = |k: usize| {
            band_noise(
                points,
                control_rate,
                seed_for(k as i64, seed),
                *low,
                *high,
                measured,
            )
        };
        let (m, p) = (course(2 * n), course(2 * n + 1));
        let level = gains[n].as_deref();
        let mut sine = vec![0.0; points];
        let mut cosine = vec![0.0; points];
        for j in 0..points {
            let g = level.map_or(1.0, |level| level[j]);
            let (along, across) = (g * (1.0 + depth * m[j]), g * depth * p[j]);
            sine[j] = along * a - across * b;
            cosine[j] = along * b + across * a;
        }
        sines[n] = Some(sine);
        cosines[n] = Some(cosine);
        n += 1;
    }
    (sines, cosines)
}

/// How far apart in seconds the courses of [`flickered`] start in its
/// noise.
const COURSE_SPACING: f64 = 0.05;

/// How far in Hz a ratio of a [`Tone`] may set a partial from a whole
/// harmonic, so that its phase, turning against the harmonic, turns by
/// less than a 20th of a cycle between control points.
const MAX_TURN: f64 = FAST_CONTROL_RATE / 20.0;

/// Sine and cosine parts of partials, per partial, `None` where silent.
type Quadrature = (Vec<Option<Vec<f64>>>, Vec<Option<Vec<f64>>>);

/// The partials of `amplitudes`, starting at `phases` if given, as
/// [`add_quadrature_partials`] takes them: their `gains`, if any, at
/// `points` control points.
pub(super) fn quadrature(
    amplitudes: &[f64],
    gains: &[Option<Vec<f64>>],
    phases: Option<&[f64]>,
    points: usize,
) -> Quadrature {
    let mut sines = vec![None; amplitudes.len()];
    let mut cosines = vec![None; amplitudes.len()];
    for (n, &amplitude) in amplitudes.iter().enumerate() {
        if amplitude == 0.0 {
            continue;
        }
        let phase = phases.map_or(0.0, |phases| phases[n]);
        let (a, b) = (amplitude * phase.cos(), amplitude * phase.sin());
        let (sine, cosine) = match &gains[n] {
            None => (vec![a; points], vec![b; points]),
            Some(level) => (
                level[..points].iter().map(|&g| g * a).collect(),
                level[..points].iter().map(|&g| g * b).collect(),
            ),
        };
        sines[n] = Some(sine);
        cosines[n] = Some(cosine);
    }
    (sines, cosines)
}

/// The partials of `amplitudes` with `flutter` as [`flutter_fast`] makes
/// them, but their courses windows of one noise in its band, at offsets at
/// least [`COURSE_SPACING`] apart in a random order, each scaled to an RMS
/// of 1 over its first `measured` points: one noise for the tone instead
/// of two for each partial.
#[allow(clippy::too_many_arguments)]
pub(super) fn flickered(
    amplitudes: &[f64],
    flutter: &FastFlutter,
    gains: &[Option<Vec<f64>>],
    phases: Option<&[f64]>,
    points: usize,
    measured: usize,
    control_rate: u32,
    seed: i64,
) -> Quadrature {
    let FastFlutter { depths, low, high } = flutter;
    let depth_of = |n: usize| {
        if depths.is_empty() {
            0.0
        } else {
            depths[n.min(depths.len() - 1)]
        }
    };
    let steady: Vec<f64> = amplitudes
        .iter()
        .enumerate()
        .map(|(n, &amplitude)| if depth_of(n) == 0.0 { amplitude } else { 0.0 })
        .collect();
    let (mut sines, mut cosines) = quadrature(&steady, gains, phases, points);
    let flickering: Vec<usize> = (0..amplitudes.len())
        .filter(|&n| amplitudes[n] != 0.0 && depth_of(n) != 0.0)
        .collect();
    if flickering.is_empty() {
        return (sines, cosines);
    }
    let spacing = (COURSE_SPACING * f64::from(control_rate)).round() as usize;
    let courses = 2 * flickering.len();
    let length = points + courses * spacing;
    let noise = band_noise(length, control_rate, seed, *low, *high, length);
    let mut offsets: Vec<usize> = (0..courses).map(|k| k * spacing).collect();
    shuffle(&mut offsets, &mut Random::new(seed));
    let span = measured.min(points);
    let scale_at = |offset: usize| {
        let mut sum = 0.0;
        for value in &noise[offset..offset + span] {
            sum += value * value;
        }
        if sum == 0.0 {
            0.0
        } else {
            (span as f64 / sum).sqrt()
        }
    };
    for (k, &n) in flickering.iter().enumerate() {
        let phase = phases.map_or(0.0, |phases| phases[n]);
        let a = amplitudes[n] * phase.cos();
        let b = amplitudes[n] * phase.sin();
        let (m, p) = (offsets[2 * k], offsets[2 * k + 1]);
        let (along, across) = (depth_of(n) * scale_at(m), depth_of(n) * scale_at(p));
        let level = gains[n].as_deref();
        let mut sine = vec![0.0; points];
        let mut cosine = vec![0.0; points];
        for j in 0..points {
            let g = level.map_or(1.0, |level| level[j]);
            let (x, y) = (g * (1.0 + along * noise[m + j]), g * across * noise[p + j]);
            sine[j] = x * a - y * b;
            cosine[j] = x * b + y * a;
        }
        sines[n] = Some(sine);
        cosines[n] = Some(cosine);
    }
    (sines, cosines)
}

/// The partials of `sines` and `cosines`, partial n at `ratios[n]` times
/// `hz`, as [`add_quadrature_partials`] takes them at `hz`: each on the
/// harmonic nearest its ratio, its phase turning steadily by the rest, at
/// control points `step` samples apart at `sample_rate`; those on one
/// harmonic summed, those at or above Nyquist left out. A ratio further
/// from a whole harmonic than [`MAX_TURN`] Hz, or below the first, is
/// held there.
pub(super) fn on_harmonics(
    sines: &[Option<Vec<f64>>],
    cosines: &[Option<Vec<f64>>],
    ratios: &[f64],
    hz: f64,
    sample_rate: u32,
    step: usize,
) -> Quadrature {
    let half = f64::from(sample_rate) / 2.0;
    let count = ratios.len().min(sines.len());
    let (mut highest, mut stride) = (0, 0);
    for n in 0..count {
        if let Some(sine) = &sines[n]
            && ratios[n] * hz < half
        {
            highest = highest.max((ratios[n].round() as usize).max(1));
            stride = stride.max(sine.len());
        }
    }
    let mut widths: Vec<Option<usize>> = vec![None; highest];
    let mut flat_sine = vec![0.0; highest * stride];
    let mut flat_cosine = vec![0.0; highest * stride];
    for n in 0..count {
        let ratio = ratios[n];
        let (Some(sine), Some(cosine)) = (&sines[n], &cosines[n]) else {
            continue;
        };
        if ratio * hz >= half {
            continue;
        }
        let whole = (ratio.round() as usize).max(1);
        let rest = (ratio - whole as f64) * hz;
        let turn =
            2.0 * PI * rest.clamp(-MAX_TURN, MAX_TURN) * step as f64 / f64::from(sample_rate);
        let points = sine.len();
        widths[whole - 1].get_or_insert(points);
        let base = (whole - 1) * stride;
        let (along, across) = (turn.cos(), turn.sin());
        let (mut c, mut s) = (1.0, 0.0);
        for j in 0..points {
            flat_sine[base + j] += sine[j] * c - cosine[j] * s;
            flat_cosine[base + j] += sine[j] * s + cosine[j] * c;
            let next = c * along - s * across;
            s = s * along + c * across;
            c = next;
        }
    }
    let cut = |flat: &[f64], h: usize| {
        widths[h].map(|width| flat[h * stride..h * stride + width].to_vec())
    };
    (
        (0..highest).map(|h| cut(&flat_sine, h)).collect(),
        (0..highest).map(|h| cut(&flat_cosine, h)).collect(),
    )
}
