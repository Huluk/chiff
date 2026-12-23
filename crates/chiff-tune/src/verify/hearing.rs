//! How a pitch detector hears a sound: Tontreffer's `checkTone`, with its
//! resampler.

use std::f64::consts::PI;

use crate::measure::cents;
use crate::measure::pitch::{McLeod, SearchRange};

/// The rate the detector listens at, in Hz.
const RATE: u32 = 24_000;

/// Samples from one frame to the next.
const HOP: usize = 256;

/// How a tone was heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heard {
    /// The share of frames without a pitch or more than 50 cents off.
    pub gross: f64,
    /// The mean of the other frames, in cents above the tone's pitch.
    pub cents: f64,
}

/// How the detector hears `samples` at `rate` Hz, meant to sound at `hz`:
/// Tontreffer's frames of 1024 samples and its search from C2 to F6, an
/// octave and a semitone wider on each side; below C3 frames twice as long,
/// below C2 four times, searched from 20 Hz.
pub fn heard(samples: &[f32], rate: u32, hz: f64) -> Heard {
    let key = |midi: f64| 440.0 * 2f64.powf((midi - 69.0) / 12.0);
    let (low, high) = (key(36.0), key(89.0));
    let margin = 2.0 * 2f64.powf(1.0 / 12.0);
    let deep = hz < low * 2f64.powf(-1.0 / 24.0);
    let (frame, min_hz) = if deep {
        (4096, 20.0)
    } else if hz < 2.0 * low * 2f64.powf(-1.0 / 24.0) {
        (2048, (low / margin).max(40.0))
    } else {
        (1024, (low / margin).max(40.0))
    };
    let range = SearchRange {
        min_hz,
        max_hz: (high * margin).min(2000.0),
        voice_low_hz: Some(if deep { min_hz } else { low }),
        voice_high_hz: Some(high),
    };
    let mut detector = McLeod::new(RATE, frame);
    let (mut frames, mut gross) = (0, 0);
    let mut fine = Vec::new();
    for x in resampled(samples, rate, RATE).windows(frame).step_by(HOP) {
        frames += 1;
        match detector.estimate(x, &range).map(|e| cents(e.hz, hz)) {
            Some(off) if off.abs() <= 50.0 => fine.push(off),
            _ => gross += 1,
        }
    }
    Heard {
        gross: if frames == 0 {
            1.0
        } else {
            f64::from(gross) / f64::from(frames)
        },
        cents: fine.iter().sum::<f64>() / fine.len().max(1) as f64,
    }
}

/// `x` at `to` Hz: Tontreffer's `Resampler`, a windowed sinc under a Kaiser
/// window, up to where its last tap lies within `x`.
fn resampled(x: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to {
        return x.to_vec();
    }
    const ATTENUATION_DB: f64 = 60.0;
    const TRANSITION: f64 = 0.2;
    let divisor = gcd(from, to);
    let (up, down) = ((to / divisor) as usize, (from / divisor) as usize);
    let cutoff = f64::from(from.min(to)) / f64::from(from);
    let half = ((ATTENUATION_DB - 7.95) / (14.36 * TRANSITION * cutoff) / 2.0).ceil() as usize;
    let beta = 0.1102 * (ATTENUATION_DB - 8.7);
    let taps: Vec<Vec<f64>> = (0..up)
        .map(|phase| {
            let fraction = phase as f64 / up as f64;
            let taps: Vec<f64> = (0..2 * half)
                .map(|k| {
                    let t = k as f64 - half as f64 + 1.0 - fraction;
                    let u = t / half as f64;
                    let window = if u.abs() >= 1.0 {
                        0.0
                    } else {
                        bessel_i0(beta * (1.0 - u * u).sqrt()) / bessel_i0(beta)
                    };
                    sinc(cutoff * t) * window
                })
                .collect();
            let sum: f64 = taps.iter().sum();
            taps.iter().map(|tap| tap / sum).collect()
        })
        .collect();
    let positions = x.len().saturating_sub(half);
    let count = if positions == 0 {
        0
    } else {
        (positions * up - 1) / down + 1
    };
    (0..count)
        .map(|i| {
            let position = i * down;
            let first = (position / up + 1) as isize - half as isize;
            taps[position % up]
                .iter()
                .enumerate()
                .filter_map(|(k, tap)| {
                    let at = usize::try_from(first + k as isize).ok()?;
                    Some(tap * f64::from(*x.get(at)?))
                })
                .sum::<f64>() as f32
        })
        .collect()
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

/// The modified Bessel function of order 0.
fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    while term > 1e-12 * sum {
        term *= (x / (2.0 * k)) * (x / (2.0 * k));
        sum += term;
        k += 1.0;
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f64, rate: u32) -> Vec<f32> {
        (0..rate as usize * 4 / 5)
            .map(|i| (0.3 * (2.0 * PI * hz * i as f64 / f64::from(rate)).sin()) as f32)
            .collect()
    }

    #[test]
    fn hears_a_tone_at_its_pitch() {
        for rate in [44_100, 48_000] {
            for hz in [29.0, 65.4, 440.0, 1523.9] {
                let heard = heard(&sine(hz, rate), rate, hz);
                assert_eq!(heard.gross, 0.0, "{hz}");
                assert!(heard.cents.abs() < 1.0, "{hz}: {}", heard.cents);
            }
        }
    }

    #[test]
    fn hears_a_tone_off_its_pitch() {
        let sharp = heard(
            &sine(440.0 * 2f64.powf(10.0 / 1200.0), 48_000),
            48_000,
            440.0,
        );
        assert!((sharp.cents - 10.0).abs() < 0.5, "{}", sharp.cents);
        assert_eq!(heard(&sine(880.0, 48_000), 48_000, 440.0).gross, 1.0);
        assert_eq!(heard(&[0.0; 38_400], 48_000, 440.0).gross, 1.0);
        assert_eq!(heard(&[], 48_000, 440.0).gross, 1.0);
    }
}
