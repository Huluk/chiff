//! What a caller plans: tracks of events, in styles.

use crate::instrument::{Instrument, PalmMute, Phone, PianoPedal, Swell};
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
    /// In any order; played by start, equal starts in their order here.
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
    /// How far down the piano's sustaining pedal is from each time on
    /// ([`Track::pedal`]).
    pub pedal: Vec<(Micros, PianoPedal)>,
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
            note_end: NoteEnd::default(),
            pedal: Vec::new(),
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
    /// each sound cut at that end; a fade-out before 0 starts at 0.
    pub fn fade_out_at(self, at: Micros) -> Track {
        Track {
            fade_out_at: Some(at),
            ..self
        }
    }

    /// How its notes end: as the instrument lets them go, after their
    /// length (the default), or in a fade within it.
    pub fn note_end(self, note_end: NoteEnd) -> Track {
        Track { note_end, ..self }
    }

    /// How far down the piano's sustaining pedal is from each time on, up before the
    /// first; elsewhere than on the piano it changes nothing. A note let go while it
    /// is down is held to where it comes up, at most to the next stroke of its
    /// key; one that sounds with it down for at least half its time is played so
    /// ([`crate::Note::pedal`]).
    ///
    /// The times may come in any order; those that are the same count in the order
    /// given, so [`PianoPedal::UP`] and then [`PianoPedal::DOWN`] at one time lets go what
    /// sounds and holds what follows. Left down, the pedal comes up where the last
    /// key does.
    pub fn pedal(self, pedal: Vec<(Micros, PianoPedal)>) -> Track {
        Track { pedal, ..self }
    }
}

/// How the notes of a track end where they are let go.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum NoteEnd {
    /// Within the note's length, in a plain fade over its last 40 to 80 ms:
    /// as Tontreffer ends them, for a caller with no room after the last
    /// note. A harp's string plucked again fades under the new pluck, not
    /// before it.
    Fade,
    /// After it, as the instrument lets them go
    /// ([`crate::Capability::Release`]): the note sounds unfaded up to
    /// where it is let go, and its release follows. On the piano, the harp,
    /// the harpsichord and the guitar that is a sound of its own
    /// ([`crate::Sound::Release`], a chord's all its notes') from the next
    /// sample on; elsewhere the note goes on fading out, where no other of
    /// its line follows on. It is let go at its written end, earlier before a repeat or where
    /// its weight holds it short, never later: it does not ring on into the
    /// next note. Only a harp's strings are let go 17 ms after it, as the
    /// next speak. A new stroke on the same key ends the sound before it, but
    /// on the harpsichord, the piano and the guitar, whose release goes on under
    /// it (a piano's for 80 ms; not a strum's, see [`Style::Strums`]), and on the harp,
    /// where a string plucked again within 50 ms rings on to there and what is
    /// left of its swing sounds on; a note without 10 ms between the two keeps
    /// its fade, but on those, as do one
    /// held over 59.92 s and one sounding to the end of the track's
    /// fade-out. A track may sound up to
    /// [`crate::MAX_RELEASE`] past the last note let go
    /// ([`crate::Part::held`]).
    #[default]
    Release,
}

/// The rules for when a track's notes start and end.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Style {
    /// One note or chord on its own: one event (none: silence). A chord is
    /// as loud as one note on an instrument with [`crate::Capability::Chord`];
    /// elsewhere each of its notes is as loud as alone. A note alone on the
    /// flute or the clarinet starts as a phrase of a [`Style::Melody`]
    /// does: under [`Join::Auto`] tongued where it is short against the
    /// instrument's attack.
    Single,
    /// One note after another: repeats, overlaps, joins; on every
    /// instrument but percussion in this version
    /// ([`crate::Capability::Melody`]). The voice sings it as legato lines,
    /// each a clip of its own, up to a rest, a repeat of the pitch or a note
    /// started anew (`Join::Onset(Onset::Natural)`), and reads no weight. The cello
    /// phrases it by itself. A note's [`TrackNote::weight`]
    /// accents it as Tontreffer's `accentGain` does: +2 dB at 1, 0 dB at
    /// 0.3 (a beat), −1.5 dB at 0.15, down to −2 dB, by its log between;
    /// on the harpsichord and the organ by time (the harpsichord by half as many
    /// dB too): a downbeat late, weak
    /// beats held short, on the organ only with
    /// [`crate::OrganTouch::Articulated`] (see `doc/tracks.md`). A note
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
    /// it. A [`TrackNote::weight`] accents a note as in a melody, but on the
    /// organ no downbeat is late; on the harpsichord what starts together is
    /// late together. A chord event is its notes, each on its own; one with an accent,
    /// a falling direction or offsets is [`crate::Error::Unsupported`].
    /// A track of the bowed cello is one cello, which holds two notes at once, on
    /// neighbouring strings under one bow, the one 6 dB under the lead; chords
    /// of three and four it breaks, from the lower strings to the top two; what it
    /// cannot reach is [`crate::Error::UnreachableChord`].
    /// See `doc/tracks.md`.
    Harmony(Lead),
    /// Chords as strokes: the guitar's strum, the harp's roll; a note is a
    /// stroke of one string. On the guitar a stroke stops only the strings it
    /// strikes, and the others ring to the end of their own stroke; the
    /// harp's strokes add up where they overlap.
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
    /// None: every note as loud as alone, at its own gain, however many
    /// sound with it. For notes that bring their balance with them, as those
    /// of a performance recorded with how hard each key was struck.
    Equal,
}

/// Which hand of a keyboard player a note of [`Style::Harmony`] is
/// played by: each hand's chords are levelled apart, so that a melody
/// keeps its level over a chord of the other; a pitch both strike at once
/// sounds once. Other styles ignore it. [`crate::split_hands`] guesses it
/// for a track that does not say.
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
    /// How it starts: [`Join::Auto`], or on the flute, the clarinet and the
    /// cello an onset of its own ([`Join::Onset`]), on the voice
    /// [`crate::Onset::Natural`], a new line. In a melody on these and the guitar
    /// also [`Join::Slur`], from the note of another pitch that ends where it
    /// starts, within 15 ms; with none there [`crate::Error::Unsupported`]. The
    /// guitar hammers it on or pulls it off, also in a harmony, there from a note
    /// of the same hand.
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
    /// How firmly the palm rests on the strings it is played on, by default not at
    /// all; on any instrument but the guitar [`crate::Error::Unsupported`].
    /// A note slurred to another ([`Join::Slur`]) sounds under the palm of that one.
    pub palm_mute: PalmMute,
    /// How far the swell box stands open, by default wide; on any instrument
    /// but the organ [`crate::Error::Unsupported`]. It stays there for the whole
    /// note, whatever other notes do meanwhile.
    pub swell: Swell,
    /// Whether the note right after it is of the same ornament: it goes on
    /// into that one however long both are, slurred on a wind, legato on the
    /// organ whatever its touch.
    pub(crate) goes_on: bool,
    /// How long the note as written is that this is the last of the ornament
    /// of: a short one slurs no other note after it than that would.
    pub(crate) stands_for: Option<Micros>,
    /// The pitch of the note that this is played in the place of, in an ornament.
    pub(crate) ornaments: Option<Pitch>,
    /// The weight its level is accented by, where not its own: that of the note it
    /// ornaments, so that an ornament is accented as one.
    pub(crate) loud_as: Option<f64>,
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
            palm_mute: PalmMute::OFF,
            swell: Swell::OPEN,
            goes_on: false,
            stands_for: None,
            ornaments: None,
            loud_as: None,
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

    /// On the flute, the clarinet and the cello, [`Join::Onset`] starts the note
    /// with that onset; [`Join::Slur`] slurs it to the one before, in a melody on
    /// these, the voice and the guitar. Which joins each instrument takes: see
    /// [`TrackNote::join`](field@TrackNote::join).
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

    /// Played with the palm on the strings, [`TrackNote::palm_mute`].
    pub fn palm_mute(self, palm_mute: PalmMute) -> TrackNote {
        TrackNote { palm_mute, ..self }
    }

    /// Played with the swell box this far open, [`TrackNote::swell`].
    pub fn swell(self, swell: Swell) -> TrackNote {
        TrackNote { swell, ..self }
    }
}

/// Which note of a rolled or strummed chord is on the beat, heard at the
/// chord's start.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum OnBeat {
    /// The highest, which often has the melody: a rising roll ends on the
    /// beat, a falling one starts there.
    #[default]
    Highest,
    /// The first: the roll starts on the beat.
    First,
    /// The last: the roll ends on the beat.
    Last,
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
    /// Which of its notes is heard at its `start` where the instrument rolls or
    /// strums it ([`Spread::Natural`]). Offsets you give count from its `start`.
    pub on_beat: OnBeat,
    /// The emphasis of each of its notes, one per pitch in their order, or
    /// none: 0 for every note ([`crate::Chord::emphasis`]).
    pub emphasis: Vec<f64>,
    /// How firmly the palm rests on the strings, by default not at all; on any
    /// instrument but the guitar [`crate::Error::Unsupported`]. In
    /// [`Style::Strums`] it also stops the strings still ringing under a lighter
    /// palm or none.
    pub palm_mute: PalmMute,
    /// How far the swell box stands open, by default wide; on any instrument
    /// but the organ [`crate::Error::Unsupported`]. It stays there for the whole
    /// chord.
    pub swell: Swell,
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
            on_beat: OnBeat::Highest,
            emphasis: Vec::new(),
            palm_mute: PalmMute::OFF,
            swell: Swell::OPEN,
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

    /// Which of its notes is on the beat, [`TrackChord::on_beat`].
    pub fn on_beat(self, on_beat: OnBeat) -> TrackChord {
        TrackChord { on_beat, ..self }
    }

    /// One per pitch, or none, [`TrackChord::emphasis`].
    pub fn emphasis(self, emphasis: Vec<f64>) -> TrackChord {
        TrackChord { emphasis, ..self }
    }

    /// Struck with the palm on the strings, [`TrackChord::palm_mute`].
    pub fn palm_mute(self, palm_mute: PalmMute) -> TrackChord {
        TrackChord { palm_mute, ..self }
    }

    /// Struck with the swell box this far open, [`TrackChord::swell`].
    pub fn swell(self, swell: Swell) -> TrackChord {
        TrackChord { swell, ..self }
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
    /// seed (the plain tone, the metronome).
    PerSound,
}
