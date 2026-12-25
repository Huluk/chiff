//! The notes of the recordings and chiff's own, measured alike.

use chiff::{Harp, Instrument, Micros, Note, Renderer, Sound};
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::plucked::{self, Plucked};
use chiff_tune::{Error, Result};
use std::path::Path;

/// The rate notes are measured at, about.
const RATE: u32 = 44_100;

/// How long chiff's notes are measured.
const LENGTH: Micros = Micros(8_000_000);

/// The pitch of `key` in Hz, at A4 = 440 Hz.
pub fn hz_of(key: u8) -> f64 {
    440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0)
}

/// `harp`'s note on `key`.
pub fn chiff(harp: &Harp, key: u8) -> Result<Audio> {
    let note = Note::new(Instrument::Harp(harp.clone()), hz_of(key), LENGTH);
    let sound = Renderer::new(48_000)
        .and_then(|mut r| r.render(&Sound::Note(note)))
        .map_err(|e| Error::new(e.to_string()))?;
    let audio = Audio {
        samples: sound.samples.iter().map(|&v| f64::from(v)).collect(),
        rate: sound.sample_rate,
    };
    Ok(audio.halved_to(RATE))
}

/// `harp`'s note on `key`, measured as a recording.
pub fn of_chiff(harp: &Harp, key: u8) -> Result<Plucked> {
    partials(&[chiff(harp, key)?], key, 0)
}

/// The key and the layer of `row`, noted `note <key> v<layer>`; none of other
/// files.
pub fn played(row: &Row) -> Result<Option<(u8, u8)>> {
    let words: Vec<&str> = row.note.split(' ').collect();
    let ["note", key, layer] = words[..] else {
        return Ok(None);
    };
    let wrong = |_| Error::new(format!("{}: note {:?}", row.path, row.note));
    let layer = layer.trim_start_matches('v');
    Ok(Some((
        key.parse().map_err(wrong)?,
        layer.parse().map_err(wrong)?,
    )))
}

/// The channels of the recording in `file`: microphones apart from each other,
/// so their powers are averaged.
pub fn channels(file: &Path) -> Result<Vec<Audio>> {
    let channels = Audio::read_channels(file)?.into_iter();
    Ok(channels.map(|c| c.halved_to(RATE)).collect())
}

/// The partials of the note on `key` in `channels`.
pub fn partials(channels: &[Audio], key: u8, layer: u8) -> Result<Plucked> {
    let mut note = plucked::measure(channels, hz_of(key))?;
    note.key = key;
    note.layer = layer;
    Ok(note)
}
