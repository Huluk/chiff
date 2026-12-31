//! What the clarinet's recipe (`tuning/clarinet`) sees of its tables.

use super::kind;
use crate::instrument::{ClarinetKind, ClarinetSound};
use crate::synth::emphasis::Change;

/// What an emphasis of 1 and of -1 add to the partials of `only` alone.
pub fn emphasis(only: ClarinetKind) -> (&'static Change, &'static Change) {
    let kind = kind(ClarinetSound::Only(only));
    (kind.strong, kind.gentle)
}
