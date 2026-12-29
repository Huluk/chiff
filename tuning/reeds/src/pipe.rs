//! One reed pipe measured: how loud its partials are once it speaks, how groups
//! of them get there, what sounds between them, and how they flicker.

use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::median;
use chiff_tune::measure::spectrum::power_spectrum;
use chiff_tune::{Error, Result};
use rustfft::num_complex::Complex;
use serde::{Deserialize, Serialize};
use std::f64::consts::{LN_2, LN_10, TAU};
use std::ops::Range;

/// How many partials are measured.
pub const PARTIALS: usize = 160;

/// Partials are measured up to here in Hz.
const TOP: f64 = 16_000.0;

/// How far a pipe may lie from its key's pitch, as a ratio.
const REACH: f64 = 1.05;

/// Seconds after the onset between which a pipe sounds steadily.
const STEADY: (f64, f64) = (0.6, 1.8);

/// The groups of partials that speak together, from 0; of the last only those
/// up to the 24th are listened to.
pub const GROUPS: [Range<usize>; 5] = [0..1, 1..2, 2..4, 4..8, 8..24];

/// The groups of partials that flicker alike, from 0.
pub const FLICKERS: [Range<usize>; 4] = [8..16, 16..32, 32..64, 64..PARTIALS];

/// The bands in Hz in which a part of the partials sounds as noise.
pub const BANDS: [(f64, f64); 4] = [
    (2000.0, 4000.0),
    (4000.0, 6000.0),
    (6000.0, 8000.0),
    (8000.0, TOP),
];

/// Seconds between two readings of a partial's level.
const HOP: f64 = 0.003;

/// How much of the time before the onset is looked at, and after it, in seconds.
const BEFORE: f64 = 0.1;
const AFTER: f64 = 1.2;

/// Until when after the onset a swell may peak, in seconds.
const SWELLS: f64 = 0.5;

/// The time a raised cosine's integral takes from 10 to 90 %, as a share of its
/// length: how long a tone that starts at once seems to rise through it.
const SMEARED: f64 = 0.482;

/// What is measured of a pipe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reed {
    /// Its pitch in Hz.
    pub hz: f64,
    /// How loud it is once it speaks, in dB, as its file has it.
    pub level_db: f64,
    /// The power of each partial in dB against all of them; None where it does
    /// not stand clear of the noise.
    pub levels: Vec<Option<f64>>,
    /// By the groups of [`GROUPS`]: when each reaches a tenth of its steady
    /// level, in ms after the first partial does.
    pub start_ms: Vec<Option<f64>>,
    /// The ms each takes from a tenth to nine.
    pub rise_ms: Vec<Option<f64>>,
    /// When each is loudest, in ms after the first partial reaches a tenth.
    pub peak_ms: Vec<Option<f64>>,
    /// How far it is over its steady level there, in dB.
    pub swell_db: Vec<Option<f64>>,
    /// When the swell of the whole is over, in ms.
    pub settle_ms: f64,
    /// How loud it sounds half way between its harmonics as it starts, in dB
    /// against these.
    pub between_db: f64,
    /// The time constant in ms this falls with.
    pub fall_ms: f64,
    /// How much its partials flicker by the groups of [`FLICKERS`], in dB, without
    /// what the noise around them does.
    pub flicker_db: Vec<Option<f64>>,
    /// The share of its partials that is noise, by the bands of [`BANDS`].
    pub noise: Vec<Option<f64>>,
}

/// The pipe in `channels`, near `hz`.
pub fn measure(channels: &[Audio], hz: f64) -> Result<Reed> {
    let rate = f64::from(channels[0].rate);
    let at = |seconds: f64| (seconds * rate).round() as usize;
    let length = channels[0].samples.len();
    let window = at(0.005);
    let power = |from: usize, to: usize| -> f64 {
        let part = |c: &Audio| c.samples[from..to].iter().map(|v| v * v).sum::<f64>();
        channels.iter().map(part).sum::<f64>() / (to - from) as f64
    };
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
    let noise = |middle: f64| {
        let part = ((middle - 0.15 * hz) / bin) as usize..=((middle + 0.15 * hz) / bin) as usize;
        // The median of noise lies under its mean by ln 2.
        Some(median(spectrum.get(part)?)? / LN_2)
    };
    let mut hz = loudest(hz / REACH, hz * REACH) as f64 * bin;
    let mut sure = 1;
    let mut powers = Vec::new();
    let mut around = Vec::new();
    for n in 1..=PARTIALS {
        let middle = n as f64 * hz;
        if middle + 0.5 * hz >= TOP.min(0.48 * rate) {
            break;
        }
        let near = f64::max(4.0, 0.04 * hz);
        let top = loudest(middle - near, middle + near);
        let hiss = noise(middle - 0.5 * hz).zip(noise(middle + 0.5 * hz));
        let hiss = hiss.map_or(0.0, |(a, b)| (a + b) / 2.0);
        around.push(hiss * hz / bin);
        let clear = spectrum[top] > 10.0 * hiss;
        if clear && n <= 2 * sure {
            hz = top as f64 * bin / n as f64;
            sure = n;
        }
        let bins = ((middle - near) / bin) as usize..=((middle + near) / bin) as usize;
        let whole: f64 = spectrum[bins.clone()].iter().sum();
        powers.push(clear.then_some((whole - hiss * bins.count() as f64).max(1e-30)));
    }
    let total: f64 = powers.iter().flatten().sum();
    if powers.first().is_none_or(Option::is_none) {
        return Err(Error::new(format!("no partial at {hz:.0} Hz")));
    }
    let share = |&(low, high): &(f64, f64)| {
        let in_band = |n: &usize| (low..high).contains(&((n + 1) as f64 * hz));
        let (mut noise, mut tone) = (0.0, 0.0);
        for n in (0..powers.len()).filter(in_band) {
            noise += around[n];
            tone += powers[n].unwrap_or(0.0);
        }
        // Where hardly any partial is left the share says nothing.
        (tone > 1e-6 * total).then(|| noise / (noise + tone))
    };
    let bands = BANDS.iter().map(share).collect();
    let speech = speak(channels, onset, hz, &powers);
    let flicker_db = FLICKERS
        .iter()
        .map(|group| {
            // Eight of a group tell as much as all.
            let stride = (group.len() / 8).max(1);
            let one = |n: usize| {
                let power = (*powers.get(n)?)?;
                flicker(channels, steady, (n + 1) as f64 * hz, hz, around[n] / power)
            };
            let all: Vec<f64> = group.clone().step_by(stride).filter_map(one).collect();
            median(&all)
        })
        .collect();
    powers.resize(PARTIALS, None);
    Ok(Reed {
        hz,
        level_db: 10.0 * power(steady.0, steady.1).log10(),
        levels: powers
            .iter()
            .map(|p| p.map(|p| 10.0 * (p / total).log10()))
            .collect(),
        flicker_db,
        noise: bands,
        ..speech
    })
}

/// How much the partial at `partial` Hz of a pipe at `hz` changes its level in the
/// samples `within`, in dB RMS, the wind around it being `noise` times as
/// loud from one harmonic to the next.
fn flicker(
    channels: &[Audio],
    within: (usize, usize),
    partial: f64,
    hz: f64,
    noise: f64,
) -> Option<f64> {
    let rate = f64::from(channels[0].rate);
    let window = f64::max(0.05, 4.0 / hz);
    let count = (window * rate) as usize;
    let mut sum = 0.0;
    for channel in channels {
        let levels: Vec<f64> = (within.0..within.1.saturating_sub(count))
            .step_by(count / 4)
            .map(|from| {
                10.0 * heard(channel, from as isize, count, partial)
                    .max(1e-24)
                    .log10()
            })
            .collect();
        let mean = levels.iter().sum::<f64>() / levels.len() as f64;
        sum += levels.iter().map(|l| (l - mean).powi(2)).sum::<f64>() / levels.len() as f64;
    }
    // The window lets through noise 1.5 / its length wide, half of which
    // changes the level.
    let hiss = (20.0 / LN_10).powi(2) * noise * 1.5 / window / hz / 2.0;
    let own = sum / channels.len() as f64 - hiss;
    Some(own.max(0.0).sqrt())
}

/// The power of `channel` at `hz` through a raised cosine of `count` samples from
/// `from`, those outside it silent.
fn heard(channel: &Audio, from: isize, count: usize, hz: f64) -> f64 {
    let turn = Complex::from_polar(1.0, -TAU * hz / f64::from(channel.rate));
    let round = Complex::from_polar(1.0, TAU / count as f64);
    let (mut phase, mut window) = (Complex::new(1.0, 0.0), Complex::new(1.0, 0.0));
    let mut sum = Complex::new(0.0, 0.0);
    for i in 0..count {
        let sample = usize::try_from(from + i as isize)
            .ok()
            .and_then(|at| channel.samples.get(at));
        if let Some(sample) = sample {
            sum += phase * (sample * (0.5 - 0.5 * window.re));
        }
        phase *= turn;
        window *= round;
    }
    sum.norm_sqr()
}

/// How the pipe at `hz` with partials of `powers` starts to speak around
/// `onset`; the rest of it left empty.
fn speak(channels: &[Audio], onset: usize, hz: f64, powers: &[Option<f64>]) -> Reed {
    let rate = f64::from(channels[0].rate);
    let steps = ((BEFORE + AFTER) / HOP) as usize;
    // The power at `partial` Hz over time, through a raised cosine this long.
    let course = |partial: f64, window: f64| -> Vec<f64> {
        let count = (window * rate).round() as usize;
        let one = |k: usize| {
            let middle = onset as f64 + (k as f64 * HOP - BEFORE) * rate;
            let from = middle.round() as isize - count as isize / 2;
            channels
                .iter()
                .map(|c| heard(c, from, count, partial))
                .sum()
        };
        (0..steps).map(one).collect()
    };
    let window = f64::max(0.012, 3.0 / hz);
    let mut whole = vec![0.0; steps];
    let courses: Vec<Option<Vec<f64>>> = GROUPS
        .iter()
        .map(|group| {
            let mut sum = vec![0.0; steps];
            let mut any = false;
            for n in group.clone() {
                if powers.get(n).copied().flatten().is_some() {
                    let one = course((n + 1) as f64 * hz, window);
                    sum.iter_mut().zip(one).for_each(|(s, p)| *s += p);
                    any = true;
                }
            }
            whole.iter_mut().zip(&sum).for_each(|(w, s)| *w += s);
            any.then(|| sum.iter().map(|p| p.sqrt()).collect())
        })
        .collect();
    let whole: Vec<f64> = whole.iter().map(|p| p.sqrt()).collect();
    let step = |seconds: f64| ((seconds + BEFORE) / HOP) as usize;
    let steady = |levels: &[f64]| median(&levels[step(STEADY.0)..]).unwrap_or(1e-30);
    let reach = |levels: &[f64], share: f64| {
        let level = share * steady(levels);
        let k = levels.iter().position(|&l| l >= level).unwrap_or(0);
        if k == 0 {
            return 0.0;
        }
        let (a, b) = (levels[k - 1], levels[k]);
        ((k - 1) as f64 + (level - a) / (b - a)) * HOP * 1000.0
    };
    let top = |levels: &[f64]| {
        let part = &levels[..step(SWELLS)];
        (0..part.len())
            .max_by(|&a, &b| part[a].total_cmp(&part[b]))
            .unwrap_or(0)
    };
    let first = courses[0].as_ref().map_or(0.0, |c| reach(c, 0.1));
    let each = |of: &dyn Fn(&[f64]) -> f64| -> Vec<Option<f64>> {
        courses.iter().map(|c| c.as_deref().map(of)).collect()
    };
    let swell = |levels: &[f64]| 20.0 * (levels[top(levels)] / steady(levels)).log10();
    let settled = {
        let over = steady(&whole) + 0.1 * (whole[top(&whole)] - steady(&whole)).max(0.0);
        let from = top(&whole);
        let after = whole[from..].iter().position(|&l| l <= over);
        (from + after.unwrap_or(0)) as f64 * HOP * 1000.0 - first
    };

    let smeared = 1000.0 * SMEARED * window;
    // Between the harmonics the window has to keep these out.
    let window = f64::max(0.04, 8.0 / hz);
    let mut between = vec![0.0; steps];
    let mut gaps = 0;
    for n in 0..8 {
        let Some((a, b)) = powers.get(n..n + 2).and_then(|p| p[0].zip(p[1])) else {
            continue;
        };
        let level = course((n as f64 + 1.5) * hz, window);
        // As loud as `heard` has a harmonic of that power.
        let own = steady(&course((n + 1) as f64 * hz, window)) * (b / a).sqrt();
        let still = steady(&level);
        for (sum, l) in between.iter_mut().zip(&level) {
            *sum += ((l - still) / own).max(0.0);
        }
        gaps += 1;
    }
    let share: Vec<f64> = between.iter().map(|b| b / gaps.max(1) as f64).collect();
    let from = top(&share);
    let loudest = share[from].max(1e-6);
    let until = share[from..]
        .iter()
        .position(|&s| s < 0.05 * loudest)
        .unwrap_or(share.len() - from);
    // Its power falls to a twentieth in 1.5 time constants.
    let fall_ms = until as f64 * HOP * 1000.0 / (20f64.ln() / 2.0);
    Reed {
        hz,
        level_db: 0.0,
        levels: Vec::new(),
        start_ms: each(&|c| reach(c, 0.1) - first),
        rise_ms: each(&|c| {
            let seen = reach(c, 0.9) - reach(c, 0.1);
            (seen * seen - smeared * smeared).max(0.0).sqrt()
        }),
        peak_ms: each(&|c| top(c) as f64 * HOP * 1000.0 - first),
        swell_db: each(&swell),
        settle_ms: settled,
        between_db: 10.0 * loudest.log10(),
        fall_ms,
        flicker_db: Vec::new(),
        noise: Vec::new(),
    }
}

/// A raised cosine, for the tests' pipes.
#[cfg(test)]
fn rise(t: f64) -> f64 {
    0.5 - 0.5 * (TAU / 2.0 * t.clamp(0.0, 1.0)).cos()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_back_a_reed_of_known_partials() {
        const RATE: u32 = 44_100;
        let hz = 220.0;
        let levels = [
            0.0, -12.0, -3.0, -15.0, -2.0, -14.0, -6.0, -12.0, -9.0, -20.0,
        ];
        let sample = |i: usize| {
            let t = i as f64 / f64::from(RATE) - 0.2;
            let partial = |n: usize| {
                // The first rises over 170 ms, 10 to 90 % in 100, the others
                // over half that.
                let span = if n == 0 { 0.17 } else { 0.085 };
                0.1 * 10f64.powf(levels[n] / 20.0)
                    * rise(t / span)
                    * (TAU * hz * (n + 1) as f64 * t).sin()
            };
            (0..levels.len()).map(partial).sum()
        };
        let samples: Vec<f64> = (0..5 * RATE as usize / 2).map(sample).collect();
        let reed = measure(
            &[Audio {
                samples,
                rate: RATE,
            }],
            223.0,
        )
        .unwrap();
        assert!((reed.hz - hz).abs() < 0.1, "{}", reed.hz);
        for (n, level) in levels.iter().enumerate() {
            let heard = reed.levels[n].unwrap() - reed.levels[0].unwrap();
            assert!((heard - level).abs() < 0.2, "{n}: {heard}");
        }
        assert!(reed.levels[10..].iter().all(Option::is_none));
        let rises: Vec<f64> = reed.rise_ms.iter().flatten().copied().collect();
        assert!((rises[0] - 100.0).abs() < 8.0, "{rises:?}");
        assert!((rises[2] - 50.0).abs() < 8.0, "{rises:?}");
        assert!(reed.swell_db.iter().flatten().all(|s| s.abs() < 0.1));
        assert!(reed.between_db < -25.0, "{}", reed.between_db);
        assert!(reed.flicker_db[0].unwrap() < 0.05);
    }
}
