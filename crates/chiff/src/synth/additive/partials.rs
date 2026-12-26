//! The partials summed, and how loud their sum is.

use core::f64::consts::PI;

use crate::synth::loudness::{loudest_of_powers, weight_at};

/// How loud the partials of a tone are over its reference.
pub(super) struct PartialLevel {
    /// The loudness in LUFS of their loudest 400 ms.
    pub(super) loudest: f64,
    pub(super) rms: f64,
}

/// The power of partial n + 1 at control point j, times 2, from its sine
/// and cosine parts; none where it is silent.
pub(super) fn power_of(
    sines: &[Option<Vec<f64>>],
    cosines: &[Option<Vec<f64>>],
) -> impl Fn(usize, usize) -> Option<f64> {
    move |n, j| match (sines.get(n)?, cosines.get(n)?) {
        (Some(sine), Some(cosine)) => Some(sine[j] * sine[j] + cosine[j] * cosine[j]),
        _ => Some(0.0),
    }
}

/// The level of the partials of `hz` below Nyquist over the first
/// `measured` samples, worked out from the `power`, times 2, of partial
/// n + 1 at the control points, `step` samples apart; none past the last.
pub(super) fn level_of(
    power: &dyn Fn(usize, usize) -> Option<f64>,
    hz: f64,
    sample_rate: u32,
    step: usize,
    measured: usize,
) -> PartialLevel {
    let rate = f64::from(sample_rate);
    let weight = weight_at(sample_rate);
    let points = (measured / step).max(1);
    let mut heard = vec![0.0; points];
    let mut whole = 0.0;
    let below = |n: &usize| (n + 1) as f64 * hz < rate / 2.0;
    for n in (0..).take_while(below) {
        if power(n, 0).is_none() {
            break;
        }
        let weight = weight((n + 1) as f64 * hz) / 2.0;
        for (j, heard) in heard.iter_mut().enumerate() {
            let power = power(n, j).unwrap_or(0.0);
            *heard += weight * power;
            whole += power / 2.0;
        }
    }
    PartialLevel {
        loudest: loudest_of_powers(&heard, rate / step as f64),
        rms: (whole / points as f64).sqrt(),
    }
}

/// Samples of a partial computed side by side.
const LANES: usize = 8;

/// Adds partials n + 1 of `hz` given by their sine and cosine parts,
/// `sines[n]` and `cosines[n]`, one per `step` samples, linearly
/// interpolated in between, to `into`; those at or above Nyquist left
/// out. `bend` shifts the frequency by that fraction per sample.
///
/// Sine and cosine of the fundamental's phase are taken once per sample,
/// those of the harmonics follow by the recurrence sin((n+1)p) = 2 cos p
/// sin(np) − sin((n−1)p), and as well for the cosines.
pub(super) fn add_quadrature_partials(
    into: &mut [f64],
    sample_rate: u32,
    hz: f64,
    bend: Option<&[f64]>,
    sines: &[Option<Vec<f64>>],
    cosines: &[Option<Vec<f64>>],
    step: usize,
) {
    let part = |parts: &[Option<Vec<f64>>], n: usize, j: usize| {
        let part = parts[n].as_ref();
        part.map(|part| (part[j], part[j + 1])).unwrap_or_default()
    };
    let sounds = |n: usize| sines[n].is_some();
    let count = below_nyquist(sines.len(), sounds, hz, sample_rate);
    add_harmonics::<true>(into, sample_rate, hz, bend, count, step, |n, j| {
        [part(sines, n, j), part(cosines, n, j)]
    });
}

/// Adds the harmonics of `hz` to `values`, harmonic n at `amplitudes[n -
/// 1]`, starting at `phases[n - 1]` if given, else at 0. `bend` shifts
/// the frequency by that fraction per sample. The level of harmonic n
/// follows `gains[n - 1]`, if given, one per `step` samples, linearly
/// interpolated in between. Harmonics at or above Nyquist are left out.
#[allow(clippy::too_many_arguments)]
pub(super) fn add_partials(
    values: &mut [f64],
    sample_rate: u32,
    hz: f64,
    amplitudes: &[f64],
    bend: Option<&[f64]>,
    phases: Option<&[f64]>,
    gains: &[Option<&[f64]>],
    step: usize,
) {
    let sounds = |n: usize| amplitudes[n] != 0.0;
    let count = below_nyquist(amplitudes.len(), sounds, hz, sample_rate);
    let gain = |n: usize, j: usize| gains[n].map_or((1.0, 1.0), |gains| (gains[j], gains[j + 1]));
    let Some(phases) = phases else {
        add_harmonics::<false>(values, sample_rate, hz, bend, count, step, |n, j| {
            let (now, next) = gain(n, j);
            [(amplitudes[n] * now, amplitudes[n] * next), (0.0, 0.0)]
        });
        return;
    };
    let parts: Vec<[f64; 2]> = phases
        .iter()
        .zip(amplitudes)
        .map(|(phase, a)| [a * phase.cos(), a * phase.sin()])
        .collect();
    add_harmonics::<true>(values, sample_rate, hz, bend, count, step, |n, j| {
        let (now, next) = gain(n, j);
        parts[n].map(|part| (part * now, part * next))
    });
}

/// Up to which of `count` harmonics of `hz` below Nyquist one `sounds`.
fn below_nyquist(count: usize, sounds: impl Fn(usize) -> bool, hz: f64, sample_rate: u32) -> usize {
    let half = f64::from(sample_rate) / 2.0;
    (0..count)
        .take_while(|&n| (n + 1) as f64 * hz < half)
        .filter(|&n| sounds(n))
        .last()
        .map_or(0, |n| n + 1)
}

/// Adds the first `count` harmonics of `hz` to `into`, their frequency
/// shifted by the fraction `bend` per sample: harmonic n + 1 with the sine
/// and the cosine part that `parts` gives for n and j, each as it is at
/// sample j `step` and at the next multiple of `step`, linearly
/// interpolated in between. Without `COSINES`, those parts are 0.
fn add_harmonics<const COSINES: bool>(
    into: &mut [f64],
    sample_rate: u32,
    hz: f64,
    bend: Option<&[f64]>,
    count: usize,
    step: usize,
    parts: impl Fn(usize, usize) -> [(f64, f64); 2],
) {
    if count == 0 {
        return;
    }
    let omega = 2.0 * PI * hz / f64::from(sample_rate);
    let mut phase = 0.0;
    // Each harmonic's sine and cosine part and what they rise by per sample.
    let mut levels = vec![[0.0; 4]; count];
    for (j, values) in into.chunks_mut(step).enumerate() {
        for (n, level) in levels.iter_mut().enumerate() {
            let [(a, next_a), (b, next_b)] = parts(n, j);
            let slope = |from: f64, to: f64| (to - from) / step as f64;
            *level = [a, b, slope(a, next_a), slope(b, next_b)];
        }
        for (k, values) in values.chunks_mut(LANES).enumerate() {
            let mut phases = [0.0; LANES];
            for (i, at) in phases.iter_mut().enumerate().take(values.len()) {
                *at = phase;
                phase += match bend {
                    None => omega,
                    Some(bend) => omega * (1.0 + bend[j * step + k * LANES + i]),
                };
                if phase > PI {
                    phase -= 2.0 * PI;
                }
            }
            let after: [f64; LANES] = core::array::from_fn(|i| (k * LANES + i) as f64);
            let (mut s, mut c) = sines_and_cosines(phases);
            let twice = c.map(|c| 2.0 * c);
            let (mut s_before, mut c_before) = ([0.0; LANES], [1.0; LANES]);
            let mut sum = [0.0; LANES];
            for &[a, b, up_a, up_b] in &levels {
                for i in 0..LANES {
                    sum[i] += (a + after[i] * up_a) * s[i];
                    let next = twice[i] * s[i] - s_before[i];
                    s_before[i] = s[i];
                    s[i] = next;
                }
                if COSINES {
                    for i in 0..LANES {
                        sum[i] += (b + after[i] * up_b) * c[i];
                        let next = twice[i] * c[i] - c_before[i];
                        c_before[i] = c[i];
                        c[i] = next;
                    }
                }
            }
            for (value, sum) in values.iter_mut().zip(sum) {
                *value += sum;
            }
        }
    }
}

/// The sine and cosine of each of `angles`, from −π to π, to within 1e-15:
/// by their series at half the angle, side by side.
fn sines_and_cosines(angles: [f64; LANES]) -> ([f64; LANES], [f64; LANES]) {
    /// The series of x − sin x over x³ and of 1 − cos x over x², by x².
    const SERIES: [(f64, f64); 10] = {
        let mut series = [(0.0, 0.0); 10];
        let (mut k, mut factorial, mut sign) = (0, 2.0, 1.0);
        while k < 10 {
            let odd = (2 * k + 3) as f64;
            series[k] = (sign / (factorial * odd), sign / factorial);
            factorial *= odd * (odd + 1.0);
            sign = -sign;
            k += 1;
        }
        series
    };
    let half = angles.map(|angle| 0.5 * angle);
    let square = half.map(|x| x * x);
    let (mut p, mut q) = ([0.0; LANES], [0.0; LANES]);
    for &(sine, cosine) in SERIES.iter().rev() {
        for i in 0..LANES {
            p[i] = p[i] * square[i] + sine;
            q[i] = q[i] * square[i] + cosine;
        }
    }
    let (mut sines, mut cosines) = ([0.0; LANES], [0.0; LANES]);
    for i in 0..LANES {
        let sine = half[i] - half[i] * square[i] * p[i];
        let cosine = 1.0 - square[i] * q[i];
        sines[i] = 2.0 * sine * cosine;
        cosines[i] = 1.0 - 2.0 * sine * sine;
    }
    (sines, cosines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_sines_and_cosines() {
        for k in -400..=400 {
            let angle = PI * f64::from(k) / 400.0;
            let (sines, cosines) = sines_and_cosines([angle; LANES]);
            assert!((sines[0] - angle.sin()).abs() < 1e-15, "{angle}");
            assert!((cosines[0] - angle.cos()).abs() < 1e-15, "{angle}");
        }
    }
}
