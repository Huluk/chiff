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

/// `harp`'s note on `key`, measured as a recording.
pub fn of_chiff(harp: &Harp, key: u8) -> Result<Plucked> {
    let note = Note::new(Instrument::Harp(harp.clone()), hz_of(key), LENGTH);
    let sound = Renderer::new(48_000)
        .and_then(|mut r| r.render(&Sound::Note(note)))
        .map_err(|e| Error::new(e.to_string()))?;
    let audio = Audio {
        samples: sound.samples.iter().map(|&v| f64::from(v)).collect(),
        rate: sound.sample_rate,
    };
    let mut found = plucked::measure(&[audio.halved_to(RATE)], hz_of(key))?;
    found.key = key;
    Ok(found)
}

/// The note in `file`, noted `note <key> v<layer>`; none of other files. Its
/// channels are microphones apart from each other, so their powers are
/// averaged.
pub fn of_row(file: &Path, row: &Row) -> Result<Option<Plucked>> {
    let words: Vec<&str> = row.note.split(' ').collect();
    let ["note", key, layer] = words[..] else {
        return Ok(None);
    };
    let wrong = |_| Error::new(format!("{}: note {:?}", row.path, row.note));
    let key: u8 = key.parse().map_err(wrong)?;
    let layer: u8 = layer.trim_start_matches('v').parse().map_err(wrong)?;
    let channels: Vec<Audio> = Audio::read_channels(file)?
        .into_iter()
        .map(|c| c.halved_to(RATE))
        .collect();
    let mut note = plucked::measure(&channels, hz_of(key))?;
    note.key = key;
    note.layer = layer;
    Ok(Some(note))
}
