//! The recorded notes, and how a note starts, a recorded one or chiff's.

use crate::partials::onset;
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::db;
use chiff_tune::measure::spectrum::power_spectrum;
use chiff_tune::{Error, Result};
use std::path::Path;

/// The pitch of `key` in Hz, at A4 = 440 Hz.
pub fn hz_of(key: u8) -> f64 {
    440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0)
}

/// The key, the layer and the take of `row`, noted `note <key> v<layer>` and,
/// but for the only take, `rr<take>`; none of other files.
pub fn played(row: &Row) -> Result<Option<(u8, u8, u8)>> {
    let words: Vec<&str> = row.note.split(' ').collect();
    let (key, layer, take) = match words[..] {
        ["note", key, layer] => (key, layer, "rr1"),
        ["note", key, layer, take] => (key, layer, take),
        _ => return Ok(None),
    };
    let wrong = |_| Error::new(format!("{}: note {:?}", row.path, row.note));
    let layer = layer.trim_start_matches('v');
    Ok(Some((
        key.parse().map_err(wrong)?,
        layer.parse().map_err(wrong)?,
        take.trim_start_matches("rr").parse().map_err(wrong)?,
    )))
}

/// The recording in `file`, its channels together.
pub fn recorded(file: &Path) -> Result<Audio> {
    let channels = Audio::read_channels(file)?;
    let count = channels.len() as f64;
    let mut whole = channels[0].clone();
    for channel in &channels[1..] {
        for (sum, v) in whole.samples.iter_mut().zip(&channel.samples) {
            *sum += v;
        }
    }
    whole.samples.iter_mut().for_each(|v| *v /= count);
    Ok(whole)
}

/// The levels in dB of `audio` in 24 bands of a third of an octave from 40 Hz up
/// in the 60 ms after its onset, against all of it, none below -50.
pub fn start(audio: &Audio) -> Vec<f64> {
    let rate = f64::from(audio.rate);
    let from = onset(&audio.samples, rate) as isize - (0.02 * rate) as isize;
    let size = (0.08 * rate) as usize;
    let padded = size.next_power_of_two() * 2;
    let powers = power_spectrum(&audio.samples, from, size, padded);
    let bin = |third: i32| {
        let hz = 40.0 * 2f64.powf(f64::from(third) / 3.0);
        (hz * padded as f64 / rate).round() as usize
    };
    let bands = (0..24).map(|b| powers[bin(b)..bin(b + 1)].iter().sum::<f64>());
    let bands: Vec<f64> = bands.collect();
    let whole = db(bands.iter().sum());
    bands.iter().map(|&b| (db(b) - whole).max(-50.0)).collect()
}
