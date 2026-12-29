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
    Ok(Pipe {
        hz,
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
