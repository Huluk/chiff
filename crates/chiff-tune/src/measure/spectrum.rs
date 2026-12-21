//! Spectra: harmonic levels against the loudest and the noise between
//! the harmonics.

use rustfft::FftPlanner;
use rustfft::num_complex::Complex;

use super::db;

/// A periodic Hann window of `size`.
pub fn hann(size: usize) -> Vec<f64> {
    (0..size)
        .map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / size as f64).cos())
        .collect()
}

/// Power per bin of `size` samples of `x` from `start` under a Hann
/// window, zero-padded to `padded`, a power of two at least `size`; bin k
/// is at k × rate / `padded` Hz. Samples outside `x` count as silence.
pub fn power_spectrum(x: &[f64], start: isize, size: usize, padded: usize) -> Vec<f64> {
    let window = hann(size);
    let mut buffer = vec![Complex::new(0.0, 0.0); padded];
    for (i, (slot, w)) in buffer.iter_mut().zip(&window).enumerate() {
        if let Some(&v) = usize::try_from(start + i as isize)
            .ok()
            .and_then(|at| x.get(at))
        {
            slot.re = v * w;
        }
    }
    FftPlanner::new()
        .plan_fft_forward(padded)
        .process(&mut buffer);
    buffer[..=padded / 2]
        .iter()
        .map(Complex::norm_sqr)
        .collect()
}

/// Harmonic levels and the noise between them.
#[derive(Debug, Clone, PartialEq)]
pub struct Harmonics {
    /// Level of each harmonic in dB against the loudest, from -90 to 0;
    /// None where its band holds no power.
    pub levels: Vec<Option<f64>>,
    /// Power between the harmonics (more than 0.35 harmonic from one) at
    /// 1 to 5 kHz against the power near them (less than 0.15), in dB.
    pub noise_db: f64,
}

impl Harmonics {
    /// The harmonics below `top_hz` (6.5 kHz for the voice) of `span`
    /// samples of `x` at `rate` Hz from `from`, for a note at `f0`: each
    /// harmonic's power summed over ±0.4 harmonic, in a spectrum padded to
    /// at least four times `span`. No levels where `f0` is not above 0.
    pub fn at(x: &[f64], rate: u32, from: isize, span: usize, f0: f64, top_hz: f64) -> Harmonics {
        let padded = (4 * span).max(1).next_power_of_two();
        let power = power_spectrum(x, from, span, padded);
        let bin_hz = f64::from(rate) / padded as f64;
        let mut bands = Vec::new();
        let mut n = 1.0;
        while f0 > 0.0 && n * f0 < top_hz {
            let lo = ((n - 0.4) * f0 / bin_hz).ceil() as usize;
            let hi = ((n + 0.4) * f0 / bin_hz).floor() as usize;
            bands.push(
                power
                    .get(lo..=hi.min(power.len() - 1))
                    .map_or(0.0, |b| b.iter().sum()),
            );
            n += 1.0;
        }
        let (mut tone, mut noise) = (0.0, 0.0);
        let mut k = (1000.0 / bin_hz).ceil() as usize;
        while (k as f64) * bin_hz < 5000.0 && k < power.len() {
            let h = k as f64 * bin_hz / f0;
            let off = (h - h.round()).abs();
            if off > 0.35 {
                noise += power[k];
            } else if off < 0.15 {
                tone += power[k];
            }
            k += 1;
        }
        let loudest = bands.iter().copied().fold(0.0, f64::max);
        Harmonics {
            levels: bands
                .iter()
                .map(|&p| (p > 0.0).then(|| db(p / loudest).clamp(-90.0, 0.0)))
                .collect(),
            noise_db: db(noise / tone),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sines_at_set_levels_read_back_within_a_tenth_of_a_db() {
        let (rate, f0) = (22_050, 196.0);
        let set = [0.0, -6.0, -20.0, -3.0, -40.0, -12.0];
        let x: Vec<f64> = (0..rate as usize)
            .map(|i| {
                let t = i as f64 / f64::from(rate);
                set.iter()
                    .enumerate()
                    .map(|(k, l)| {
                        let n = (k + 1) as f64;
                        0.3 * 10f64.powf(l / 20.0)
                            * (2.0 * std::f64::consts::PI * n * f0 * t + n).sin()
                    })
                    .sum()
            })
            .collect();
        let h = Harmonics::at(&x, rate, 4000, 13_230, f0, 6500.0);
        assert_eq!(h.levels.len(), 33);
        for (level, want) in h.levels.iter().zip(set) {
            assert!((level.unwrap() - want).abs() < 0.1, "{level:?} {want}");
        }
        assert!(h.levels[6..].iter().all(|l| l.is_none_or(|l| l < -80.0)));
        assert!(h.noise_db < -60.0, "{}", h.noise_db);
        for f0 in [0.0, -196.0] {
            assert_eq!(Harmonics::at(&x, rate, 4000, 13_230, f0, 6500.0).levels, []);
        }
    }
}
