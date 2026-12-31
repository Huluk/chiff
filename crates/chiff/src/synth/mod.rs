//! Shared pieces of the models.

use core::f64::consts::PI;

use crate::random::Random;

pub(crate) mod additive;
pub(crate) mod attack_point;
pub(crate) mod body;
pub(crate) mod curve;
pub(crate) mod emphasis;
pub(crate) mod filters;
pub(crate) mod formant;
pub(crate) mod glide;
pub(crate) mod hit;
pub(crate) mod let_go;
pub(crate) mod loudness;
pub(crate) mod modal_string;
pub(crate) mod plucked;
pub(crate) mod run;

/// A raised-cosine rise from 0 at `x` = 0 to 1 at `x` = 1.
pub(crate) fn rise(x: f64) -> f64 {
    0.5 - 0.5 * (PI * x).cos()
}

/// `samples` faded out over their last `over`, at most half of them, by a
/// raised cosine.
pub(crate) fn fade_out(samples: &mut [f32], over: usize) {
    let over = over.min(samples.len() / 2);
    for (left, s) in samples.iter_mut().rev().take(over).enumerate() {
        *s = (f64::from(*s) * rise(left as f64 / over as f64)) as f32;
    }
}

/// `a` and `b` mixed: `a` at `t` = 0, `b` at `t` = 1.
pub(crate) fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// `length` random values from −1 to 1, the same for the same `seed`.
pub(crate) fn white_noise(length: usize, seed: i64) -> Vec<f64> {
    let mut random = Random::new(seed);
    (0..length)
        .map(|_| random.next_double() * 2.0 - 1.0)
        .collect()
}

/// `length` values from −1 to 1 of a 32-bit xorshift from `seed`'s low
/// 32 bits (1 where they are 0), the same on every platform.
pub(crate) fn steady_noise(length: usize, seed: i64) -> Vec<f64> {
    let mut state = seed as u32;
    if state == 0 {
        state = 1;
    }
    (0..length)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            f64::from(state) / 2_147_483_648.0 - 1.0
        })
        .collect()
}

/// The rate to render a tone at for `sample_rate`: half of it where that
/// is even and at least 32 kHz, which halves the work.
pub(crate) fn render_rate(sample_rate: u32) -> u32 {
    if sample_rate >= 32_000 && sample_rate.is_multiple_of(2) {
        sample_rate / 2
    } else {
        sample_rate
    }
}

/// Taps on each side of [`double_rate`]'s half-band filter.
pub(crate) const TAPS: usize = 16;

/// Samples computed side by side.
const LANES: usize = 8;

/// `values` at twice their rate: every other sample kept, those between
/// interpolated by a half-band filter, a sinc with [`TAPS`] on each side
/// under a Blackman window.
pub(crate) fn double_rate(values: &[f64]) -> Vec<f64> {
    let taps = TAPS as f64;
    let mut weights = [0.0; TAPS];
    for (k, weight) in weights.iter_mut().enumerate() {
        let t = k as f64 + 0.5;
        let window = 0.42 + 0.5 * (PI * t / taps).cos() + 0.08 * (2.0 * PI * t / taps).cos();
        let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
        *weight = sign / (PI * t) * window;
    }
    let sum = 2.0 * weights[1..].iter().fold(weights[0], |a, &b| a + b);
    // Silence around them, for the taps that reach out of them.
    let mut padded = vec![0.0; values.len() + 2 * TAPS + LANES];
    padded[TAPS..TAPS + values.len()].copy_from_slice(values);
    let mut out = vec![0.0; 2 * values.len()];
    for (block, out) in out.chunks_mut(2 * LANES).enumerate() {
        let first = TAPS + block * LANES;
        let mut between = [0.0; LANES];
        for (k, &weight) in weights.iter().enumerate() {
            let before = &padded[first - k..first - k + LANES];
            let after = &padded[first + 1 + k..first + 1 + k + LANES];
            for i in 0..LANES {
                between[i] += weight * (before[i] + after[i]);
            }
        }
        for (i, pair) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            *pair = [padded[first + i], between[i] / sum];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rises_from_0_to_1() {
        assert_eq!((rise(0.0), rise(1.0)), (0.0, 1.0));
    }

    #[test]
    fn draws_the_same_noise_for_a_seed() {
        let noise = white_noise(1000, 44_000);
        assert_eq!(noise, white_noise(1000, 44_000));
        assert_ne!(noise, white_noise(1000, 44_001));
        assert!(noise.iter().all(|x| (-1.0..1.0).contains(x)));
    }

    #[test]
    fn draws_steady_noise() {
        let noise = steady_noise(1000, 1);
        assert_eq!(noise, steady_noise(1000, 1 + (1 << 32)));
        assert_eq!(steady_noise(3, 0), steady_noise(3, 1));
        assert_ne!(noise, steady_noise(1000, 2));
        assert_eq!(noise[0], f64::from(270_369u32) / 2_147_483_648.0 - 1.0);
        assert!(noise.iter().all(|x| (-1.0..1.0).contains(x)));
    }

    #[test]
    fn renders_at_half_rate_where_even_and_at_least_32_khz() {
        let rates = [
            (8_000, 8_000),
            (31_998, 31_998),
            (32_000, 16_000),
            (44_100, 22_050),
            (44_101, 44_101),
            (192_000, 96_000),
        ];
        for (rate, render) in rates {
            assert_eq!(render_rate(rate), render, "{rate}");
        }
    }

    #[test]
    fn doubles_the_rate_between_the_samples() {
        let wave = |t: f64| (2.0 * PI * t / 16.0).sin();
        let values: Vec<f64> = (0..64).map(|n| wave(f64::from(n))).collect();
        let doubled = double_rate(&values);
        assert_eq!(doubled.len(), 128);
        for (n, &value) in values.iter().enumerate() {
            assert_eq!(doubled[2 * n], value);
        }
        for n in 16..48 {
            let between = wave(n as f64 + 0.5);
            assert!((doubled[2 * n + 1] - between).abs() < 1e-3, "{n}");
        }
        assert!(double_rate(&[]).is_empty());
    }
}
