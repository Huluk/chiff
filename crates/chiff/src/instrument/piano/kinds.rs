//! What sets the kinds of piano apart: their strings, what emphasis changes,
//! the knock of their action and their case. All else, as the hammer's place,
//! the dampers and what the pedal changes, they share.

use crate::instrument::PianoKind;
use crate::synth::body::Burst;
use crate::synth::curve::Curve;
use crate::time::Micros;

use super::case::Case;
use super::tables::{self, Table};
use super::upright;

/// A kind of piano.
#[derive(Clone, Copy)]
pub(super) struct Kind<'a> {
    /// How its partials start and fall, see [`tables`].
    pub(super) level: &'a Table,
    pub(super) fast: &'a Table,
    pub(super) slow: &'a Table,
    pub(super) rest: &'a Table,
    /// What an emphasis of 1 and of -1 add to its partials.
    pub(super) strong: &'a Table,
    pub(super) gentle: &'a Table,
    /// How many times as far as [`Kind::gentle`] and [`Kind::strong`].
    pub(super) farther: f64,
    pub(super) harder: f64,
    pub(super) stiffness: Stiffness,
    /// The knock of key, hammer and action, and how far it lies below the
    /// note in dB: its first 30 ms against the first 0.3 s of the note.
    pub(super) knock: Burst,
    pub(super) knocks: &'static Curve,
    /// How far, from 0 to 1, a hard strike is there at once: see
    /// [`super::body::swell`].
    pub(super) at_once: f64,
    /// How far the hammer's hit lies below the note in dB at an emphasis of 1,
    /// its first 30 ms against the note's first 0.3 s.
    pub(super) hits: &'static Curve,
    /// Its case, if it is heard apart from the soundboard: see
    /// [`super::case`].
    pub(super) case: Option<Case>,
}

/// The inharmonicity of the strings: `treble` at 440 Hz, rising with the
/// pitch to the power `up`, and `bass` at 27.5 Hz, falling with the power
/// `down`.
#[derive(Clone, Copy)]
pub(super) struct Stiffness {
    treble: f64,
    up: f64,
    bass: f64,
    down: f64,
}

impl Stiffness {
    pub(super) fn at(&self, hz: f64) -> f64 {
        self.treble * (hz / 440.0).powf(self.up) + self.bass * (27.5 / hz).powf(self.down)
    }
}

pub(super) fn kind(of: PianoKind) -> &'static Kind<'static> {
    match of {
        PianoKind::Grand => &GRAND,
        PianoKind::Upright => &UPRIGHT,
    }
}

const GRAND: Kind<'static> = Kind {
    level: &tables::LEVEL,
    fast: &tables::FAST,
    slow: &tables::SLOW,
    rest: &tables::REST,
    strong: &tables::STRONG,
    gentle: &tables::GENTLE,
    // A mean over four grands, two of them recorded over a part of their
    // range alone; by ear too small.
    farther: 1.6,
    harder: 1.25,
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
    // After the Steinway B: hardly heard in the bass. The recorded treble
    // knocks nearly as loud as the note; as noise alone, that sounded like a
    // snare drum, as the nearly sinusoidal treble masks little of it. Here it
    // is some 6 to 11 dB quieter than recorded around 1 kHz, and the case
    // makes up what is below 500 Hz. Recorded, it keeps its place below the
    // note at any strength.
    knocks: &[(36, 22.0), (60, 25.0), (72, 26.0), (84, 15.0)],
    at_once: 1.0,
    // Near the four grands' fortissimo.
    hits: &[(36, 12.0), (60, 9.0), (84, 10.0)],
    // From G5 up 1 to 4 dB quieter than the four grands' knock below 500 Hz,
    // by ear rather too quiet than too loud, and falling about as fast as the
    // Steinway B's and the Yamaha's: twice as fast as the upright's.
    case: Some(Case {
        levels: &[(36, 61.5), (60, 41.5), (72, 25.5), (84, 15.5)],
        ring: 0.5,
    }),
};

const UPRIGHT: Kind<'static> = Kind {
    level: &upright::LEVEL,
    fast: &upright::FAST,
    slow: &upright::SLOW,
    rest: &upright::REST,
    strong: &upright::STRONG,
    gentle: &upright::GENTLE,
    farther: 1.0,
    harder: 1.0,
    // Its shorter bass strings are about twice as stiff as the grand's: the
    // medians by region over the three uprights.
    stiffness: Stiffness {
        treble: 8e-4,
        up: 1.6,
        bass: 2.4e-4,
        down: 1.1,
    },
    // Short: what the hammer and the key move in the case rings on by itself.
    knock: Burst {
        lowest: 80.0,
        highest: 600.0,
        fade: Micros(20_000),
    },
    knocks: &[(36, 26.0), (60, 24.0), (84, 21.0)],
    // Recorded, its knock keeps its place below the note at any strength, and
    // from 1 to 3 kHz the first 5 ms lie as far below the note struck hard as
    // struck softly.
    at_once: 0.0,
    hits: &[(36, 22.0), (60, 20.0), (84, 20.0)],
    // The medians over the three uprights' notes from C4 up, below the
    // fundamental; the same however hard the key is struck.
    case: Some(Case {
        levels: &[(36, 21.0), (60, 19.0), (84, 14.0)],
        ring: 1.0,
    }),
};
