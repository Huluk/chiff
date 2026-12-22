//! What a caller plans: tracks of events, in styles.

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

/// One performer's events on one instrument, in one style. A track on the
/// voice is [`crate::Error::Unsupported`] in this version.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub instrument: Instrument,
    pub style: Style,
    /// In any order; planned by start, equal starts in their order here.
    pub events: Vec<Event>,
    pub seed: u64,
    pub variation: Variation,
    /// Finite and at most 48 dB.
    pub gain_db: f64,
    /// How many times faster than written the track is played, for the
    /// rules that count in written time (Tontreffer's `tempoFactor`; 1: as
    /// written, 2: twice as fast); used by [`Style::Part`] alone.
    pub tempo_factor: f64,
    /// Where the unit of value is counted anew.
    pub sections: Vec<Micros>,
    /// Where the track's fade-out of 2 s starts, if it has one; one before
    /// 0 starts at 0 ([`Track::fade_out_at`]).
    pub fade_out_at: Option<Micros>,
}

impl Track {
    /// `events` of `instrument` in `style`: of seed 0, the same seed for
    /// every sound ([`Variation::Same`]), at 0 dB, as written (tempo factor
    /// 1), in one section, without a fade-out.
    pub fn new(instrument: Instrument, style: Style, events: Vec<Event>) -> Track {
        Track {
            instrument,
            style,
            events,
            seed: 0,
            variation: Variation::Same,
            gain_db: 0.0,
            tempo_factor: 1.0,
            sections: Vec::new(),
            fade_out_at: None,
        }
    }

    pub fn seed(self, seed: u64) -> Track {
        Track { seed, ..self }
    }

    pub fn variation(self, variation: Variation) -> Track {
        Track { variation, ..self }
    }

    /// The track's gain, finite and at most 48 dB
    /// ([`crate::Error::InvalidGain`] with `at: None` otherwise).
    pub fn gain_db(self, gain_db: f64) -> Track {
        Track { gain_db, ..self }
    }

    /// How many times faster than written the track is played, for the
    /// rules that count in written time (Tontreffer's `tempoFactor`; 1: as
    /// written, 2: twice as fast): in [`Style::Part`], its gaps and chord
    /// window are divided by it and rounded to the µs, as the app does, its
    /// slur limit and release are not. Finite and above 0 there
    /// ([`crate::Error::InvalidTempoFactor`] otherwise).
    pub fn tempo_factor(self, tempo_factor: f64) -> Track {
        Track {
            tempo_factor,
            ..self
        }
    }

    /// Where the unit of value is counted anew, as where the metre
    /// changes. No style of this version uses it.
    pub fn sections(self, starts: Vec<Micros>) -> Track {
        Track {
            sections: starts,
            ..self
        }
    }

    /// From `at` on, the track fades out linearly over 2 s and ends there,
    /// each sound cut at that end ([`crate::TrackFade`]); a fade-out before 0
    /// starts at 0.
    pub fn fade_out_at(self, at: Micros) -> Track {
        Track {
            fade_out_at: Some(at),
            ..self
        }
    }
}

/// The rules for when a track's notes start and end.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Style {
    /// One note or chord on its own: one event (none: silence).
    Single,
    /// One note after another: repeats, overlaps, joins; on every
    /// instrument but the voice and percussion in this version
    /// ([`crate::Capability::Melody`]). A note's [`TrackNote::weight`]
    /// accents it as Tontreffer's `accentGain` does: +2 dB at 1, 0 dB at
    /// 0.3 (a beat), −1.5 dB at 0.15, down to −2 dB, by its log between;
    /// on the harpsichord by time: a downbeat late, weak beats held
    /// short (see `doc/planner.md`); none on the organ. A note without a
    /// weight is not accented.
    Melody,
    /// One line of notes as written, a part of a song (Tontreffer's
    /// `TrackRequest` of one line), on the flute and the clarinet in this
    /// version ([`crate::Capability::Part`]): a note sounds its release
    /// (50 ms) past its end, up to the next start, there fading out over
    /// the time to it, at least 10 ms; it is slurred as in a melody also
    /// across a gap of up to 15 ms, and follows the one before closely
    /// across a rest under 250 ms. Notes may overlap; one starting within
    /// 30 ms of the one before is an [`crate::Error::InvalidEvent`] (a
    /// chord, `Style::Harmony`'s). The gaps and that window count in
    /// written time ([`Track::tempo_factor`]); weights accent as in a
    /// melody (see `doc/planner.md`).
    Part,
    /// Overlapping notes grouped into chords, a lead over the others. Not
    /// planned by this version ([`crate::Capability::Harmony`]).
    Harmony(Lead),
    /// Chords as strokes: the guitar's strum, the harp's roll; a note is a
    /// stroke of one string.
    Strums,
}

/// Which note of a chord in [`Style::Harmony`] leads.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Lead {
    /// The highest note of each chord.
    Highest,
    /// The note of each chord on this given melody, else the
    /// highest.
    Given(Vec<(Micros, Pitch)>),
    /// None: block chords, every note at the harmony's level.
    None,
}

/// One event of a track.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Note(TrackNote),
    Chord(TrackChord),
}

/// A note of a track.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct TrackNote {
    pub pitch: Pitch,
    /// At least 0.
    pub start: Micros,
    /// How long it is held, as at level 1.
    pub length: Micros,
    /// Finite and at most 48 dB.
    pub gain_db: f64,
    /// Metric weight, 0 to 1; none: not accented.
    pub weight: Option<f64>,
    /// How it starts: [`Join::Auto`], or on the flute and the clarinet
    /// an onset of its own ([`Join::Onset`]).
    pub join: Join,
}

impl TrackNote {
    /// `pitch` from `start`, held `length`: at 0 dB, without a weight (not
    /// accented), joined as [`Join::Auto`] chooses.
    pub fn new(pitch: Pitch, start: Micros, length: Micros) -> TrackNote {
        TrackNote {
            pitch,
            start,
            length,
            gain_db: 0.0,
            weight: None,
            join: Join::Auto,
        }
    }

    /// Finite and at most 48 dB.
    pub fn gain_db(self, gain_db: f64) -> TrackNote {
        TrackNote { gain_db, ..self }
    }

    /// From 0 to 1: in a melody or a part, its accent (0.3, a beat:
    /// none), see [`Style::Melody`]; other styles ignore it.
    pub fn weight(self, weight: f64) -> TrackNote {
        TrackNote {
            weight: Some(weight),
            ..self
        }
    }

    /// On the flute and the clarinet, [`Join::Onset`] starts the note
    /// with that onset; [`Join::Slur`], and anything but [`Join::Auto`]
    /// elsewhere, is [`crate::Error::Unsupported`] in this version.
    pub fn join(self, join: Join) -> TrackNote {
        TrackNote { join, ..self }
    }
}

/// A chord of a track: notes at once as one gesture, as level 1's
/// [`crate::Chord`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct TrackChord {
    /// None: silence, checked as a chord.
    pub pitches: Vec<Pitch>,
    /// At least 0.
    pub start: Micros,
    /// How long it is held, as at level 1.
    pub length: Micros,
    /// Finite and at most 48 dB.
    pub gain_db: f64,
    /// Metric weight, 0 to 1; none: not accented.
    pub weight: Option<f64>,
    pub accent: Option<Accent>,
    pub direction: Direction,
    pub spread: Spread,
}

impl TrackChord {
    /// `pitches` from `start`, held `length`: at 0 dB, without a weight or
    /// an accent, rising, spread as the instrument plays them.
    pub fn new(pitches: Vec<Pitch>, start: Micros, length: Micros) -> TrackChord {
        TrackChord {
            pitches,
            start,
            length,
            gain_db: 0.0,
            weight: None,
            accent: None,
            direction: Direction::Rising,
            spread: Spread::Natural,
        }
    }

    /// Finite and at most 48 dB.
    pub fn gain_db(self, gain_db: f64) -> TrackChord {
        TrackChord { gain_db, ..self }
    }

    /// From 0 to 1. No style of this version uses it.
    pub fn weight(self, weight: f64) -> TrackChord {
        TrackChord {
            weight: Some(weight),
            ..self
        }
    }

    pub fn accent(self, accent: Accent) -> TrackChord {
        TrackChord {
            accent: Some(accent),
            ..self
        }
    }

    pub fn direction(self, direction: Direction) -> TrackChord {
        TrackChord { direction, ..self }
    }

    pub fn spread(self, spread: Spread) -> TrackChord {
        TrackChord { spread, ..self }
    }
}

/// Which seed each sound of a track gets.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Variation {
    /// The track's seed for every sound: equal notes are one clip.
    #[default]
    Same,
    /// Each sound its own seed, from the track's seed, its start and its
    /// pitch alone (not its place in `events`): every note differs, and
    /// each is a clip of its own, except on the instruments that ignore the
    /// seed (the plain tone, the harp).
    PerSound,
}
