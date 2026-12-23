//! What a caller plans: tracks of events, in styles.

use crate::instrument::{Instrument, Phone};
use crate::sound::{Accent, Direction, Join, Spread, Strength};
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

/// One performer's events on one instrument, in one style. A voice is one
/// singer: it takes [`Style::Single`] and [`Style::Melody`], notes only,
/// and a choir is a track for each.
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
    /// written, 2: twice as fast); used by [`Style::Harmony`] alone.
    pub tempo_factor: f64,
    /// Where the unit of value is counted anew.
    pub sections: Vec<Micros>,
    /// Where the track's fade-out of 2 s starts, if it has one; one before
    /// 0 starts at 0 ([`Track::fade_out_at`]).
    pub fade_out_at: Option<Micros>,
    /// How its notes end where they are let go.
    pub note_end: NoteEnd,
    /// What its player adds to the notes, on the piano.
    pub expression: Expression,
    /// Whether its player pedals, on the piano.
    pub pedal: Pedal,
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
            note_end: NoteEnd::Fade,
            expression: Expression::Plain,
            pedal: Pedal::None,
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

    /// How many times faster than written the track is played
    /// (Tontreffer's `tempoFactor`; 1: as written, 2: twice as fast): in
    /// [`Style::Harmony`], its chord window and a line's gaps are written
    /// times divided by it, rounded to the µs; its releases and slur limit
    /// are not. Finite and above 0 there ([`crate::Error::InvalidTempoFactor`]
    /// otherwise).
    pub fn tempo_factor(self, tempo_factor: f64) -> Track {
        Track {
            tempo_factor,
            ..self
        }
    }

    /// Where the unit of value is counted anew, as where the metre
    /// changes: in [`Style::Harmony`] and [`Style::Melody`] on the organ,
    /// where a note stops before a repeat of its pitch.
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

    /// How its notes end: in a fade, or as the instrument lets them go.
    pub fn note_end(self, note_end: NoteEnd) -> Track {
        Track { note_end, ..self }
    }

    /// How its player shapes the notes: plain, or with an expression made
    /// up from them.
    pub fn expression(self, expression: Expression) -> Track {
        Track { expression, ..self }
    }

    /// Whether its player pedals.
    pub fn pedal(self, pedal: Pedal) -> Track {
        Track { pedal, ..self }
    }
}

/// What the player of a track adds to its notes, in [`Style::Melody`] and
/// [`Style::Harmony`] on the piano; elsewhere ignored.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Expression {
    /// Nothing: each note at the level its style gives it, struck equally
    /// hard.
    #[default]
    Plain,
    /// An expression made up from the notes alone. Phrases are found from
    /// rests, long notes and leaps; each grows to a peak and falls away, one
    /// that repeats the one before is an echo; high and long notes of the
    /// melody stand out, the lower hand stays under it, notes under a melody
    /// note sound up to 25 ms after it. Each note is struck as hard as its
    /// level, the event's gain included, asks for: quiet notes are mellow,
    /// loud ones bright. No note starts early, and the beat stays where it is.
    /// The same track and seed give the same expression. See
    /// `doc/planner.md`.
    Improvised,
}

/// The sustain pedal of a track, in [`Style::Melody`] and
/// [`Style::Harmony`] on the piano; elsewhere ignored.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Pedal {
    /// None: a note ends as its key goes up.
    #[default]
    None,
    /// Pressed and changed as the notes ask for: chords and broken chords
    /// ring together, until a note a step away, a new bass or 4 s; written
    /// rests of 250 ms or more stay silent. It holds the strings that were
    /// struck; the others do not ring along.
    Improvised,
}

/// How the notes of a track end where they are let go.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum NoteEnd {
    /// In a plain fade, the same on every instrument.
    #[default]
    Fade,
    /// As the instrument ends them, where it has a release
    /// ([`crate::Capability::Release`]; for now the harpsichord and the piano), elsewhere
    /// as [`NoteEnd::Fade`]. The note sounds unfaded up to where it is let
    /// go, and a second placement ([`crate::Placement::release`]) of a clip
    /// of its own ([`crate::Sound::Release`], a chord's all its notes')
    /// follows on the next sample.
    /// It is let go at its written end, earlier before a repeat or where
    /// its weight holds it short, never later: it does not ring on into the
    /// next note. A new stroke on the same key always ends the sound before
    /// it; a note without 10 ms between the two keeps its fade, as do one
    /// held over 59.92 s and one sounding to the end of the track's
    /// fade-out. The plan may sound up to
    /// [`crate::MAX_RELEASE`] past the last note let go.
    Release,
}

/// The rules for when a track's notes start and end.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Style {
    /// One note or chord on its own: one event (none: silence). A chord is
    /// as loud as one note on an instrument with [`crate::Capability::Chord`];
    /// elsewhere each of its notes is as loud as alone.
    Single,
    /// One note after another: repeats, overlaps, joins; on every
    /// instrument but percussion in this version
    /// ([`crate::Capability::Melody`]). The voice sings it as legato lines,
    /// each a clip of its own, up to a rest, a repeat of the pitch or a note
    /// started anew (`Join::Onset(Onset::Natural)`), and reads no weight. A note's [`TrackNote::weight`]
    /// accents it as Tontreffer's `accentGain` does: +2 dB at 1, 0 dB at
    /// 0.3 (a beat), −1.5 dB at 0.15, down to −2 dB, by its log between;
    /// on the harpsichord and the organ by time: a downbeat late, weak
    /// beats held short, on the organ only with
    /// [`crate::OrganTouch::Articulated`] (see `doc/planner.md`). A note
    /// without a weight is not accented.
    Melody,
    /// Notes as written, several at once where they overlap, a part or the
    /// chords of a song (Tontreffer's `TrackRequest`), on every instrument
    /// that plays a melody ([`crate::Capability::Harmony`]). Notes
    /// starting within 30 ms of the one before, up to 150 ms after the
    /// first, are a chord (in written time, [`Track::tempo_factor`]); its lead
    /// plays as a note alone, the others under it; each hand
    /// ([`TrackNote::hand`]) is levelled apart. A note sounds its release
    /// past its end, on an instrument of one note at a time up to the next
    /// start; on the organ a note the next chord shares is held through
    /// it. A chord event is its notes, each on its own; one with an accent,
    /// a falling direction or offsets is [`crate::Error::Unsupported`].
    /// See `doc/planner.md`.
    Harmony(Lead),
    /// Chords as strokes: the guitar's strum, the harp's roll; a note is a
    /// stroke of one string.
    Strums,
    /// Hits of the percussion ([`crate::Capability::Hit`]), each
    /// ([`TrackHit`]) sounding whole, over the next where they overlap;
    /// only the track's fade-out cuts one short.
    Hits,
}

/// Which note of a chord in [`Style::Harmony`] leads: plays as a note
/// alone, the others of the chord under it.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Lead {
    /// The highest note of each chord.
    Highest,
    /// The highest note of each chord on this given melody, a note of its
    /// written key starting within 30 ms of it (in written time), else the
    /// highest.
    Given(Vec<(Micros, Pitch)>),
    /// None: block chords, every note at the harmony's level.
    None,
}

/// Which hand of a keyboard player a note of [`Style::Harmony`] is
/// played by: each hand's chords are levelled apart, so that a melody
/// keeps its level over a chord of the other; a pitch both strike at once
/// sounds once. Other styles ignore it.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Hand {
    /// The hand of the lead.
    #[default]
    Upper,
    /// Under it: its notes but those of a given lead are chord tones.
    Lower,
}

/// One event of a track.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Note(TrackNote),
    Chord(TrackChord),
    /// Of [`Style::Hits`], which takes no other.
    Hit(TrackHit),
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
    /// an onset of its own ([`Join::Onset`]), on the voice
    /// [`crate::Onset::Natural`], a new line.
    pub join: Join,
    /// What a voice sings on it; `None`: the voice's own phone. On any
    /// other instrument, and in a melody a hum by a voice that sings a vowel
    /// or the other way round, [`crate::Error::Unsupported`]. **Unstable**,
    /// as the voice.
    pub phone: Option<Phone>,
    /// The hand playing it, in [`Style::Harmony`].
    pub hand: Hand,
    /// How strongly it is played, heard in its timbre alone, from −1 to 1,
    /// 0 as it is ([`crate::Note::emphasis`]); apart from its gain and its
    /// weight, which change its level or its time.
    pub emphasis: f64,
}

impl TrackNote {
    /// `pitch` from `start`, held `length`: at 0 dB, without a weight (not
    /// accented), joined as [`Join::Auto`] chooses, by the upper hand.
    pub fn new(pitch: Pitch, start: Micros, length: Micros) -> TrackNote {
        TrackNote {
            pitch,
            start,
            length,
            gain_db: 0.0,
            weight: None,
            join: Join::Auto,
            phone: None,
            hand: Hand::Upper,
            emphasis: 0.0,
        }
    }

    /// Finite and at most 48 dB.
    pub fn gain_db(self, gain_db: f64) -> TrackNote {
        TrackNote { gain_db, ..self }
    }

    /// From 0 to 1: in a melody or a harmony, its accent (0.3, a beat:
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

    /// What a voice sings on it, e.g. a [`crate::Vowel`].
    pub fn phone(self, phone: impl Into<Phone>) -> TrackNote {
        TrackNote {
            phone: Some(phone.into()),
            ..self
        }
    }

    /// The hand playing it in [`Style::Harmony`].
    pub fn hand(self, hand: Hand) -> TrackNote {
        TrackNote { hand, ..self }
    }

    /// From −1 to 1, [`TrackNote::emphasis`]. Each value of a pitch is a
    /// clip of its own: a caller deriving it from the music keeps the
    /// clips few by using a few steps.
    pub fn emphasis(self, emphasis: f64) -> TrackNote {
        TrackNote { emphasis, ..self }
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
    /// The emphasis of each of its notes, one per pitch in their order, or
    /// none: 0 for every note ([`crate::Chord::emphasis`]).
    pub emphasis: Vec<f64>,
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
            emphasis: Vec::new(),
        }
    }

    /// Finite and at most 48 dB.
    pub fn gain_db(self, gain_db: f64) -> TrackChord {
        TrackChord { gain_db, ..self }
    }

    /// From 0 to 1: in [`Style::Harmony`], the weight of each of its
    /// notes; other styles ignore it.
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

    /// One per pitch, or none, [`TrackChord::emphasis`].
    pub fn emphasis(self, emphasis: Vec<f64>) -> TrackChord {
        TrackChord { emphasis, ..self }
    }
}

/// A hit of a track, as level 1's [`crate::Hit`]: at hit loudness, as long
/// as the instrument's hit.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct TrackHit {
    /// At least 0.
    pub start: Micros,
    pub strength: Strength,
    /// Finite and at most 48 dB.
    pub gain_db: f64,
}

impl TrackHit {
    /// A plain hit at `start`, at 0 dB.
    pub fn new(start: Micros) -> TrackHit {
        TrackHit {
            start,
            strength: Strength::Plain,
            gain_db: 0.0,
        }
    }

    pub fn strength(self, strength: Strength) -> TrackHit {
        TrackHit { strength, ..self }
    }

    /// Finite and at most 48 dB.
    pub fn gain_db(self, gain_db: f64) -> TrackHit {
        TrackHit { gain_db, ..self }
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
    /// seed (the plain tone, the harp, the metronome).
    PerSound,
}
