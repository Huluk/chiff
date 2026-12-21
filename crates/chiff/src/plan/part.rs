//! What a caller plans: parts of events, in textures.

use crate::instrument::Instrument;
use crate::sound::{Accent, Direction, Join, Spread};
use crate::time::Micros;

/// A pitch at level 2.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pitch {
    /// A MIDI key, as the session's tuning tunes it.
    Key(u8),
    /// A key `cents` off equal temperament from A4, whatever the
    /// table: a pitch off the table (a bend, a target between keys). Never
    /// retuned.
    Exact { key: u8, cents: f64 },
}

/// One performer's events on one instrument, in one texture. A part on the
/// organ or the voice is [`crate::Error::Unsupported`] in this version.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub instrument: Instrument,
    pub texture: Texture,
    /// In any order; planned by start, equal starts in their order here.
    pub events: Vec<Event>,
    pub seed: u64,
    pub variation: Variation,
    /// Finite and at most 48 dB.
    pub gain_db: f64,
    /// How fast the part is played against its written times; unused in
    /// this version.
    pub time_scale: f64,
    /// Where the unit of value is counted anew.
    pub sections: Vec<Micros>,
    /// Where the part's fade-out of 2 s starts, if it has one; one before
    /// 0 starts at 0 ([`Part::fade_out_at`]).
    pub fade_out_at: Option<Micros>,
}

impl Part {
    /// `events` of `instrument` in `texture`: of seed 0, the same seed for
    /// every sound ([`Variation::Same`]), at 0 dB, as written (time scale
    /// 1), in one section, without a fade-out.
    pub fn new(instrument: Instrument, texture: Texture, events: Vec<Event>) -> Part {
        Part {
            instrument,
            texture,
            events,
            seed: 0,
            variation: Variation::Same,
            gain_db: 0.0,
            time_scale: 1.0,
            sections: Vec::new(),
            fade_out_at: None,
        }
    }

    pub fn seed(self, seed: u64) -> Part {
        Part { seed, ..self }
    }

    pub fn variation(self, variation: Variation) -> Part {
        Part { variation, ..self }
    }

    /// The part's gain, finite and at most 48 dB
    /// ([`crate::Error::InvalidGain`] with `at: None` otherwise).
    pub fn gain_db(self, gain_db: f64) -> Part {
        Part { gain_db, ..self }
    }

    /// How fast the part is played against its written times, for the
    /// rules that count in written time (1: as written, 0.5: twice as
    /// fast). No texture of this version uses it.
    pub fn time_scale(self, time_scale: f64) -> Part {
        Part { time_scale, ..self }
    }

    /// Where the unit of value is counted anew, as where the metre
    /// changes. No texture of this version uses it.
    pub fn sections(self, starts: Vec<Micros>) -> Part {
        Part {
            sections: starts,
            ..self
        }
    }

    /// From `at` on, the part fades out linearly over 2 s and ends there,
    /// each sound cut at that end ([`crate::PartFade`]); a fade-out before 0
    /// starts at 0.
    pub fn fade_out_at(self, at: Micros) -> Part {
        Part {
            fade_out_at: Some(at),
            ..self
        }
    }
}

/// The rules for when a part's notes start and end.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Texture {
    /// One note or chord on its own: one event (none: silence).
    Alone,
    /// One note after another: repeats, overlaps, joins; on every
    /// instrument but the organ, the voice and percussion in this version
    /// ([`crate::Capability::Line`]).
    Line,
    /// Overlapping notes grouped into chords, a lead over the others. Not
    /// planned by this version ([`crate::Capability::Harmony`]).
    Harmony(Lead),
    /// Chords as strokes: the guitar's strum, the harp's roll; a note is a
    /// stroke of one string.
    Strums,
}

/// Which note of a chord in [`Texture::Harmony`] leads.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Lead {
    /// The highest note of each chord.
    Highest,
    /// The note of each chord on this line (a given pitch line), else the
    /// highest.
    Line(Vec<(Micros, Pitch)>),
    /// None: block chords, every note at the harmony's level.
    None,
}

/// One event of a part.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Note(PartNote),
    Chord(PartChord),
}

/// A note of a part.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct PartNote {
    pub pitch: Pitch,
    /// At least 0.
    pub start: Micros,
    /// How long it is held, as at level 1.
    pub length: Micros,
    /// Finite and at most 48 dB.
    pub gain_db: f64,
    /// Metric weight, 0 to 1.
    pub weight: f64,
    /// How it starts: [`Join::Auto`], or on the flute and the clarinet
    /// an onset of its own ([`Join::Onset`]).
    pub join: Join,
}

impl PartNote {
    /// `pitch` from `start`, held `length`: at 0 dB, of weight 0, joined
    /// as [`Join::Auto`] chooses.
    pub fn new(pitch: Pitch, start: Micros, length: Micros) -> PartNote {
        PartNote {
            pitch,
            start,
            length,
            gain_db: 0.0,
            weight: 0.0,
            join: Join::Auto,
        }
    }

    /// Finite and at most 48 dB.
    pub fn gain_db(self, gain_db: f64) -> PartNote {
        PartNote { gain_db, ..self }
    }

    /// From 0 to 1. No texture of this version uses it.
    pub fn weight(self, weight: f64) -> PartNote {
        PartNote { weight, ..self }
    }

    /// On the flute and the clarinet, [`Join::Onset`] starts the note
    /// with that onset; [`Join::Slur`], and anything but [`Join::Auto`]
    /// elsewhere, is [`crate::Error::Unsupported`] in this version.
    pub fn join(self, join: Join) -> PartNote {
        PartNote { join, ..self }
    }
}

/// A chord of a part: notes at once as one gesture, as level 1's
/// [`crate::Chord`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct PartChord {
    /// None: silence, checked as a chord.
    pub pitches: Vec<Pitch>,
    /// At least 0.
    pub start: Micros,
    /// How long it is held, as at level 1.
    pub length: Micros,
    /// Finite and at most 48 dB.
    pub gain_db: f64,
    /// Metric weight, 0 to 1.
    pub weight: f64,
    pub accent: Option<Accent>,
    pub direction: Direction,
    pub spread: Spread,
}

impl PartChord {
    /// `pitches` from `start`, held `length`: at 0 dB, of weight 0, without
    /// an accent, rising, spread as the instrument plays them.
    pub fn new(pitches: Vec<Pitch>, start: Micros, length: Micros) -> PartChord {
        PartChord {
            pitches,
            start,
            length,
            gain_db: 0.0,
            weight: 0.0,
            accent: None,
            direction: Direction::Rising,
            spread: Spread::Natural,
        }
    }

    /// Finite and at most 48 dB.
    pub fn gain_db(self, gain_db: f64) -> PartChord {
        PartChord { gain_db, ..self }
    }

    /// From 0 to 1. No texture of this version uses it.
    pub fn weight(self, weight: f64) -> PartChord {
        PartChord { weight, ..self }
    }

    pub fn accent(self, accent: Accent) -> PartChord {
        PartChord {
            accent: Some(accent),
            ..self
        }
    }

    pub fn direction(self, direction: Direction) -> PartChord {
        PartChord { direction, ..self }
    }

    pub fn spread(self, spread: Spread) -> PartChord {
        PartChord { spread, ..self }
    }
}

/// Which seed each sound of a part gets.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Variation {
    /// The part's seed for every sound: equal notes are one layer.
    #[default]
    Same,
    /// Each sound its own seed, from the part's seed, its start and its
    /// pitch alone (not its place in `events`): every note differs, and
    /// each is a layer of its own, except on the instruments that ignore the
    /// seed (the plain tone, the harp).
    PerSound,
}
