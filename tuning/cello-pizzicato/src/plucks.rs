//! The plucks of a scale played on one string: where each starts and which key it
//! sounds.

use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::db;
use chiff_tune::measure::spectrum::power_spectrum;
use chiff_tune::{Error, Result};

/// The strings by name, from the lowest, and the keys of them open.
pub const STRINGS: [&str; 4] = ["C", "G", "D", "A"];
pub const OPEN: [u8; 4] = [36, 43, 50, 57];

/// The dynamics recorded, the softest first.
pub const DYNAMICS: [&str; 3] = ["pp", "mf", "ff"];

/// A pluck, cut out of its scale.
pub struct Cut {
    /// The key next to its pitch: the steps of the scales are no even semitones.
    pub key: u8,
    /// From 30 ms before it starts.
    pub audio: Audio,
}

/// Which dynamic, string and lowest key `row` has, noted `<pp|mf|ff> <string>
/// <key>`.
pub fn noted(row: &Row) -> Result<(usize, usize, f64)> {
    let words: Vec<&str> = row.note.split(' ').collect();
    let wrong = || Error::new(format!("{}: want <pp|mf|ff> <string> <key>", row.path));
    let [dynamic, string, key] = words[..] else {
        return Err(wrong());
    };
    let place = |of: &[&str], name| of.iter().position(|s| *s == name).ok_or_else(wrong);
    let key = key.parse().map_err(|_| wrong())?;
    Ok((place(&DYNAMICS, dynamic)?, place(&STRINGS, string)?, key))
}

pub fn hz_of(note: f64) -> f64 {
    440.0 * ((note - 69.0) / 12.0).exp2()
}

/// The levels heard below this, in dB, are the noise that was left between notes.
const NOISE: f64 = -48.0;

/// How far below the loudest of the file a note may start, in dB.
const SOFTEST: f64 = 32.0;

/// Where notes start in `x`, in steps of 10 ms: a rise of 15 dB within 30 ms, out of
/// the noise, no two within half a second.
fn starts(levels: &[f64]) -> Vec<usize> {
    let mut sorted = levels.to_vec();
    sorted.sort_by(f64::total_cmp);
    let least = (sorted[(0.995 * (sorted.len() - 1) as f64) as usize] - SOFTEST).max(NOISE);
    let mut starts: Vec<usize> = Vec::new();
    for i in 0..levels.len() {
        let before = levels[i.saturating_sub(3)];
        let first = i < 3;
        if levels[i] > least
            && (first || levels[i] - before > 15.0)
            && starts.last().is_none_or(|last| i - last > 50)
        {
            starts.push(i);
        }
    }
    starts
}

/// The pitch of `audio` in Hz, between `low` and `high`: that whose first harmonics
/// stand out most from what lies between them, 50 ms after it starts.
fn pitch(audio: &Audio, low: f64, high: f64) -> f64 {
    let rate = f64::from(audio.rate);
    let size = (0.4 * rate) as usize;
    let padded = 1 << 18;
    let power = power_spectrum(&audio.samples, (0.08 * rate) as isize, size, padded);
    let most = power.iter().copied().fold(0.0, f64::max);
    let level = |hz: f64| (power[(hz * padded as f64 / rate).round() as usize] + 1e-8 * most).ln();
    let clear = |hz: f64| -> f64 {
        let of = |n: i32| level(f64::from(n) * hz) - level((f64::from(n) - 0.5) * hz);
        (1..=8).map(of).sum()
    };
    let steps = (1200.0 * (high / low).log2()) as i32 / 2;
    let hz = (0..=steps).map(|i| low * (f64::from(2 * i) / 1200.0).exp2());
    hz.max_by(|&a, &b| clear(a).total_cmp(&clear(b)))
        .unwrap_or(low)
}

/// The notes of the scale `audio` that `row` holds: rising by about a semitone each
/// from the key noted.
pub fn cut(audio: &Audio, row: &Row) -> Result<Vec<Cut>> {
    let (_, _, lowest) = noted(row)?;
    let hop = (f64::from(audio.rate) * 0.01) as usize;
    let power = |x: &[f64]| db(x.iter().map(|x| x * x).sum::<f64>() / hop as f64 + 1e-14);
    let levels: Vec<f64> = audio.samples.chunks_exact(hop).map(power).collect();
    let starts = starts(&levels);
    let ends = starts.iter().skip(1).copied().chain([levels.len()]);
    let mut last: Option<f64> = None;
    let mut cuts = Vec::new();
    for (&from, to) in starts.iter().zip(ends) {
        let from = (from * hop).saturating_sub(3 * hop);
        let to = (to * hop).saturating_sub(3 * hop).max(from + 1);
        let note = Audio {
            samples: audio.samples[from..to].to_vec(),
            rate: audio.rate,
        };
        let (low, high) = match last {
            None => (lowest - 1.3, lowest + 1.3),
            Some(last) => (last + 0.2, last + 1.9),
        };
        let heard = 69.0 + 12.0 * (pitch(&note, hz_of(low), hz_of(high)) / 440.0).log2();
        last = Some(heard);
        cuts.push(Cut {
            key: heard.round() as u8,
            audio: note,
        });
    }
    if cuts.is_empty() {
        return Err(Error::new(format!("{}: no notes", row.path)));
    }
    Ok(cuts)
}
