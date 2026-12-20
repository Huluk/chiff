//! Loudness after ITU-R BS.1770.

use super::filters::{Biquad, filter_in_place};
use crate::math;
use crate::signal::{from_db, peak_of, power_db};

/// Loudness in LUFS that every note is set to, over its loudest 400 ms.
const NOTE_LOUDNESS: f64 = -16.0;

/// Highest sample magnitude of a note, −1 dBFS.
pub(crate) const MAX_PEAK: f64 = 0.89;

/// `samples` at `rate` set to note loudness, in place: −16 LUFS over the
/// loudest 400 ms, the peak at most [`MAX_PEAK`]. `weighted` is a work
/// buffer.
pub(crate) fn with_note_loudness(samples: &mut [f32], rate: u32, weighted: &mut Vec<f64>) {
    let gain = note_loudness_gain_of(samples, rate, weighted);
    if gain == 1.0 {
        return;
    }
    for sample in samples {
        // parity: 5
        *sample = (f64::from(*sample) * gain) as f32;
    }
}

/// The gain [`with_note_loudness`] scales `samples` at `rate` by: of
/// the f32 samples of a sound, or of an additive tone before its store.
// parity: 5
pub(crate) fn note_loudness_gain_of<T: Copy + Into<f64>>(
    samples: &[T],
    rate: u32,
    weighted: &mut Vec<f64>,
) -> f64 {
    note_loudness_gain(loudest_of(samples, rate, weighted), peak_of(samples))
}

/// The gain that sets a sound whose loudest 400 ms are `loudest` LUFS and
/// whose peak is `peak` to note loudness.
fn note_loudness_gain(loudest: f64, peak: f64) -> f64 {
    if !loudest.is_finite() || peak == 0.0 {
        return 1.0;
    }
    math::min(from_db(NOTE_LOUDNESS - loudest), MAX_PEAK / peak)
}

/// The loudness of the loudest 400 ms block of `samples` at `rate`, in
/// LUFS, K-weighted; a sound shorter than a block is one block.
pub(crate) fn loudest_of<T: Copy + Into<f64>>(
    samples: &[T],
    rate: u32,
    weighted: &mut Vec<f64>,
) -> f64 {
    weighted.clear();
    weighted.extend(samples.iter().map(|&s| s.into()));
    for filter in k_weighting(rate) {
        filter_in_place(filter, weighted);
    }
    weighted_loudest(weighted, rate)
}

/// Loudness in LUFS of a K-weighted signal of `mean_square`.
fn lufs(mean_square: f64) -> f64 {
    -0.691 + power_db(mean_square)
}

/// [`loudest_of`] of `x`, already weighted.
fn weighted_loudest(x: &[f64], rate: u32) -> f64 {
    // parity: 10
    let rate = f64::from(rate);
    let block = x.len().min((0.4 * rate).round() as usize);
    let step = (0.1 * rate).round() as usize;
    let blocks = if block == 4 * step {
        sliced(x, step)
    } else {
        let mut blocks = Vec::new();
        let mut from = 0;
        while from + block <= x.len() {
            blocks.push(energy(x, from, from + block) / block as f64);
            from += step;
        }
        blocks
    };
    match blocks.split_first() {
        None => f64::NAN,
        Some((&first, rest)) => lufs(rest.iter().fold(first, |m, &b| math::max(m, b))),
    }
}

/// Mean squares of the blocks of four slices of `step` samples of `x`, one
/// block starting at each slice: each slice summed once.
fn sliced(x: &[f64], step: usize) -> Vec<f64> {
    let mut slices = Vec::new();
    let mut from = 0;
    while from + step <= x.len() {
        slices.push(energy(x, from, from + step));
        from += step;
    }
    slices
        .windows(4)
        .map(|s| (s[0] + s[1] + s[2] + s[3]) / (4 * step) as f64)
        .collect()
}

/// The sum of the squares of `x` from `from` to `to`.
fn energy(x: &[f64], from: usize, to: usize) -> f64 {
    let mut sum = 0.0;
    for &v in &x[from..to] {
        sum += v * v;
    }
    sum
}

/// The K-weighting of ITU-R BS.1770 at `rate`: a shelf of +4 dB above
/// about 1.5 kHz, then a high-pass at 38 Hz, designed for any rate as by
/// pyloudnorm.
fn k_weighting(rate: u32) -> [Biquad; 2] {
    // parity: 7
    use core::f64::consts::{FRAC_1_SQRT_2, PI};
    let rate = f64::from(rate);
    let a = math::pow(10.0, 4.0 / 40.0);
    let w = 2.0 * PI * 1500.0 / rate;
    let alpha = math::sin(w) / (2.0 * FRAC_1_SQRT_2);
    let cos = math::cos(w);
    let root = 2.0 * math::sqrt(a) * alpha;
    let a0 = (a + 1.0) - (a - 1.0) * cos + root;
    let shelf = Biquad {
        b0: a * ((a + 1.0) + (a - 1.0) * cos + root) / a0,
        b1: -2.0 * a * ((a - 1.0) + (a + 1.0) * cos) / a0,
        b2: a * ((a + 1.0) + (a - 1.0) * cos - root) / a0,
        a1: 2.0 * ((a - 1.0) - (a + 1.0) * cos) / a0,
        a2: ((a + 1.0) - (a - 1.0) * cos - root) / a0,
    };
    let v = 2.0 * PI * 38.0 / rate;
    let beta = math::sin(v) / (2.0 * 0.5);
    let c = math::cos(v);
    let b0 = 1.0 + beta;
    let high_pass = Biquad {
        b0: (1.0 + c) / 2.0 / b0,
        b1: -(1.0 + c) / b0,
        b2: (1.0 + c) / 2.0 / b0,
        a1: -2.0 * c / b0,
        a2: (1.0 - beta) / b0,
    };
    [shelf, high_pass]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{double, fields, int, libm_matches};

    const SYNTH: &str = include_str!("../../fixtures/synth.txt");

    /// The fixtures' rough signal: `((i * 7919) % 2001 - 1000) / 1000`.
    fn rough(count: usize) -> impl Iterator<Item = f64> {
        (0..count).map(|i| (((i * 7919) % 2001) as f64 - 1000.0) / 1000.0)
    }

    /// Bit for bit on the fixtures' platform, elsewhere within 2^-20,
    /// relative.
    #[test]
    fn weights_as_dart() {
        let mut checked = 0;
        for line in fields(SYNTH).filter(|line| line[0] == "filtered") {
            let mut x: Vec<f64> = rough(int(line[2]) as usize).collect();
            for filter in k_weighting(int(line[1]) as u32) {
                filter_in_place(filter, &mut x);
            }
            let case = line[1..3].join(" ");
            assert_eq!(x.len(), line.len() - 3, "{case}");
            for (k, (&got, want)) in x.iter().zip(&line[3..]).enumerate() {
                assert!(libm_matches(got, double(want)), "{case}, {k}: {got:e}");
            }
            checked += 1;
        }
        assert_eq!(checked, 1);
    }

    /// As `weights_as_dart`: in four slices of 100 ms at 44.1 kHz, in
    /// blocks of 400 ms at 11.025 kHz.
    #[test]
    fn finds_the_loudest_as_dart() {
        let mut checked = 0;
        for line in fields(SYNTH).filter(|line| line[0] == "loudest") {
            let x: Vec<f32> = rough(int(line[2]) as usize).map(|v| v as f32).collect();
            let got = loudest_of(&x, int(line[1]) as u32, &mut Vec::new());
            assert!(
                libm_matches(got, double(line[3])),
                "{}: {got:e}",
                line.join(" ")
            );
            checked += 1;
        }
        assert_eq!(checked, 3);
    }
}
