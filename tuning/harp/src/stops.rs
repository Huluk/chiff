//! How fast a string falls that a hand stops, in recordings of whole pieces
//! with their scores.

use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::db;
use chiff_tune::{Error, Result};
use rustfft::FftPlanner;
use rustfft::num_complex::Complex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::f64::consts::PI;

/// The A4 the harp is tuned to, in Hz.
const A4: f64 = 442.0;

/// How many partials of each pitch are looked at, up to how many Hz.
const PARTIALS: u32 = 8;
const TOP: f64 = 5000.0;

/// How long the window is a partial is heard through, in s, and how far apart
/// its levels are taken.
const WINDOW: f64 = 0.03;
const HOP: f64 = 0.002;

/// How much of each recording is read, in s.
const READ: f64 = 47.0;

/// Up to how many Hz on either side of a partial are read.
const HALF: f64 = 400.0;

/// A stop falls by [`DEEP`] dB within [`QUICK`] s: evenly, by 1/e in 33 ms or
/// less; slower ones only where they fall faster on the way. Which falls count
/// decides the median: of those that take twice as long it is 52 ms.
const QUICK: f64 = 0.05;
const DEEP: f64 = 13.0;

/// The softest level a string is stopped from, in dB.
const SOFTEST: f64 = -62.0;

/// A partial stopped.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stop {
    /// Seconds into the recording.
    pub at: f64,
    /// Where the partial lies.
    pub hz: f64,
    /// Its level before, in dB.
    pub level: f64,
    /// Its time to 1/e, in ms.
    pub falls: f64,
}

/// The score of the recording at `path`, as played without ornaments; none of
/// other files.
pub fn score_of(path: &str) -> Option<String> {
    let name = path.strip_prefix("audio/")?;
    let (piece, _) = name.split_once('_')?;
    Some(format!("scores/{piece}_O_Score.xml"))
}

/// The keys written in `score` (MusicXML), each once.
pub fn keys(score: &str) -> Result<BTreeSet<u8>> {
    let mut keys = BTreeSet::new();
    for pitch in score.split("<pitch>").skip(1) {
        let pitch = pitch.split("</pitch>").next().unwrap_or("");
        let of = |tag: &str| {
            let (_, rest) = pitch.split_once(&format!("<{tag}>"))?;
            Some(rest.split_once('<')?.0.trim())
        };
        let step = match of("step") {
            Some("C") => 0,
            Some("D") => 2,
            Some("E") => 4,
            Some("F") => 5,
            Some("G") => 7,
            Some("A") => 9,
            Some("B") => 11,
            other => return Err(Error::new(format!("a pitch on step {other:?}"))),
        };
        let number = |tag| of(tag).map_or(Ok(0), str::parse::<i32>);
        let wrong = |e| Error::new(format!("a pitch of a score: {e}"));
        let key =
            step + number("alter").map_err(wrong)? + 12 * (number("octave").map_err(wrong)? + 1);
        keys.insert(u8::try_from(key).map_err(|e| Error::new(format!("key {key}: {e}")))?);
    }
    Ok(keys)
}

/// The partials of `keys` stopped in `channels`, a stop that several share
/// once: that of the loudest.
pub fn measure(channels: &[Audio], keys: &BTreeSet<u8>) -> Vec<Stop> {
    let rate = f64::from(channels[0].rate);
    let count = channels[0].samples.len().min((READ * rate) as usize);
    let size = (count + rate as usize).next_power_of_two();
    let mut whole = vec![Complex::new(0.0, 0.0); size];
    for (i, slot) in whole.iter_mut().enumerate().take(count) {
        let sum: f64 = channels.iter().map(|c| c.samples[i]).sum();
        slot.re = sum / channels.len() as f64;
    }
    let mut planner = FftPlanner::new();
    planner.plan_fft_forward(size).process(&mut whole);
    let bin = |hz: f64| (hz * size as f64 / rate) as usize;
    // The band read, moved to 0 Hz and through the window.
    let half = bin(HALF);
    let back = planner.plan_fft_inverse(2 * half);
    let window: Vec<f64> = (0..2 * half)
        .map(|i| {
            if i < half {
                i as f64
            } else {
                i as f64 - 2.0 * half as f64
            }
        })
        .map(|i| hann(i * rate / size as f64 * WINDOW))
        .collect();
    let unwindowed = Windowed::new();
    let mut stops = Vec::new();
    for &key in keys {
        for n in 1..=PARTIALS {
            let hz = A4 * 2f64.powf((f64::from(key) - 69.0) / 12.0) * f64::from(n);
            if hz > TOP {
                break;
            }
            let near = bin(0.994 * hz)..bin(1.012 * hz);
            let found = near.max_by(|&a, &b| whole[a].norm_sqr().total_cmp(&whole[b].norm_sqr()));
            let middle = found.unwrap_or(bin(hz));
            let mut band: Vec<Complex<f64>> = (0..2 * half)
                .map(|i| {
                    if i < half {
                        middle + i
                    } else {
                        size + middle + i - 2 * half
                    }
                })
                .zip(&window)
                .map(|(k, w)| whole[k % size] * w * 2.0 / size as f64)
                .collect();
            back.process(&mut band);
            let step = HOP * rate * (2 * half) as f64 / size as f64;
            let levels: Vec<f64> = (0..(count as f64 / rate / HOP) as usize)
                .map(|i| {
                    let at = i as f64 * step;
                    let (i, t) = (at as usize, at.fract());
                    let power = |i: usize| db(band.get(i).map_or(0.0, Complex::norm_sqr) + 1e-14);
                    power(i) * (1.0 - t) + power(i + 1) * t
                })
                .collect();
            stops.extend(falls(&levels).into_iter().map(|(at, level, ms)| Stop {
                at: at as f64 * HOP,
                hz,
                level,
                falls: unwindowed.at(ms),
            }));
        }
    }
    stops.sort_by(|a, b| b.level.total_cmp(&a.level));
    let mut kept: Vec<Stop> = Vec::new();
    for stop in stops {
        let same = |k: &Stop| (k.at - stop.at).abs() < 0.08 && (k.hz - stop.hz).abs() < 45.0;
        if !kept.iter().any(same) {
            kept.push(stop);
        }
    }
    kept
}

/// Where a partial of `levels`, one each [`HOP`], falls from a steady level by
/// 15 dB and stays down: when, from what level, and its time to 1/e in ms as
/// heard through the window.
fn falls(levels: &[f64]) -> Vec<(usize, f64, f64)> {
    let steps = |s: f64| (s / HOP).round() as usize;
    let over = steps(QUICK);
    let fallen = |i: usize| levels.get(i + over).map_or(0.0, |after| levels[i] - after);
    let mut found = Vec::new();
    let mut i = steps(0.12);
    while i + 300 < levels.len() {
        let steepest = |i: usize| (i - 20..i + 20).all(|j| fallen(j) <= fallen(i));
        if fallen(i) > DEEP && steepest(i) {
            found.extend(fall(levels, (i - steps(0.03)).max(60)));
            i += 40;
        }
        i += 1;
    }
    found
}

fn fall(levels: &[f64], i: usize) -> Option<(usize, f64, f64)> {
    let steps = |s: f64| (s / HOP).round() as usize;
    let before = &levels[i.checked_sub(steps(0.1))?..i - steps(0.02)];
    let most = before.iter().copied().fold(f64::MIN, f64::max);
    let least = before.iter().copied().fold(f64::MAX, f64::min);
    let mut sorted = before.to_vec();
    sorted.sort_by(f64::total_cmp);
    if most - least > 5.0 || sorted[sorted.len() / 2] < SOFTEST {
        return None;
    }
    let level = *before.last()?;
    let after = &levels[i..(i + steps(0.3)).min(levels.len())];
    let down = |by: f64| after.iter().position(|&l| l < level - by);
    let (from, to) = (down(3.0)?, down(15.0)?);
    let hold = &levels[i + to..(i + to + steps(0.06)).min(levels.len())];
    let stays = hold.len() >= 10 && hold.iter().all(|&l| l <= level - DEEP);
    (stays && to > from).then(|| (i + from, level, to_e((to - from) as f64 * HOP)))
}

/// The time to 1/e in ms of a fall from 3 to 15 dB down within `seconds`.
fn to_e(seconds: f64) -> f64 {
    seconds * 1000.0 * 8.686 / 12.0
}

/// The spectrum of a Hann window at `x` turns over its length, 1 at 0.
fn hann(x: f64) -> f64 {
    if x == 0.0 {
        return 1.0;
    }
    if (x.abs() - 1.0).abs() < 1e-9 {
        return 0.5;
    }
    (PI * x).sin() / (PI * x) / (1.0 - x * x)
}

/// What falls look like through the window: each time to 1/e, from 1 ms on,
/// as heard.
struct Windowed(Vec<f64>);

impl Windowed {
    fn new() -> Windowed {
        let step = 5e-4;
        let half = (WINDOW / 2.0 / step) as i32;
        let weights: Vec<f64> = (-half..=half)
            .map(|i| 0.5 + 0.5 * (2.0 * PI * f64::from(i) * step / WINDOW).cos())
            .collect();
        let whole: f64 = weights.iter().sum();
        let heard = |ms: i32| {
            let level = |t: f64| {
                if t < 0.0 {
                    1.0
                } else {
                    (-t * 1000.0 / f64::from(ms)).exp()
                }
            };
            let through = |i: i32| {
                let of = (-half..=half).zip(&weights);
                let sum: f64 = of.map(|(j, w)| w * level(f64::from(i + j) * step)).sum();
                2.0 * db(sum / whole)
            };
            let down = |by: f64| (-half..1000).find(|&i| through(i) < -by).unwrap_or(1000);
            to_e(f64::from(down(15.0) - down(3.0)) * step)
        };
        Windowed((1..90).map(heard).collect())
    }

    /// The time to 1/e of what is `heard`.
    fn at(&self, heard: f64) -> f64 {
        let i = self.0.partition_point(|&h| h < heard);
        if i == 0 || i == self.0.len() {
            return (i.max(1)) as f64;
        }
        let (a, b) = (self.0[i - 1], self.0[i]);
        i as f64 + (heard - a) / (b - a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_keys_of_a_score() {
        let score = "<note><pitch><step>B</step><alter>-1</alter><octave>3</octave></pitch></note>\
                     <note><rest/></note><note><pitch><step>C</step><octave>4</octave></pitch>";
        assert_eq!(keys(score).unwrap(), BTreeSet::from([58, 60]));
        assert!(keys("<pitch><step>H</step></pitch>").is_err());
    }

    /// A string stopped after a second is found, and how fast; one stopped much
    /// quicker than the window is long is hard to tell from one at once.
    #[test]
    fn finds_how_fast_a_string_stops() {
        for ms in [16.0, 30.0] {
            let rate = 44_100;
            let hz = A4 * 2f64.powf(-2.0 / 12.0);
            let sample = |i: u32| {
                let t = f64::from(i) / f64::from(rate);
                let stopped = (-(t - 1.0).max(0.0) * 1000.0 / ms).exp();
                // What still sounds in the room.
                let level = (-0.8 * t).exp() * (0.96 * stopped + 0.04);
                0.3 * level * (2.0 * PI * hz * t).sin()
            };
            let samples = (0..2 * rate).map(sample).collect();
            let stops = measure(&[Audio { samples, rate }], &BTreeSet::from([67]));
            assert_eq!(stops.len(), 1, "{stops:?}");
            assert!((stops[0].falls - ms).abs() < 4.0, "{ms}: {stops:?}");
            assert!((stops[0].at - 1.0).abs() < 0.03);
        }
    }
}
