//! Loudness after ITU-R BS.1770, over good speakers and through a phone's:
//! Tontreffer's `loudness.dart`, apart from chiff's own, which sets it.

use std::f64::consts::PI;

use crate::measure::audio::Biquad;
use crate::measure::db;

/// The highest sample a sound may have, −1 dBFS.
pub const MAX_PEAK: f64 = 0.89;

/// Below this a phone's speaker hardly plays, in Hz.
const PHONE_HZ: f64 = 300.0;

/// The most a sound is boosted for a phone's speaker, in dB.
const MAX_PHONE_GAIN_DB: f64 = 8.0;

/// A sound's loudest 400 ms, in LUFS.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loudness {
    /// Over good speakers.
    pub good: f64,
    /// Through a phone's speaker, once boosted for it.
    pub phone: f64,
    /// The gain of that boost.
    pub phone_gain: f64,
}

impl Loudness {
    /// The loudness of `samples` at `rate` Hz, whose highest is `peak`.
    pub fn of(samples: &[f32], rate: u32, peak: f64) -> Loudness {
        let mut x: Vec<f64> = samples.iter().map(|&s| f64::from(s)).collect();
        for filter in k_weighting(rate) {
            filter.run(&mut x);
        }
        let good = loudest(&x, rate);
        Biquad::butterworth_high_pass(PHONE_HZ, rate).run(&mut x);
        let phone = loudest(&x, rate);
        let phone_gain = if good.is_finite() && phone.is_finite() && peak > 0.0 {
            let boost_db = (good - phone).clamp(0.0, MAX_PHONE_GAIN_DB);
            10f64.powf(boost_db / 20.0).min(MAX_PEAK / peak)
        } else {
            1.0
        };
        Loudness {
            good,
            phone: phone + 20.0 * phone_gain.log10(),
            phone_gain,
        }
    }
}

/// The loudest 400 ms of the weighted `x`, looked for every 100 ms.
fn loudest(x: &[f64], rate: u32) -> f64 {
    let block = x.len().min((0.4 * f64::from(rate)).round() as usize);
    let step = (0.1 * f64::from(rate)).round() as usize;
    if block == 0 {
        return f64::NAN;
    }
    let most = x
        .windows(block)
        .step_by(step)
        .map(|w| w.iter().map(|v| v * v).sum::<f64>() / block as f64)
        .fold(0.0, f64::max);
    -0.691 + db(most)
}

/// A shelf of +4 dB above about 1.5 kHz, then a high-pass at 38 Hz.
fn k_weighting(rate: u32) -> [Biquad; 2] {
    let a = 10f64.powf(4.0 / 40.0);
    let w = 2.0 * PI * 1500.0 / f64::from(rate);
    let alpha = w.sin() / std::f64::consts::SQRT_2;
    let (cos, root) = (w.cos(), 2.0 * a.sqrt() * alpha);
    let a0 = (a + 1.0) - (a - 1.0) * cos + root;
    let shelf = Biquad {
        b0: a * ((a + 1.0) + (a - 1.0) * cos + root) / a0,
        b1: -2.0 * a * ((a - 1.0) + (a + 1.0) * cos) / a0,
        b2: a * ((a + 1.0) + (a - 1.0) * cos - root) / a0,
        a1: 2.0 * ((a - 1.0) - (a + 1.0) * cos) / a0,
        a2: ((a + 1.0) - (a - 1.0) * cos - root) / a0,
    };
    let v = 2.0 * PI * 38.0 / f64::from(rate);
    let (beta, c) = (v.sin(), v.cos());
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

    /// BS.1770's own reference: a sine of 997 Hz at full scale on one
    /// channel reads −3.01 LUFS.
    #[test]
    fn a_full_scale_sine_reads_as_the_standard_says() {
        let x: Vec<f32> = (0..48_000)
            .map(|i| (2.0 * PI * 997.0 * f64::from(i) / 48_000.0).sin() as f32)
            .collect();
        let loudness = Loudness::of(&x, 48_000, 1.0);
        assert!((loudness.good + 3.01).abs() < 0.05, "{}", loudness.good);
        assert!(Loudness::of(&[], 48_000, 0.0).good.is_nan());
    }

    #[test]
    fn a_low_tone_is_boosted_for_a_phone_up_to_8_db() {
        let x: Vec<f32> = (0..48_000)
            .map(|i| (0.1 * (2.0 * PI * 80.0 * f64::from(i) / 48_000.0).sin()) as f32)
            .collect();
        let loudness = Loudness::of(&x, 48_000, 0.1);
        assert!((20.0 * loudness.phone_gain.log10() - 8.0).abs() < 1e-9);
        assert!(loudness.phone < loudness.good);
    }
}
