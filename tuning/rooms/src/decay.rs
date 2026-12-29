//! How long a recorded click takes to die away in an octave.

use chiff_tune::measure::audio::Audio;
use chiff_tune::{Error, Result};
use rustfft::FftPlanner;
use rustfft::num_complex::Complex;

/// The octaves measured, by their middle in Hz.
pub const BANDS: [f64; 7] = [125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];

/// The fall is read between these many dB below the start, and made up to 60.
const FROM: f64 = 5.0;
const TO: f64 = 25.0;

/// The share of a recording, at its end, whose power counts as noise.
const NOISE: f64 = 0.1;

/// How much of the recording before the click is kept, in s.
const BEFORE: f64 = 0.001;

/// How long the click in `audio`, the loudest of it, takes to fall by 60 dB in
/// each of [`BANDS`], in s: by the energy still to come (Schroeder 1965), the
/// noise at the end taken off.
pub fn decays(audio: &Audio) -> Result<Vec<f64>> {
    let rate = f64::from(audio.rate);
    let loudest = (0..audio.samples.len())
        .max_by(|&a, &b| audio.samples[a].abs().total_cmp(&audio.samples[b].abs()));
    let Some(loudest) = loudest else {
        return Err(Error::new("no samples"));
    };
    let from = loudest.saturating_sub((BEFORE * rate).round() as usize);
    let spectrum = spectrum(&audio.samples[from..]);
    let count = audio.samples.len() - from;
    BANDS
        .iter()
        .map(|&middle| decay(&octave(&spectrum, middle, rate, count), rate))
        .collect()
}

/// The spectrum of `samples` with as much silence after them.
fn spectrum(samples: &[f64]) -> Vec<Complex<f64>> {
    let mut spectrum: Vec<_> = samples.iter().map(|&v| Complex::new(v, 0.0)).collect();
    spectrum.resize((2 * samples.len()).next_power_of_two(), Complex::default());
    FftPlanner::new()
        .plan_fft_forward(spectrum.len())
        .process(&mut spectrum);
    spectrum
}

/// The first `count` samples of the octave around `middle` Hz: through a
/// Butterworth filter of the third order forwards and backwards, so that
/// nothing moves in time.
fn octave(spectrum: &[Complex<f64>], middle: f64, rate: f64, count: usize) -> Vec<f64> {
    let length = spectrum.len();
    let mut band = spectrum.to_vec();
    for (i, value) in band.iter_mut().enumerate() {
        let hz = i.min(length - i) as f64 * rate / length as f64;
        // The middle over the width of an octave.
        let off = 2f64.sqrt() * (hz / middle - middle / hz.max(1e-9));
        *value *= 1.0 / (1.0 + off.powi(6)) / length as f64;
    }
    FftPlanner::new()
        .plan_fft_inverse(length)
        .process(&mut band);
    band[..count].iter().map(|v| v.re).collect()
}

fn decay(band: &[f64], rate: f64) -> Result<f64> {
    let power: Vec<f64> = band.iter().map(|v| v * v).collect();
    let end = &power[(power.len() as f64 * (1.0 - NOISE)) as usize..];
    let noise = end.iter().sum::<f64>() / end.len() as f64;
    let mut left = 0.0;
    let mut falls: Vec<f64> = power
        .iter()
        .rev()
        .map(|p| {
            left += p - noise;
            left
        })
        .collect();
    falls.reverse();
    let first = falls[0];
    let db = |v: &f64| 10.0 * (v.max(1e-30) / first).log10();
    let below = |level: f64| falls.iter().position(|v| db(v) < -level);
    let (Some(from), Some(to)) = (below(FROM), below(TO)) else {
        return Err(Error::new("does not fall by 25 dB"));
    };
    // The line of least squares through the fall.
    let count = (to - from) as f64;
    let middle = (count - 1.0) / 2.0;
    let mean = falls[from..to].iter().map(db).sum::<f64>() / count;
    let (mut over, mut under) = (0.0, 0.0);
    for (i, v) in falls[from..to].iter().enumerate() {
        let x = i as f64 - middle;
        over += x * (db(v) - mean);
        under += x * x;
    }
    Ok(-60.0 * under / over / rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_known_fall() {
        // Noise that falls by 60 dB in 1.2 s, over noise at -70 dB.
        let mut state = 1u64;
        let mut noise = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (state >> 33) as f64 / f64::from(1u32 << 30) - 1.0
        };
        let samples = (0..96_000).map(|i| {
            let fall = 10f64.powf(-3.0 * f64::from(i) / 48_000.0 / 1.2);
            noise() * fall + noise() * 10f64.powf(-3.5)
        });
        let mut samples: Vec<f64> = samples.collect();
        samples[0] = 2.0;
        let audio = Audio {
            samples,
            rate: 48_000,
        };
        // Low octaves hold few swings and differ more.
        for (decay, most) in decays(&audio)
            .unwrap()
            .iter()
            .zip([0.4, 0.3, 0.2, 0.1, 0.1, 0.1, 0.1])
        {
            assert!((decay - 1.2).abs() < most, "{decay}");
        }
    }
}
