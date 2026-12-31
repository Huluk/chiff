//! Scales: the notes of an instrument recorded one after another in one file,
//! its manifest row naming their dynamic and keys.

use super::audio::Audio;
use super::held::{self, Held};
use crate::manifest::Row;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// A note of a scale.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Played {
    /// Its MIDI key, as it sounds.
    pub key: u8,
    /// What was measured on it.
    pub held: Held,
}

/// The Hz of MIDI `key`.
pub fn hz_of(key: u8) -> f64 {
    440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0)
}

/// The median, of an even count the mean of the two middle ones.
pub fn middle(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let n = values.len();
    (n > 0).then(|| (values[(n - 1) / 2] + values[n / 2]) / 2.0)
}

/// The keys of a scale noted `<dynamic> <lowest key>-<highest key>`, with
/// another `,<from>-<to>` where it goes back, as to a key played twice.
fn keys(row: &Row) -> Option<Vec<u8>> {
    let mut keys = Vec::new();
    for part in row.note.split(' ').nth(1)?.split(',') {
        let (low, high) = part.split_once('-')?;
        keys.extend(low.parse::<u8>().ok()?..=high.parse::<u8>().ok()?);
    }
    Some(keys)
}

/// The notes of `row`'s scale at `file`, measured.
pub fn scale(file: &Path, row: &Row) -> Result<Vec<Played>> {
    let Some(keys) = keys(row) else {
        return Err(Error::new(format!("{}: no keys in its note", row.path)));
    };
    let notes = held::split(&Audio::read_aiff(file)?);
    if notes.len() != keys.len() {
        return Err(Error::new(format!(
            "{}: {} notes, not keys {keys:?}",
            row.path,
            notes.len()
        )));
    }
    keys.iter()
        .zip(&notes)
        .map(|(&key, note)| {
            let held = held::measure(note, hz_of(key))?;
            Ok(Played { key, held })
        })
        .collect::<Result<_>>()
}
