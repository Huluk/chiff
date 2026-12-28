//! What `tuning/chords` fits the chords by and `tuning/harpsichord-ornaments` a
//! harpsichordist's ornaments; unstable and outside semver.

pub use crate::arrange::chain::{ByKind, Chain, Choice, KINDS, OfKey, OfMode, Tables, is_used};
pub use crate::arrange::chord_tables::TABLES;
pub use crate::arrange::chords::{chain_by_ear, chords_by};
pub use crate::arrange::galant::closing;
pub use crate::arrange::guess_key::{
    DORIAN_SEVENTH, DORIAN_SIXTH, FIRST_NOTE, NO_SIGNATURE, Sung, key_by, track_key_by,
};
pub use crate::arrange::harmonize::{track_chords_by, tune_of};
pub use crate::arrange::harpsichord::{Odds, WAYS, Written, way};
pub use crate::arrange::ornaments::chosen_by;
pub use crate::arrange::places::{Place, places};
