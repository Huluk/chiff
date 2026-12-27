//! What a bowed note is taken apart with: its pitch from moment to moment, and
//! filters that shift nothing in time.

use chiff_tune::measure::audio::Audio;
use rustfft::FftPlanner;
use rustfft::num_complex::Complex;

/// The pitch every this many seconds.
pub const STEP: f64 = 0.005;

/// The pitch of a sound over time.
pub struct Pitch {
    /// When the first moment lies, in s.
    from: f64,
    /// The pitch in Hz every [`STEP`], as heard; and how alike two periods are
    /// there, 1 where equal.
    heard: Vec<(f64, f64)>,
}

/// The pitch of `audio` between `low` and `high` Hz: the lag at which it is most
/// like itself, by normalised autocorrelation over at least 3.2 periods.
pub fn pitch(audio: &Audio, low: f64, high: f64) -> Pitch {
    let rate = f64::from(audio.rate);
    let x = &audio.samples;
    let window = (rate * f64::max(0.03, 3.2 / low)) as usize;
    let hop = (rate * STEP) as usize;
    let (shortest, longest) = ((rate / high) as usize, (rate / low) as usize + 2);
    let length = window + longest;
    let size = (2 * length).next_power_of_two();
    let mut planner = FftPlanner::new();
    let (forward, back) = (
        planner.plan_fft_forward(size),
        planner.plan_fft_inverse(size),
    );
    let padded = |x: &[f64]| {
        let mut buffer = vec![Complex::new(0.0, 0.0); size];
        buffer.iter_mut().zip(x).for_each(|(b, &x)| b.re = x);
        forward.process(&mut buffer);
        buffer
    };
    let count = x.len().saturating_sub(length) / hop;
    let heard = (0..count).map(|i| {
        let some = &x[i * hop..i * hop + length];
        let (all, first) = (padded(some), padded(&some[..window]));
        let mut like: Vec<_> = all.iter().zip(&first).map(|(a, b)| a * b.conj()).collect();
        back.process(&mut like);
        let mut power = vec![0.0; length + 1];
        for (k, x) in some.iter().enumerate() {
            power[k + 1] = power[k] + x * x;
        }
        let alike: Vec<f64> = (0..=longest)
            .map(|lag| {
                let own = power[window];
                let other = power[(window + lag).min(length)] - power[lag];
                2.0 * like[lag].re / size as f64 / (own + other + 1e-12)
            })
            .collect();
        let best = (shortest..longest)
            .max_by(|&a, &b| alike[a].total_cmp(&alike[b]))
            .unwrap_or(shortest);
        let (a, b, c) = (alike[best - 1], alike[best], alike[best + 1]);
        let off = ((a - c) / (2.0 * (a - 2.0 * b + c) + 1e-15)).clamp(-1.0, 1.0);
        (rate / (best as f64 + off), b)
    });
    Pitch {
        from: window as f64 / rate / 2.0,
        heard: heard.collect(),
    }
}

impl Pitch {
    /// The pitches heard clearer than `least`.
    pub fn clear(&self, least: f64) -> Vec<f64> {
        let clear = self.heard.iter().filter(|(_, alike)| *alike > least);
        clear.map(|&(hz, _)| hz).collect()
    }

    /// The share of moments clearer than `least`.
    pub fn clarity(&self, least: f64) -> f64 {
        self.clear(least).len() as f64 / self.heard.len().max(1) as f64
    }

    /// The pitch in Hz at each of `count` samples at `rate`, between the moments
    /// clearer than `least`; before and after them as at the nearest.
    pub fn at_samples(&self, least: f64, count: usize, rate: u32) -> Vec<f64> {
        let moments = self.heard.iter().enumerate();
        let known: Vec<(f64, f64)> = moments
            .filter(|(_, (_, alike))| *alike > least)
            .map(|(i, &(hz, _))| (self.from + i as f64 * STEP, hz))
            .collect();
        let mut next = 0;
        let at = |i: usize| {
            let time = i as f64 / f64::from(rate);
            while next < known.len() && known[next].0 <= time {
                next += 1;
            }
            match (next.checked_sub(1), known.get(next)) {
                (Some(k), Some(&(to, b))) => {
                    let (from, a) = known[k];
                    a + (b - a) * (time - from) / (to - from)
                }
                (Some(k), None) => known[k].1,
                (None, Some(&(_, hz))) => hz,
                (None, None) => 0.0,
            }
        };
        (0..count).map(at).collect()
    }
}

/// The turns a sound has made at each sample, by its pitch there in Hz.
pub fn turns(pitch: &[f64], rate: u32) -> Vec<f64> {
    let mut turns = 0.0;
    let turn = |hz: &f64| {
        turns += hz / f64::from(rate);
        turns
    };
    pitch.iter().map(turn).collect()
}

/// `x`, `rate` values a second, between `low` and `high` Hz (from 0 up to
/// `high` where `low` is 0): a Butterworth filter of order `order` run forth
/// and back, `x` mirrored at its ends.
pub fn band(x: &[f64], rate: f64, low: f64, high: f64, order: i32) -> Vec<f64> {
    band_with(x, rate, low, high, order, false)
}

/// How strong `x` is between `low` and `high` Hz from moment to moment, see
/// [`band`].
pub fn strength(x: &[f64], rate: f64, low: f64, high: f64, order: i32) -> Vec<f64> {
    band_with(x, rate, low, high, order, true)
}

fn band_with(x: &[f64], rate: f64, low: f64, high: f64, order: i32, strength: bool) -> Vec<f64> {
    let size = 2 * x.len();
    let mirrored = x.iter().chain(x.iter().rev());
    let mut buffer: Vec<_> = mirrored.map(|&x| Complex::new(x, 0.0)).collect();
    let mut planner = FftPlanner::new();
    planner.plan_fft_forward(size).process(&mut buffer);
    for (k, value) in buffer.iter_mut().enumerate() {
        let hz = k.min(size - k) as f64 * rate / size as f64;
        let off = if low > 0.0 {
            (hz * hz - low * high) / (hz * (high - low)).max(1e-9)
        } else {
            hz / high
        };
        let mut gain = 1.0 / (1.0 + off.powi(2 * order)) / size as f64;
        if strength {
            // Its negative frequencies left out: the analytic signal.
            gain *= if k < size / 2 { 2.0 } else { 0.0 };
        }
        *value *= gain;
    }
    planner.plan_fft_inverse(size).process(&mut buffer);
    let value = |v: &Complex<f64>| if strength { v.norm() } else { v.re };
    buffer[..x.len()].iter().map(value).collect()
}

/// The standard deviation of `x`.
pub fn deviation(x: &[f64]) -> f64 {
    let mean = x.iter().sum::<f64>() / x.len() as f64;
    let off = x.iter().map(|x| (x - mean).powi(2)).sum::<f64>();
    (off / x.len() as f64).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn follows_a_vibrato() {
        let rate = 44_100;
        let hz = |i: usize| 220.0 * (0.01 * (TAU * 5.0 * i as f64 / 44_100.0).sin()).exp2();
        let pitches: Vec<f64> = (0..rate as usize).map(hz).collect();
        let wave = |turns: &f64| (TAU * turns).sin() + 0.5 * (2.0 * TAU * turns).sin();
        let samples = turns(&pitches, rate).iter().map(wave).collect();
        let heard = pitch(&Audio { samples, rate }, 200.0, 240.0);
        assert!(heard.clarity(0.95) > 0.99);
        let heard = heard.at_samples(0.9, pitches.len(), rate);
        for i in (6_000..38_000).step_by(500) {
            assert!((heard[i] / pitches[i] - 1.0).abs() < 1e-3, "{i}");
        }
    }

    #[test]
    fn filters_without_a_shift() {
        let wave = |hz: f64| (0..1000).map(move |i| (TAU * hz * f64::from(i) / 100.0).sin());
        let both: Vec<f64> = wave(1.0).zip(wave(6.0)).map(|(a, b)| a + b).collect();
        let slow = band(&both, 100.0, 0.0, 3.0, 2);
        let quick = band(&both, 100.0, 3.0, 9.0, 2);
        for (i, (a, b)) in wave(1.0).zip(wave(6.0)).enumerate().take(800).skip(200) {
            assert!((slow[i] - a).abs() < 0.12, "{i}");
            assert!((quick[i] - b).abs() < 0.12, "{i}");
        }
        let strong = strength(&both, 100.0, 3.0, 9.0, 2);
        assert!((strong[500] - 1.0).abs() < 0.12, "{}", strong[500]);
    }
}
