//! What `tuning/chords` fits the chords by; unstable and outside semver.

pub use crate::arrange::chain::{ByKind, Chain, Choice, KINDS, OfKey, OfMode, Tables, is_used};
pub use crate::arrange::chord_tables::TABLES;
pub use crate::arrange::chords::{chain_by_ear, chords_by};
pub use crate::arrange::guess_key::{
    DORIAN_SEVENTH, DORIAN_SIXTH, FIRST_NOTE, NO_SIGNATURE, Sung, guess_key_by, key_by,
};
pub use crate::arrange::harmonize::{harmonize_by, tune_of};
pub use crate::arrange::places::{Place, places};
