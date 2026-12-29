//! The organ: the ranks of the drawn stops in one additive tone, each
//! pipe speaking as its voice has it, measured data from a data package.
//! Its public types are here, in `stops.rs`, in `swell.rs` and in `data.rs`.

pub(crate) mod data;
mod stops;
pub(crate) mod swell;

// What does the work, private to this module.
mod pipes;
mod ranks;
pub(crate) mod run;
#[cfg(test)]
mod tests;
mod tone;

pub use data::{Credit, OrganStops};
pub use stops::{OrganStop, Registration};
pub use swell::Swell;

pub(crate) use ranks::{key_of, sounds};
pub(crate) use tone::{attack_point, render_note};

use core::ops::RangeInclusive;

use crate::pitch::Key;

/// The organ: a note sounds the stops of its registration, each rank of
/// pipes at its own pitch, in one tone. Needs the organ's stops,
/// published in `chiff-organ` (data CC BY-SA 4.0), in the renderer's
/// [`crate::Data`]; without them every organ sound is
/// [`crate::Error::MissingData`]; with them an empty registration is
/// [`crate::Error::InvalidRegistration`], then a chord or hit (not played)
/// is [`crate::Error::Unsupported`]. Plays a pitch from 1 Hz while the first
/// partial of a drawn rank lies below half the sample rate, a pitch whose
/// key lies outside its compass, [`Organ::COMPASS`], with the data of the
/// edge key; the ranks break back an octave where their pipes would grow
/// too small, and a rank whose partials all lie from half the rate drops
/// out while the others sound. The key a note is played on
/// ([`crate::Note::key`], unstable) decides its compass's edges, its
/// ranks' break-back and its reeds' levels; everything else follows its
/// pitch. A note is held for its length, its pipes closing over 80 ms
/// after; a run joins its notes by the touch.
///
/// Fields may be added; each will be a small `Copy` value, so `Organ`
/// stays `Copy`, `Eq` and `Hash`.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Organ {
    /// The stops drawn; by default [`Registration::LIGHT`]. An empty
    /// registration is [`crate::Error::InvalidRegistration`].
    pub registration: Registration,
    /// How a run joins its notes; a note alone is held for its length
    /// whatever the touch. By default [`OrganTouch::Legato`].
    pub touch: OrganTouch,
    /// How far the swell box stands open, every stop within it; by default
    /// [`Swell::OPEN`], as if there were none.
    pub swell: Swell,
}

impl Organ {
    /// The written keys the organ plays, as MIDI note numbers (60 is C4):
    /// F1 to C7. A note's key is the one it is played on
    /// ([`crate::Note::key`]), else the nearest MIDI note to its pitch on
    /// the A4 = 440 Hz scale; a note whose key lies below plays with F1's
    /// data, above with C7's, at its own pitch.
    pub const COMPASS: RangeInclusive<u8> = Key::F1.midi()..=Key::C7.midi();

    pub fn registration(self, registration: Registration) -> Organ {
        Organ {
            registration,
            ..self
        }
    }

    pub fn touch(self, touch: OrganTouch) -> Organ {
        Organ { touch, ..self }
    }

    pub fn swell(self, swell: Swell) -> Organ {
        Organ { swell, ..self }
    }
}

/// How an organ run joins its notes (after Dupré and Marpurg). Either way,
/// a repeated pitch stops before the repeat: half the length of the note
/// before, at most the run's unit of value (its most common note length)
/// and 1 s, the note sounding at least 50 ms.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum OrganTouch {
    /// Each note held into the next of another pitch, sounding on 80 ms
    /// past where it starts, as a pipe speaks on after its key; before a
    /// rest and as the last a note is held for its length. A note
    /// sounds at most 60 s: one of the longest length is not held on.
    #[default]
    Legato,
    /// Each note held for 0.8 of its length, before a rest and as the
    /// last too, at most as long as legato.
    Detached,
    /// Weak beats detached, the other notes legato: a note of a weight
    /// below 0.5 held 82 % of its length on a beat (from 0.3), 65 % on its
    /// first subdivision (from 0.15), 58 % finer, at least 50 ms
    /// (Tontreffer's `OrganTouch.articulated`). In `Style::Melody` and
    /// `Style::Harmony`; a run of it is [`crate::Error::Unsupported`].
    Articulated,
}
