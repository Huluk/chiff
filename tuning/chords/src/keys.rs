//! How often the key found for a tune is that written, without its signature and
//! with it. Dorian and what is done with a signature stand by hand.

use std::collections::BTreeMap;

use chiff::arrange::tuning::{
    DORIAN_SEVENTH, DORIAN_SIXTH, FIRST_NOTE, NO_SIGNATURE, TABLES, key_by,
};
use chiff::arrange::{Key, Mode};
use chiff_tune::{Error, Result};

use crate::songs::Song;

/// The numbers set by hand in `guess_key.rs`, by their names in `inputs.toml`.
pub const BY_HAND: [(&str, f64); 4] = [
    ("dorian_sixth", DORIAN_SIXTH),
    ("dorian_seventh", DORIAN_SEVENTH),
    ("no_signature", NO_SIGNATURE),
    ("first_note", FIRST_NOTE),
];

#[derive(Default)]
struct Count {
    songs: usize,
    /// Whose key is found, without a signature and with theirs.
    found: usize,
    signed: usize,
    /// Found in Dorian.
    dorian: usize,
    /// Moved to C major or its relatives: whose signature of none is passed over,
    /// and that of the songs moved a tone up, which is wrong.
    doubted: usize,
    caught: usize,
}

/// Prints the counts of `songs` by the mode written.
pub fn tell(songs: &[Song]) -> Result<()> {
    let mut counts: BTreeMap<&str, Count> = BTreeMap::new();
    for song in songs {
        let find = |up: u8, signature: Option<i8>| {
            let mut tune = song.tune.clone();
            for note in &mut tune.notes {
                note.key = note.key % 12 + up;
            }
            tune.signature = signature;
            let refused = |e| Error::new(format!("a song of {}: {e}", song.composer));
            let key = key_by(&TABLES, &tune, FIRST_NOTE).map_err(refused)?;
            key.ok_or_else(|| Error::new(format!("a song of {}: no notes", song.composer)))
        };
        let mode = match song.key.mode {
            Mode::Major => "major",
            Mode::Minor => "minor",
            Mode::Dorian => "Dorian",
            _ => "Mixolydian",
        };
        let signature = song.signature();
        let to_c = (12 - (i32::from(signature) * 7).rem_euclid(12)) as u8 % 12;
        let white = Key::new(0, Mode::Major).scale();
        let is_white = |key: Key| key.scale() == white;
        let found = find(0, None)?;
        let count = counts.entry(mode).or_default();
        count.songs += 1;
        count.found += usize::from(found == song.key);
        count.signed += usize::from(find(0, Some(signature))? == song.key);
        count.dorian += usize::from(found.mode == Mode::Dorian);
        count.doubted += usize::from(!is_white(find(to_c, Some(0))?));
        count.caught += usize::from(!is_white(find(to_c + 2, Some(0))?));
    }
    for (mode, count) in counts {
        println!(
            "  {mode}: {} songs, key {}, with the signature {}, found in Dorian {}; \
             a signature of none passed over where right {}, where a tone off {}",
            count.songs, count.found, count.signed, count.dorian, count.doubted, count.caught,
        );
    }
    Ok(())
}

/// Prints how often the key of a song in major or minor is found from its first
/// notes alone, with the lean to the first one and without it.
pub fn tell_openings(songs: &[Song]) -> Result<()> {
    let songs = || songs.iter().filter(|song| song.is_fitted());
    for notes in 1..=6 {
        let right = |first_note: f64| {
            let mut right = 0;
            for song in songs() {
                let mut tune = song.tune.clone();
                tune.notes.truncate(notes);
                let refused = |e| Error::new(format!("a song of {}: {e}", song.composer));
                let key = key_by(&TABLES, &tune, first_note).map_err(refused)?;
                right += usize::from(key == Some(song.key));
            }
            Ok::<usize, Error>(right)
        };
        println!(
            "  the first {notes} notes: key {} of {}, without the lean {}",
            right(FIRST_NOTE)?,
            songs().count(),
            right(0.0)?,
        );
    }
    Ok(())
}
