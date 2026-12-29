//! What the clarinet's recipe (`tuning/clarinet`) sees of its tables.

use super::emphasis;
use super::kind;
use crate::instrument::{ClarinetKind, ClarinetSound};

/// The Hz of a [`Row`]'s values.
pub const HZ: [f64; 8] = emphasis::HZ;

/// What an emphasis adds to the partials at each of [`HZ`], in dB.
pub type Row = emphasis::Row;

/// Rows by MIDI note.
pub type Rows = [(i32, Row)];

/// What an emphasis of 1 and of -1 add to the partials of `only` alone.
pub fn emphasis(only: ClarinetKind) -> (&'static Rows, &'static Rows) {
    let kind = kind(ClarinetSound::Only(only));
    (kind.strong, kind.gentle)
}
