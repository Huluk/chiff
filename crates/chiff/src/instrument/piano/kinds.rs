//! What sets the kinds of piano apart: their strings and the knock of their
//! action. All else, as the hammer's place, the dampers and what emphasis and
//! the pedal change, they share.

use crate::instrument::PianoKind;
use crate::math;
use crate::synth::body::Burst;
use crate::synth::curve::Curve;
use crate::time::Micros;

use super::tables::{self, Table};
use super::upright;

/// A kind of piano.
pub(super) struct Kind {
    /// How its partials start and fall, see [`tables`].
    pub(super) level: &'static Table,
    pub(super) fast: &'static Table,
    pub(super) slow: &'static Table,
    pub(super) rest: &'static Table,
    pub(super) stiffness: Stiffness,
    /// The knock of key, hammer and action, and how far it lies below the
    /// note in dB: its first 30 ms against the first 0.3 s of the note.
    pub(super) knock: Burst,
    pub(super) knocks: &'static Curve,
}

/// The inharmonicity of the strings: `treble` at 440 Hz, rising with the
/// pitch to the power `up`, and `bass` at 27.5 Hz, falling with the power
/// `down`.
pub(super) struct Stiffness {
    treble: f64,
    up: f64,
    bass: f64,
    down: f64,
}

impl Stiffness {
    pub(super) fn at(&self, hz: f64) -> f64 {
        self.treble * math::pow(hz / 440.0, self.up) + self.bass * math::pow(27.5 / hz, self.down)
    }
}

pub(super) fn kind(of: PianoKind) -> &'static Kind {
    match of {
        PianoKind::Grand => &GRAND,
        PianoKind::Upright => &UPRIGHT,
    }
}

const GRAND: Kind = Kind {
    level: &tables::LEVEL,
    fast: &tables::FAST,
    slow: &tables::SLOW,
    rest: &tables::REST,
    // Fitted to a Steinway D (Jaatinen and Pätynen 2022).
    stiffness: Stiffness {
        treble: 7e-4,
        up: 1.7,
        bass: 2e-4,
        down: 2.0,
    },
    knock: Burst {
        lowest: 120.0,
        highest: 1500.0,
        fade: Micros(60_000),
    },
    // After the Steinway B: hardly heard in the bass. Its treble knocks
    // nearly as loud as the note, which sounded like a snare drum from about
    // E4, as the nearly sinusoidal treble masks little of it. Here it stays
    // as quiet as in the bass or quieter, its peaks about 20 dB below the
    // note's.
    knocks: &[(36, 22.0), (60, 25.0), (84, 27.0)],
};

const UPRIGHT: Kind = Kind {
    level: &upright::LEVEL,
    fast: &upright::FAST,
    slow: &upright::SLOW,
    rest: &upright::REST,
    // Its shorter bass strings are about twice as stiff as the grand's: the
    // medians by region over the three uprights.
    stiffness: Stiffness {
        treble: 8e-4,
        up: 1.6,
        bass: 2.4e-4,
        down: 1.1,
    },
    // Lower and louder than the grand's: below 250 Hz the first 0.1 s of the
    // three uprights' treble lies 14 to 20 dB below the note, that of
    // chiff's grand some 30.
    knock: Burst {
        lowest: 80.0,
        highest: 600.0,
        fade: Micros(80_000),
    },
    knocks: &[(36, 22.0), (60, 20.0), (84, 17.0)],
};
