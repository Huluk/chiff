//! Instrument and voice synthesis: physical and additive models of
//! instruments, rendered note by note. Give a [`Renderer`] an
//! [`Instrument`], a pitch in Hz and a length; it returns the sound as f32
//! samples at note loudness. chiff does no I/O, starts no threads and keeps
//! no global state, and the same input renders the same samples.
//!
//! ```
//! use chiff::{Chord, Harp, Instrument, Micros, Renderer, Sound};
//!
//! let mut renderer = Renderer::new(48_000)?;
//! let chord = Chord::new(
//!     Instrument::Harp(Harp::default()),
//!     vec![220.0, 277.18, 329.63],
//!     Micros::from_millis(2_000),
//! );
//! let sound = renderer.render(&Sound::Chord(chord))?;
//! assert_eq!(sound.sample_rate, 48_000);
//! # Ok::<(), chiff::Error>(())
//! ```
//!
//! - One sound at a time: a [`Sound`] (a [`Note`], [`Chord`] or [`Hit`])
//!   given to [`Renderer::render`].
//! - A melody or another single [`Track`]: [`Session::render`].
//! - Whole tracks: a [`Timeline`] renders [`Track`]s while it plays
//!   ([`Part::track`]) and mixes them block by block, each tuned by a
//!   [`Session`].
//! - Keys as they are played: a [`Live`] instrument renders what its
//!   [`LivePlayer`] sounds next.
//! - The [`Organ`] needs the data of the package `chiff-organ`, passed to
//!   [`Renderer::with_data`].
//!
//! With the feature `arrange`, off by default, the module `arrange` writes notes
//! to play: a left hand under a melody, a fuller right hand, chords for a tune
//! and where ornaments go.
//!
//! The [`Voice`] is **unstable**: its options and its sound may change in
//! any release. Guides are in the
//! [repository](https://github.com/Huluk/chiff/tree/main/doc).

#[cfg(feature = "arrange")]
pub mod arrange;
mod chord;
mod error;
#[cfg(test)]
mod fixtures;
pub mod improvise;
mod instrument;
mod live;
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
    Capability, Cello, CelloTechnique, Clarinet, ClarinetKind, ClarinetSound, Claves, Credit,
    Flute, FluteKind, FluteSound, Guitar, GuitarAttack, GuitarKind, Harp, HarpKind, Harpsichord,
    HarpsichordRegistration, HarpsichordStop, Instrument, InstrumentKind, Metronome, Organ,
    OrganStop, OrganStops, OrganTouch, PalmMute, Phone, Piano, PianoKind, PianoPedal, PlainTone,
    Registration, Singer, Swell, Voice, VoiceBlend, VoiceType, Vowel, VowelFormants, VowelSet,
    revision,
};
pub use live::{Live, LiveEvent, LiveNote, LivePlayer};
pub use plan::{
    Event, Hand, Lead, NoteEnd, OnBeat, Ornament, Pitch, Session, Style, Track, TrackChord,
    TrackHit, TrackNote, Tuning, TuningTable, Variation, play_ornaments, split_hands,
};

/// The organ's data types, built by a data package; not for callers.
#[doc(hidden)]
pub mod organ_data {
    pub use crate::instrument::organ::data::{FlueVoice, ReedOnsetRow, ReedVoice};
    pub use crate::instrument::organ::swell::SwellBox;
}
pub use renderer::{Data, MAX_NOTE, MAX_RELEASE, Renderer, Samples};
pub use sound::{Accent, Chord, Direction, Hit, Join, Note, Onset, Sound, Spread, Strength};
pub use time::{Micros, NotFinite};
pub use timeline::{Loudness, Mixer, Part, Room, RoomKind, Stereo, Timeline};

/// Hooks for the tuning recipes of `chiff-tune`: each tuned instrument's
/// table of constants, the table it ships and a render taking a table.
///
/// Unstable and outside semver: only with the feature `tuning`, off by
/// default, for the tuning crates of this repository; it may change in any
/// release. Items come with each instrument's recipe.
#[cfg(feature = "tuning")]
pub mod tuning {
    /// The cello's wood and strings, and what is chosen by hand.
    pub mod cello {
        pub use crate::instrument::cello::tuning::{chosen, modes, strings};
    }

    /// The cello's strings plucked, and its body tapped by them.
    pub mod pizzicato {
        pub use crate::instrument::cello::pizzicato::tuning::{
            PluckedString, Tap, body, chosen, emphasis, heard, strings, varies,
        };
    }

    /// What the clarinets' emphasis changes.
    pub mod clarinet {
        pub use crate::instrument::clarinet::tuning::emphasis;
    }

    /// The tables of what an emphasis changes on the winds.
    pub mod emphasis {
        pub use crate::synth::emphasis::{Change, HZ, Row};
    }

    /// What the flutes' emphasis changes, and the breath of high notes.
    pub mod flute {
        pub use crate::instrument::flute::tuning::{attack, emphasis, high_breath};
    }

    /// The guitars' strings and bodies, their emphasis, their slurs and the palm on them.
    pub mod guitar {
        pub use crate::instrument::guitar::tuning::{constants, emphasis, palms, slurs};
    }

    /// The strings of the harps, and their release.
    pub mod harp {
        pub use crate::instrument::harp::tuning::{
            PluckedString, chosen, emphasis, heard, partial_of, stopped, strings, varies,
        };
    }

    /// The voices of the organ's flue stops.
    pub mod flues {
        pub use crate::instrument::organ::data::tuning::{Rows, shipped};
    }

    /// The voices of the organ's reeds.
    pub mod reeds {
        pub use crate::instrument::organ::data::tuning::{ReedRows, reed};
    }

    /// What the organ's swell box takes, closed.
    pub mod swell {
        pub use crate::instrument::organ::swell::tuning::{close, shipped, takes};
    }

    /// The pianos' tables.
    pub mod piano {
        pub use crate::instrument::piano::tuning::{
            KEYS, NUMBERS, STRIKE, Table, Tables, halfway, note, tables,
        };
    }

    /// The rooms of a timeline: how each rings, and what comes back of a click.
    pub mod room {
        pub use crate::timeline::room::tuning::{after_a_click, recorded};
    }

    /// The voices' formants and pulse, and the model they are fitted with.
    pub mod voice {
        pub use crate::instrument::voice::tuning::{constants, gain, pulse};
    }
}

/// The plans a [`Timeline`] mixes by, for the tests of this repository's
/// other crates; only with the feature `testing`, unstable and outside
/// semver.
#[cfg(feature = "testing")]
#[doc(hidden)]
pub mod testing {
    use crate::{Error, Renderer, Samples, Session, Track};

    pub use crate::plan::{Clip, ClipId, Placement, Plan, Skip};

    pub fn plan_of(session: &Session, track: &Track) -> Result<Plan, Error> {
        session.plan(track)
    }

    pub fn render_clip(renderer: &mut Renderer, clip: &Clip) -> Result<Samples, Error> {
        renderer.render_clip(clip)
    }
}

/// The pitch in Hz of the MIDI `note` at A4 = 440 Hz; for tests only.
#[doc(hidden)]
pub fn __hz_of_note(note: f64) -> f64 {
    pitch::hz_of(note)
}
