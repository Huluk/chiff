//! The sound requested through an interface, read from JSON in the shape
//! doc/dev/json.md gives; keep the two in step (a test reads the
//! examples there).
//!
//! The JSON follows the Rust types of `chiff` in serde's externally
//! tagged representation, every name in snake_case: `{"note": {..}}`,
//! unit variants as strings, lengths and offsets in whole microseconds.
//! Fields a constructor takes are required; fields a setter sets may be
//! left out and take the setter's default. Unknown fields are refused.

use std::fmt;

use chiff::{Instrument, Sound};
use serde::{Deserialize, Deserializer};

use arrange::HandFailure;
use instrument::{InstrumentJson, PhoneJson};
use sound::{
    AccentJson, DirectionJson, JoinJson, OnBeatJson, PedalJson, SoundJson, SpreadJson, StrengthJson,
};

pub(crate) mod arrange;
mod instrument;
mod sound;
#[cfg(test)]
mod tests;
pub(crate) mod track;

/// A sound to render; with `start_only`, a note of which only the start
/// is rendered.
#[derive(Debug)]
pub struct Request {
    pub sound: Sound,
    pub(crate) start_only: bool,
}

/// Why a request could not be read: JSON not of its shape, a key
/// outside 0..=127, or a hand
/// that cannot be written.
#[derive(Debug)]
pub(crate) enum ReadError {
    Json(serde_json::Error),
    Key { key: i64, at: Option<usize> },
    Hand(HandFailure),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::Json(error) => error.fmt(f),
            ReadError::Key { key, at: None } => {
                write!(f, "key {key} outside 0..=127 or not tuned")
            }
            ReadError::Key { key, at: Some(at) } => {
                write!(f, "key {key} outside 0..=127 or not tuned at {at}")
            }
            ReadError::Hand(error) => error.fmt(f),
        }
    }
}

/// Reads a sound from its JSON request.
pub(crate) fn parse(json: &str) -> Result<Request, ReadError> {
    let sound = serde_json::from_str::<SoundJson>(json).map_err(ReadError::Json)?;
    let start_only = matches!(&sound, SoundJson::Note(note) if note.start_only);
    Ok(Request {
        sound: sound.try_into()?,
        start_only,
    })
}

/// Reads an instrument alone.
pub(crate) fn instrument(json: serde_json::Value) -> Result<Instrument, serde_json::Error> {
    serde_json::from_value::<InstrumentJson>(json).map(Instrument::from)
}

fn narrow(key: Option<i64>, at: Option<usize>) -> Result<Option<u8>, ReadError> {
    key.map(|key| {
        u8::try_from(key)
            .ok()
            .filter(|key| *key <= 127)
            .ok_or(ReadError::Key { key, at })
    })
    .transpose()
}

/// How far a swell box is open where nothing is said, in per cent.
fn open() -> u8 {
    chiff::Swell::OPEN.open()
}

/// Reads a field that may be left out, taking the Rust default, but is
/// refused as `null`: the field has no "none".
fn given<'de, D: Deserializer<'de>, T: Deserialize<'de>>(field: D) -> Result<Option<T>, D::Error> {
    T::deserialize(field).map(Some)
}
