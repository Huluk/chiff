//! Instrument and voice synthesis. In development.

mod chord;
mod error;
#[cfg(test)]
mod fixtures;
mod instrument;
#[allow(dead_code)]
mod math;
#[allow(dead_code)]
mod pitch;
mod plan;
#[allow(dead_code)]
mod random;
mod renderer;
mod signal;
mod sound;
mod synth;
mod time;
mod timeline;

pub use error::{DataSet, Error};
pub use instrument::{
    Capability, Clarinet, ClarinetKind, ClarinetSound, Claves, Credit, Flute, FluteKind,
    FluteSound, Guitar, GuitarAttack, GuitarStrings, Harp, Harpsichord, Instrument, InstrumentKind,
    Metronome, Organ, OrganStop, OrganStops, OrganTouch, Phone, Piano, PlainTone, Registration,
    Singer, Voice, VoiceBlend, VoiceType, Vowel, VowelFormants, VowelSet, revision,
};
pub use plan::{
    Clip, ClipId, Event, Glide, GoesOn, Hand, Lead, NoteEnd, Pitch, Placement, Plan, Session, Skip,
    Style, Track, TrackChord, TrackFade, TrackHit, TrackNote, Tuning, TuningTable, Variation,
    improvise_expression,
};

/// The organ's data types, built by a data package; not for callers.
#[doc(hidden)]
pub mod organ_data {
    pub use crate::instrument::organ::data::{FlueVoice, ReedOnsetRow, ReedVoice};
}
pub use renderer::{Data, MAX_RELEASE, Renderer, Samples};
pub use sound::{
    Accent, Chord, Direction, Hit, Join, Note, Onset, Run, Sound, Spread, Step, StepNote, Strength,
};
pub use time::{Micros, NotFinite};
pub use timeline::{Mixer, Part, Timeline};

/// Hooks for the tuning recipes of `chiff-tune`: each tuned instrument's
/// table of constants, the table it ships and a render taking a table.
///
/// Unstable and outside semver: only with the feature `tuning`, off by
/// default, for the tuning crates of this repository; it may change in any
/// release. Items come with each instrument's recipe.
#[cfg(feature = "tuning")]
pub mod tuning {}

/// The mix of samples `from..to` by the formula of [`Plan`], the reference
/// tests check plans against; only with the feature `testing`, unstable
/// and outside semver.
#[cfg(feature = "testing")]
#[doc(hidden)]
pub use plan::mix::span as __mix_span;

/// The pitch in Hz of the MIDI `note` at A4 = 440 Hz; for tests only.
#[doc(hidden)]
pub fn __hz_of_note(note: f64) -> f64 {
    pitch::hz_of(note)
}
