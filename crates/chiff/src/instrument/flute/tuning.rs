//! What the flute's recipe (`tuning/flute`) sees of its tables.

use super::kind;
use crate::instrument::FluteKind;
use crate::synth::emphasis::Change;

/// What an emphasis of 1 and of -1 add to the partials of `only` alone.
pub fn emphasis(only: FluteKind) -> (&'static Change, &'static Change) {
    let kind = kind(only);
    (kind.strong, kind.gentle)
}
