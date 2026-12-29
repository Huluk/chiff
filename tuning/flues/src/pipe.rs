//! One pipe measured: how loud its partials are once it speaks, and how fast
//! each gets there.

use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::median;
use chiff_tune::measure::spectrum::{hann, power_spectrum};
use chiff_tune::{Error, Result};
use rustfft::num_complex::Complex;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// How many partials are measured.
pub const PARTIALS: usize = 16;

/// How many of them have their speech measured: the first, and those a voice
/// has a lead of.
pub const SPOKEN: usize = 9;

/// Partials are measured up to here in Hz.
const TOP: f64 = 20_000.0;

/// How far a pipe may lie from its key's pitch, as a ratio.
const REACH: f64 = 1.05;

/// Seconds after the onset between which a pipe sounds steadily.
const STEADY: (f64, f64) = (0.5, 1.7);

/// How much of the time before the onset is looked at, in seconds: high
/// partials may come first.
const BEFORE: f64 = 0.15;

/// Seconds between two readings of a partial's level.
const HOP: f64 = 0.002;

/// The gaps between harmonics its wind is taken from: above the first to the
/// seventh.
const GAPS: std::ops::RangeInclusive<usize> = 1..=7;

/// How far in dB the tone may lie from its level while it is held.
const HELD: f64 = 2.0;

/// The longest part of a pipe its drift is taken from, in seconds.
const DRIFTS: f64 = 3.0;

/// The share of a raised cosine's span before it reaches a tenth.
const TENTH: f64 = 0.2048;

/// What is measured of a pipe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pipe {
    /// Its pitch in Hz.
    pub hz: f64,
    /// How loud it is once it speaks, in dB, as its file has it.
    pub level_db: f64,
    /// Each partial in dB against the first; None where it does not stand
    /// clear of the noise.
    pub levels: Vec<Option<f64>>,
    /// Milliseconds in which the whole tone rises from 10 to 90 % of its
    /// loudest within half a second.
    pub rise_ms: f64,
    /// How far each partial drifts in level while the pipe sounds, in dB RMS,
    /// without what the noise around it does.
    pub drift_db: Vec<Option<f64>>,
    /// Its wind from one harmonic to the next, in dB against the whole tone:
    /// the noise half way between harmonics, by the median of [`GAPS`].
    pub wind_db: Option<f64>,
    /// The span in ms of the raised cosine each partial rises as, all of them
    /// starting together: twice the time to half its steady level.
    pub spans_ms: Vec<Option<f64>>,
}

/// The pipe in `channels`, near `hz`.
pub fn measure(channels: &[Audio], hz: f64) -> Result<Pipe> {
    let rate = f64::from(channels[0].rate);
    let at = |seconds: f64| (seconds * rate).round() as usize;
    let power = |from: usize, to: usize| -> f64 {
        let part = |c: &Audio| {
            c.samples[from.min(c.samples.len())..to.min(c.samples.len())]
                .iter()
                .map(|v| v * v)
                .sum::<f64>()
        };
        channels.iter().map(part).sum::<f64>() / (to - from) as f64
    };
    let length = channels[0].samples.len();
    let window = at(0.005);
    let level: Vec<f64> = (0..length / window)
        .map(|i| power(i * window, (i + 1) * window))
        .collect();
    let peak = level.iter().copied().fold(0.0, f64::max);
    let first = level.iter().position(|&p| p > 0.05f64.powi(2) * peak);
    let onset = first.ok_or_else(|| Error::new("a silent pipe"))? * window;
    let steady = (onset + at(STEADY.0), (onset + at(STEADY.1)).min(length));
    if steady.1 < steady.0 + at(0.6) {
        return Err(Error::new(format!("a pipe near {hz:.0} Hz too short")));
    }

    let size = steady.1 - steady.0;
    let padded = (4 * size).next_power_of_two();
    let mut spectrum = vec![0.0; padded / 2 + 1];
    for channel in channels {
        let one = power_spectrum(&channel.samples, steady.0 as isize, size, padded);
        spectrum.iter_mut().zip(one).for_each(|(sum, p)| *sum += p);
    }
    let bin = rate / padded as f64;
    let loudest = |low: f64, high: f64| {
        let bins = (low / bin).ceil() as usize..=(high / bin).floor() as usize;
        bins.max_by(|&a, &b| spectrum[a].total_cmp(&spectrum[b]))
            .unwrap_or(0)
    };
    let hz = loudest(hz / REACH, hz * REACH) as f64 * bin;
    let stands = |n: usize| {
        let middle = n as f64 * hz;
        if middle >= TOP.min(0.48 * rate) {
            return None;
        }
        let near = f64::max(4.0, 0.04 * hz);
        let peak = spectrum[loudest(middle - near, middle + near)];
        let around = ((middle - 0.25 * hz) / bin) as usize..=((middle + 0.25 * hz) / bin) as usize;
        (peak > 10.0 * median(&spectrum[around])?).then_some(peak)
    };
    let peaks: Vec<Option<f64>> = (1..=PARTIALS).map(stands).collect();
    let one = peaks[0].ok_or_else(|| Error::new(format!("no partial at {hz:.0} Hz")))?;

    let speech: Vec<Option<(f64, f64)>> = (1..=SPOKEN)
        .map(|n| peaks[n - 1].and_then(|_| rises(channels, onset, n as f64 * hz, hz)))
        .collect();
    // Where the earliest of them starts, were it a raised cosine.
    let start = |&(tenth, half): &(f64, f64)| tenth - TENTH * (half - tenth) / (0.5 - TENTH);
    let start = speech
        .iter()
        .flatten()
        .map(start)
        .fold(f64::INFINITY, f64::min);
    let (drift_db, wind_db) = held(channels, onset, hz, &peaks);
    Ok(Pipe {
        hz,
        drift_db,
        wind_db,
        level_db: 10.0 * power(steady.0, steady.1).log10(),
        levels: peaks
            .iter()
            .map(|p| p.map(|p| 10.0 * (p / one).log10()))
            .collect(),
        rise_ms: rise(&power, onset, rate),
        spans_ms: speech
            .iter()
            .map(|s| s.map(|(_, half)| 2000.0 * (half - start)))
            .collect(),
    })
}

/// How far the partials of a pipe at `hz` drift while it is held, and its wind.
fn held(
    channels: &[Audio],
    onset: usize,
    hz: f64,
    peaks: &[Option<f64>],
) -> (Vec<Option<f64>>, Option<f64>) {
    let rate = f64::from(channels[0].rate);
    let part = (0.05 * rate) as usize;
    let from = onset + (0.6 * rate) as usize;
    let level = |k: usize| {
        let range = from + k * part..from + (k + 1) * part;
        let power = |c: &Audio| Some(c.samples.get(range.clone())?.iter().map(|v| v * v).sum());
        let powers: Option<Vec<f64>> = channels.iter().map(power).collect();
        powers.map(|p| 10.0 * p.iter().sum::<f64>().log10())
    };
    let levels: Vec<f64> = (0..(DRIFTS / 0.05) as usize).map_while(level).collect();
    let own = median(&levels[..levels.len().min(20)]).unwrap_or_default();
    let end = levels.iter().position(|&l| l < own - HELD);
    // Not its last tenth of a second, where it may fall already.
    let size = end.unwrap_or(levels.len()).saturating_sub(2) * part;
    if size < (0.7 * rate) as usize {
        return (vec![None; peaks.len()], None);
    }
    let mut spectrum = vec![0.0; size / 2 + 1];
    for channel in channels {
        let one = power_spectrum(&channel.samples, from as isize, size, size);
        spectrum.iter_mut().zip(one).for_each(|(sum, p)| *sum += p);
    }
    let bin = rate / size as f64;
    let total: f64 = spectrum.iter().sum();
    // Noise per Hz `at` Hz, as a share of the tone. The median of noise lies
    // under its mean by ln 2.
    let noise = |at: f64| {
        let bins = ((at - 0.15 * hz) / bin) as usize..=((at + 0.15 * hz) / bin) as usize;
        Some(median(spectrum.get(bins)?)? / std::f64::consts::LN_2 / total / bin)
    };
    let gaps: Vec<f64> = GAPS
        .map(|n| (n as f64 + 0.5) * hz)
        .filter(|&at| at < TOP.min(0.45 * rate))
        .filter_map(noise)
        .map(|share| 10.0 * (share * hz).log10())
        .collect();

    let window = f64::max(0.1, 4.0 / hz);
    let course = |partial: f64| -> f64 {
        let one = |channel: &Audio| {
            let part = &channel.samples[from..from + size];
            let levels: Vec<f64> = envelope(part, partial, rate, window)
                .iter()
                .map(|l| 20.0 * l.max(1e-12).log10())
                .collect();
            straightened(&levels).powi(2)
        };
        channels.iter().map(one).sum::<f64>() / channels.len() as f64
    };
    let drift = peaks.iter().enumerate().map(|(n, peak)| {
        (*peak)?;
        let middle = (n + 1) as f64 * hz;
        let near = (middle - 0.02 * hz).max(0.0) / bin;
        let bins = near as usize..=((middle + 0.02 * hz) / bin).ceil() as usize + 2;
        let carrier: f64 = spectrum.get(bins)?.iter().sum::<f64>() / total;
        // A raised-cosine window lets through noise 1.5 / its length wide, half
        // of which changes the level.
        let share = noise(middle - 0.5 * hz)?.min(noise(middle + 0.5 * hz)?) * 1.5 / window;
        let hiss = 20.0 / std::f64::consts::LN_10 * (share / carrier / 2.0).sqrt();
        Some((course(middle) - hiss * hiss).max(0.0).sqrt())
    });
    (drift.collect(), median(&gaps))
}

/// The level of `samples` at `hz` through a raised cosine `window` seconds long,
/// every quarter of it.
fn envelope(samples: &[f64], hz: f64, rate: f64, window: f64) -> Vec<f64> {
    let window = hann((window * rate) as usize);
    let turn: Vec<Complex<f64>> = window
        .iter()
        .enumerate()
        .map(|(i, w)| Complex::from_polar(*w, -TAU * hz * i as f64 / rate))
        .collect();
    let at = |part: &[f64]| {
        let sum: Complex<f64> = part.iter().zip(&turn).map(|(v, t)| t * v).sum();
        sum.norm()
    };
    samples
        .windows(turn.len())
        .step_by(turn.len() / 4)
        .map(at)
        .collect()
}

/// The RMS of `values` around the straight line nearest to them.
fn straightened(values: &[f64]) -> f64 {
    let count = values.len() as f64;
    let mean = values.iter().sum::<f64>() / count;
    let at = |i: usize| i as f64 - (count - 1.0) / 2.0;
    let (mut over, mut spread) = (0.0, 0.0);
    for (i, value) in values.iter().enumerate() {
        over += at(i) * (value - mean);
        spread += at(i) * at(i);
    }
    let slope = if spread > 0.0 { over / spread } else { 0.0 };
    let off = |(i, value): (usize, &f64)| (value - mean - slope * at(i)).powi(2);
    (values.iter().enumerate().map(off).sum::<f64>() / count).sqrt()
}

/// Milliseconds from 10 to 90 % of the loudest 10 ms within half a second.
fn rise(power: &dyn Fn(usize, usize) -> f64, onset: usize, rate: f64) -> f64 {
    let level = |from: usize, to: usize| {
        let at = |ms: usize| onset + (ms as f64 * rate / 1000.0).round() as usize;
        power(at(from), at(to)).sqrt()
    };
    let top = (0..50)
        .map(|w| level(10 * w, 10 * w + 10))
        .fold(0.0, f64::max);
    let reach = |share: f64| {
        (0..500)
            .find(|&t| level(t, t + 5) >= share * top)
            .unwrap_or(500)
    };
    reach(0.9) as f64 - reach(0.1) as f64
}

/// When the partial at `partial` Hz of a pipe at `hz` first reaches a tenth and
/// a half of its steady level, in seconds from the onset; None where it sounds
/// from the start.
fn rises(channels: &[Audio], onset: usize, partial: f64, hz: f64) -> Option<(f64, f64)> {
    let rate = f64::from(channels[0].rate);
    let window = hann((f64::max(0.02, 3.0 / hz) * rate).round() as usize);
    let turn: Vec<Complex<f64>> = window
        .iter()
        .enumerate()
        .map(|(i, w)| Complex::from_polar(*w, -TAU * partial * i as f64 / rate))
        .collect();
    let level = |k: usize| {
        let middle = onset as f64 + (k as f64 * HOP - BEFORE) * rate;
        let from = middle.round() as isize - window.len() as isize / 2;
        let one = |c: &Audio| {
            let value = |i: usize| {
                usize::try_from(from + i as isize)
                    .ok()
                    .and_then(|at| c.samples.get(at))
            };
            let sum: Complex<f64> = turn
                .iter()
                .enumerate()
                .filter_map(|(i, t)| Some(t * value(i)?))
                .sum();
            sum.norm_sqr()
        };
        channels.iter().map(one).sum::<f64>().sqrt()
    };
    let levels: Vec<f64> = (0..(1.0 / HOP) as usize + (BEFORE / HOP) as usize)
        .map(level)
        .collect();
    let steady = median(&levels[((0.5 + BEFORE) / HOP) as usize..])?;
    let reach = |share: f64| {
        let at = levels.iter().position(|&l| l >= share * steady)?;
        (at > 0).then_some(at as f64 * HOP - BEFORE)
    };
    Some((reach(0.1)?, reach(0.5)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hears_a_partial_drift_and_the_wind() {
        const RATE: u32 = 44_100;
        // The second partial swings by 1 dB RMS three times a second.
        let mut state = 1u32;
        let sample = |i: usize| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = f64::from(state) / 2f64.powi(31) - 1.0;
            let t = i as f64 / f64::from(RATE);
            let swing = 10f64.powf(2f64.sqrt() * (TAU * 3.0 * t).sin() / 20.0);
            0.3 * (TAU * 220.0 * t).sin() + 0.03 * swing * (TAU * 440.0 * t).sin() + 0.003 * noise
        };
        let samples: Vec<f64> = (0..4 * RATE as usize).map(sample).collect();
        let audio = Audio {
            samples,
            rate: RATE,
        };
        let pipe = measure(&[audio], 220.0).unwrap();
        // Its power a third of its peak's square, over half the rate.
        let share = 0.003f64.powi(2) / 3.0 / (f64::from(RATE) / 2.0) * 220.0;
        let wind = 10.0 * (share / (0.045 + 0.00045)).log10();
        assert!(
            (pipe.wind_db.unwrap() - wind).abs() < 0.7,
            "{pipe:?}, {wind}"
        );
        assert!(pipe.drift_db[0].unwrap() < 0.05, "{pipe:?}");
        assert!((pipe.drift_db[1].unwrap() - 1.0).abs() < 0.2, "{pipe:?}");
    }

    #[test]
    fn reads_back_a_pipe_of_known_partials() {
        const RATE: u32 = 44_100;
        let (levels, spans) = ([0.0, -30.0, -12.0, -40.0], [0.2, 0.1, 0.3, 0.06]);
        let rise = |t: f64, span: f64| 0.5 - 0.5 * (TAU / 2.0 * (t / span).clamp(0.0, 1.0)).cos();
        let sample = |i: usize| {
            let t = i as f64 / f64::from(RATE) - 0.2;
            let partial = |n: usize| {
                let turned = (TAU * 220.0 * (n + 1) as f64 * t).sin();
                0.3 * 10f64.powf(levels[n] / 20.0) * rise(t, spans[n]) * turned
            };
            (0..4).map(partial).sum()
        };
        let samples: Vec<f64> = (0..2 * RATE as usize).map(sample).collect();
        let pipe = measure(
            &[Audio {
                samples,
                rate: RATE,
            }],
            223.0,
        )
        .unwrap();
        assert!((pipe.hz - 220.0).abs() < 0.2, "{}", pipe.hz);
        for n in 0..4 {
            assert!(
                (pipe.levels[n].unwrap() - levels[n]).abs() < 0.3,
                "{pipe:?}"
            );
            let span = pipe.spans_ms[n].unwrap() / 1000.0;
            assert!((span / spans[n] - 1.0).abs() < 0.25, "{pipe:?}");
        }
        assert!(
            pipe.levels[4..].iter().all(|l| l.is_none_or(|l| l < -70.0)),
            "{pipe:?}"
        );
        assert!((pipe.rise_ms - 118.0).abs() < 25.0, "{}", pipe.rise_ms);
    }
}
