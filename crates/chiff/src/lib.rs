//! Instrument and voice synthesis. In development.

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

pub use error::{DataSet, Error};
pub use instrument::{
    Capability, Clarinet, Claves, Credit, Flute, FluteKind, FluteSound, Guitar, GuitarAttack,
    GuitarStrings, Harp, Harpsichord, Instrument, InstrumentKind, Metronome, Organ, OrganStop,
    OrganStops, OrganTouch, Phone, Piano, PlainTone, Registration, Singer, Voice, VoiceBlend,
    VoicePreview, Vowel, VowelFormants, VowelSet, revision,
};
pub use instrument::voice::probe as voice_probe;
pub use plan::{
    Clip, ClipId, Event, Glide, GoesOn, Hand, Lead, Pitch, Placement, Plan, Session, Skip, Style,
    Track, TrackChord, TrackFade, TrackNote, Tuning, TuningTable, Variation,
};

/// The organ's data types, built by a data package; not for callers.
#[doc(hidden)]
pub mod organ_data {
    pub use crate::instrument::organ::data::{FlueVoice, ReedOnsetRow, ReedVoice};
}
pub use renderer::{Data, Renderer, Samples};
pub use sound::{
    Accent, Chord, Direction, Hit, Join, Note, Onset, Run, Sound, Spread, Step, StepNote, Strength,
};
pub use time::{Micros, NotFinite};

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
