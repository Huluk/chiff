//! The notes of a scale played on one string: how strong each harmonic is and
//! what sounds between them.

use crate::track::{pitch, turns};
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::{db, median};
use chiff_tune::{Error, Result};
use rustfft::FftPlanner;
use rustfft::num_complex::Complex;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// The strings by name, from the lowest.
pub const STRINGS: [&str; 4] = ["C", "G", "D", "A"];

/// The highest harmonic measured.
const MOST: usize = 120;

/// A note bowed on a string.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bowed {
    /// Whether it is played ff, else mf.
    pub loud: bool,
    /// Which of [`STRINGS`].
    pub string: usize,
    /// Its pitch in Hz.
    pub hz: f64,
    /// The level of each harmonic in dB.
    pub levels: Vec<f64>,
}

/// Which dynamic, string and lowest key `row` has, noted `<mf|ff> <string>
/// <key>`.
fn noted(row: &Row) -> Result<(bool, usize, f64)> {
    let words: Vec<&str> = row.note.split(' ').collect();
    let wrong = || Error::new(format!("{}: want <mf|ff> <string> <key>", row.path));
    let [dynamic @ ("mf" | "ff"), string, key] = words[..] else {
        return Err(wrong());
    };
    let string = STRINGS.iter().position(|s| *s == string);
    let key = key.parse().map_err(|_| wrong())?;
    Ok((dynamic == "ff", string.ok_or_else(wrong)?, key))
}

fn hz_of(note: f64) -> f64 {
    440.0 * ((note - 69.0) / 12.0).exp2()
}

/// Where the notes of a scale lie in `x`: louder than 32 dB below the loud ones,
/// for 0.4 s at least, 0.12 s of less between them.
fn split(audio: &Audio) -> Vec<(usize, usize)> {
    let hop = (f64::from(audio.rate) * 0.01) as usize;
    let power = |x: &[f64]| db(x.iter().map(|x| x * x).sum::<f64>() / hop as f64 + 1e-14);
    let levels: Vec<f64> = audio.samples.chunks_exact(hop).map(power).collect();
    let mut sorted = levels.clone();
    sorted.sort_by(f64::total_cmp);
    let least = sorted[(0.97 * (sorted.len() - 1) as f64) as usize] - 32.0;
    let loud = (0..levels.len()).filter(|&i| levels[i] > least);
    let mut notes: Vec<(usize, usize)> = Vec::new();
    for i in loud {
        match notes.last_mut() {
            Some((_, last)) if i - *last <= 12 => *last = i,
            _ => notes.push((i, i)),
        }
    }
    notes.retain(|(from, last)| last - from > 40);
    let samples = |(from, last): (usize, usize)| (from * hop, (last + 1) * hop);
    notes.into_iter().map(samples).collect()
}

/// `x` between its samples, at `at`, by a windowed sinc 16 samples either way.
fn between(x: &[f64], at: f64) -> f64 {
    const REACH: isize = 16;
    let first = at.floor() as isize;
    let near = (first - REACH + 1..=first + REACH).filter_map(|i| {
        let value = x.get(usize::try_from(i).ok()?)?;
        let off = at - i as f64;
        let sinc = if off.abs() < 1e-9 {
            1.0
        } else {
            (PI * off).sin() / (PI * off)
        };
        let window = 0.5 + 0.5 * (PI * off / REACH as f64).cos();
        Some(value * sinc * window)
    });
    near.sum()
}

/// The levels of the harmonics of `note`, whose pitch lies between `low` and
/// `high` Hz, and that pitch; none where hardly any is heard. The middle of the
/// note is read along its own turns, so that no vibrato blurs its harmonics;
/// what lies between them is taken off.
fn harmonics(note: &Audio, low: f64, high: f64) -> Option<(f64, Vec<f64>)> {
    let rate = f64::from(note.rate);
    let pitch = pitch(note, low, high);
    let clear = pitch.clear(0.85);
    let hz = median(&clear).filter(|_| clear.len() >= 40)?;
    let count = note.samples.len();
    let edge = |s: f64| (s * rate) as usize;
    let long = count > edge(0.35) * 2 + edge(0.3);
    let (from, to) = if long {
        (edge(0.35), count - edge(0.35))
    } else {
        (edge(0.25), count.checked_sub(edge(0.2))?)
    };
    let turns = turns(&pitch.at_samples(0.85, count, note.rate), note.rate);
    let whole = |at: f64| at as usize;
    let (first, last) = (turns[from].ceil(), turns[to - 1].floor());
    let periods = whole(last - first).checked_sub(1).filter(|&n| n > 4)?;
    let each = 2 * (rate / hz).ceil().max(8.0) as usize;
    let mut sample = from;
    let size = periods * each;
    let mut buffer: Vec<Complex<f64>> = (0..size)
        .map(|i| {
            let turn = first + i as f64 / each as f64;
            while turns[sample + 1] < turn {
                sample += 1;
            }
            let share = (turn - turns[sample]) / (turns[sample + 1] - turns[sample]);
            let window = 0.5 - 0.5 * (2.0 * PI * i as f64 / size as f64).cos();
            let value = between(&note.samples, sample as f64 + share);
            Complex::new(value * window, 0.0)
        })
        .collect();
    FftPlanner::new()
        .plan_fft_forward(size)
        .process(&mut buffer);
    let scale = 2.0 / (0.375 * size as f64) / size as f64;
    let power: Vec<f64> = buffer.iter().map(|v| v.norm_sqr() * scale).collect();
    let most = MOST.min((0.45 * rate / hz) as usize);
    let near = whole(0.22 * periods as f64).max(2);
    let (nearer, farther) = (whole(0.4 * periods as f64), whole(0.6 * periods as f64));
    let level = |n: usize| {
        let at = n * periods;
        let own = &power[at - near..=at + near];
        let sides = power[at - farther..at - nearer]
            .iter()
            .chain(&power[at + nearer..at + farther]);
        let beside = sides.sum::<f64>() / (2 * (farther - nearer)) as f64;
        db((own.iter().sum::<f64>() - beside * own.len() as f64).max(1e-14))
    };
    Some((hz, (1..=most).map(level).collect()))
}

/// The notes of the scale `audio` that `row` holds: rising by semitones, more or
/// less, from the key noted.
pub fn measure(audio: &Audio, row: &Row) -> Result<Vec<Bowed>> {
    let (loud, string, lowest) = noted(row)?;
    let mut last: Option<f64> = None;
    let mut notes = Vec::new();
    for (from, to) in split(audio) {
        let (low, high) = match last {
            None => (lowest - 1.3, lowest + 1.3),
            Some(last) => (last + 0.2, last + 1.9),
        };
        let note = Audio {
            samples: audio.samples[from..to].to_vec(),
            rate: audio.rate,
        };
        let heard = harmonics(&note, hz_of(low), hz_of(high));
        last = Some(match &heard {
            Some((hz, _)) => 69.0 + 12.0 * (hz / 440.0).log2(),
            None => last.map_or(lowest, |last| last + 0.85),
        });
        notes.extend(heard.map(|(hz, levels)| Bowed {
            loud,
            string,
            hz,
            levels,
        }));
    }
    if notes.is_empty() {
        return Err(Error::new(format!("{}: no notes", row.path)));
    }
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// Two notes with a vibrato, their harmonics falling by 6 dB an octave but
    /// for a weak third.
    #[test]
    fn takes_a_scale_apart() {
        let rate = 44_100;
        let mut samples = vec![0.0; 10_000];
        for key in [57.0, 58.0] {
            let sway = |i: usize| (TAU * 5.5 * i as f64 / 44_100.0).sin() / 60.0;
            let pitches: Vec<f64> = (0..70_000).map(|i| hz_of(key + 6.0 * sway(i))).collect();
            let wave = |turns: &f64| {
                let part = |n: f64| (TAU * n * turns).sin() / n * if n == 3.0 { 0.1 } else { 1.0 };
                0.2 * (1..=8).map(|n| part(f64::from(n))).sum::<f64>()
            };
            samples.extend(turns(&pitches, rate).iter().map(wave));
            samples.extend(vec![0.0; 10_000]);
        }
        let row = Row {
            path: "a.aiff".into(),
            sha256: String::new(),
            bytes: 0,
            url: None,
            singer: None,
            split: chiff_tune::manifest::Split::None,
            note: "mf A 57".into(),
        };
        let notes = measure(&Audio { samples, rate }, &row).unwrap();
        assert_eq!(notes.len(), 2);
        assert!((notes[1].hz / hz_of(58.0) - 1.0).abs() < 1e-3);
        for note in &notes {
            assert_eq!((note.loud, note.string), (false, 3));
            let level = |n: usize| note.levels[n - 1] - note.levels[0];
            assert!((level(2) + 6.02).abs() < 0.2, "{}", level(2));
            assert!((level(3) + 29.54).abs() < 0.5, "{}", level(3));
            assert!((level(8) + 18.06).abs() < 0.4, "{}", level(8));
            assert!(level(10) < -45.0, "{}", level(10));
        }
    }
}
