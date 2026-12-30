//! What a player adds unasked to how a track is played: an expression, a
//! rubato and unevenly struck notes. Notes of its own, a left hand under a melody and ornaments, are
//! written by `chiff::arrange`, with the feature `arrange`, to add before them.
//!
//! Each step takes a track and gives one back, or what to change about it, to
//! look at or edit before it is played. They are independent, but where
//! both are used their order matters:
//!
//! ```
//! use chiff::{Event, Harpsichord, Instrument, Micros, Pitch, Style, Track, TrackNote};
//! use chiff::{Ornament, improvise};
//!
//! let keys = [72, 74, 76, 77, 79, 77, 76, 74];
//! let notes = keys.into_iter().zip(0..).map(|(key, i)| {
//!     Event::Note(TrackNote::new(Pitch::Key(key), Micros(i * 500_000), Micros(500_000)))
//! });
//! let instrument = Instrument::Harpsichord(Harpsichord::default());
//! let track = Track::new(instrument, Style::Melody, notes.collect());
//!
//! let rubato = improvise::rubato(&track, 0.5);
//! let track = improvise::expression(track, 0.5);
//! // Ornaments come after the expression, a rubato made up before last.
//! let track = chiff::play_ornaments(track, &[(4, Ornament::Trill)], None);
//! let track = rubato.apply(track);
//! assert!(track.events.len() > 8);
//! ```
//!
//! The same track gives the same result every time. See `doc/arranging.md`.

pub(crate) mod expression;
pub(crate) mod melody;
mod rubato;
mod unevenness;

use crate::{Micros, Track};

/// `track` with an expression made up from its notes alone, as a player
/// adds one unasked: to call before [`crate::Part::track`], its result a
/// track like any other, to look at or change. For a track without
/// dynamics; on one with them it comes on top.
///
/// `strength` is how much of it, from 0, the track as it is, to 1, plain to
/// hear. At a half, high notes stand out about as much as pianists have them on
/// a piano and singers in a voice. More than 1 counts as 1, less than 0 and
/// NaN as 0.
///
/// It changes two fields of the notes and chords of a
/// [`Style::Melody`](crate::Style::Melody) or a
/// [`Style::Harmony`](crate::Style::Harmony), and nothing else:
///
/// - `gain_db`: phrases, found from rests, long notes and leaps, and their
///   parts grow to a peak and fall away; the higher a note of the melody,
///   the louder it is; the lower hand swells with it and stays under it.
///   How much depends on the instrument: a singer's high notes are much
///   louder, a flutist's and a clarinettist's less so, a guitar's and a
///   harp's no louder, and the phrases of these five start level and only
///   fall away.
///   Of the accents by weight little is left: pianists hardly
///   have them. By −18 to 16 dB, on top of the event's own gain, at most
///   48 dB in all.
/// - `emphasis`, only on an instrument that has one
///   ([`Capability::Emphasis`](crate::Capability::Emphasis)): it follows that gain but for the
///   accents, on top of the event's own, in steps of 0.25.
///
/// The same track gives the same result; its [`Track::seed`] varies the
/// levels a little. Applied twice, it is added twice. Tracks of other
/// styles come back as they are, as do those of an organ or a harpsichord,
/// whose keys sound as loud however they are struck, and those with a start,
/// a length or a tempo factor that is refused; other wrong fields are left for
/// [`crate::Part::track`] to refuse. The timing, for these two as well, is
/// [`rubato()`]'s. See `doc/arranging.md`.
pub fn expression(track: Track, strength: f64) -> Track {
    if strength > 0.0 {
        expression::express(&track, strength.min(1.0)).unwrap_or(track)
    } else {
        track
    }
}

/// The emphasis of a note played `gain_db` louder than mezzo-forte, from -1
/// to 1 in steps of 0.25: what [`expression()`] gives a note it plays so. For a
/// caller that knows how strongly notes were played, from MIDI, say.
pub fn emphasis_for(gain_db: f64) -> f64 {
    expression::emphasis(gain_db, 0.0)
}

/// `track` with its notes struck a little unevenly, as by fingers. Without it
/// the notes of a chord start exactly together, and those of a run exactly in
/// time.
///
/// - Of a chord, notes that start at the same time, how hard each key is struck
///   is drawn once: a key struck harder is louder, has more emphasis and
///   sounds sooner. A string plucked harder is louder and has more emphasis,
///   too, but sounds no sooner. The melody, where one leads, stays as it is.
/// - A note struck alone starts a little sooner or later, of the melody too.
///   The note before it that ends there goes on up to it.
///
/// `strength` is how much of it, from 0, the track as it is, to 1. 0.5 is a
/// good amount. More than 1 counts as 1, less than 0 and NaN as 0. At 1 these
/// are the standard deviations; at most a note is twice as far off:
///
/// | | Loudness | Time |
/// |---|---|---|
/// | Chords of the piano | 2 dB | 8 ms |
/// | Chords of the guitar and the harp | 3 dB | 6 ms |
/// | Chords of the organ and the harpsichord | | 8 ms |
/// | Notes alone | | 7 ms |
///
/// It is for a [`Style::Harmony`](crate::Style::Harmony) and a
/// [`Style::Melody`](crate::Style::Melody) on these five instruments. In a
/// melody notes that start together stay as they are. So do notes written up
/// to 30 ms apart, chord events, and tracks of other styles, of other
/// instruments, or with a start, a length or a tempo factor that is refused.
///
/// The same track gives the same result; its [`Track::seed`] varies it,
/// whatever its [`Variation`](crate::Variation). Call it after
/// [`expression()`] and [`play_ornaments`](crate::play_ornaments), which look
/// for notes that start together, and before [`Rubato::apply`].
pub fn unevenness(track: Track, strength: f64) -> Track {
    if strength > 0.0 {
        unevenness::uneven(&track, strength.min(1.0)).unwrap_or(track)
    } else {
        track
    }
}

/// A rubato made up from the notes of `track` alone, as a player adds one
/// unasked; [`Rubato::apply`] plays a track in it, this one and every other
/// that shares its beat.
///
/// `style` is a strength from 0 to 1, or a [`RubatoStyle`] with more to
/// choose. The strength is apart from that of
/// [`expression()`], which changes how loud and how strongly
/// notes are played: either goes without the other. For both, take the
/// expression first; it reads phrases by their written times.
///
/// The note before the melody arrives on a longer one is held back, most on a
/// downbeat ([`crate::TrackNote::weight`], 1) and after a long run; a phrase
/// slows down towards its end, and the first one starts slowly. In between it
/// is made up for: every phrase starts at its written time, the last one ends
/// later, with a slow ending. Without weights every arrival counts alike.
/// Where notes are struck together, that of the melody comes a little early,
/// on the piano the more the louder it is than the others: apply the rubato
/// after the expression.
///
/// The same track gives the same result; its [`Track::seed`] varies the
/// arrivals. A track that is no [`Style::Melody`](crate::Style::Melody) or
/// [`Style::Harmony`](crate::Style::Harmony), or has a start, a length or a
/// tempo factor that is refused, gives none.
pub fn rubato(track: &Track, style: impl Into<RubatoStyle>) -> Rubato {
    rubato::made_up(track, style.into())
}

/// Where time is stretched and where it is made up for: a map from written
/// times to played ones, by [`rubato()`]. The default leaves every
/// time as it is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rubato {
    /// Written and played times, both rising; straight lines between them.
    points: Vec<(Micros, Micros)>,
    melody_lead: Micros,
    /// Whether that is more for a melody struck harder than usual.
    lead_by_touch: bool,
}

impl Rubato {
    /// When what is written at `time` is played, for all that is not a
    /// track: a metronome, lyrics, a cursor. Never earlier than what is
    /// written before it.
    pub fn at(&self, time: Micros) -> Micros {
        self.played(time)
    }

    /// `track` played in it: the starts and ends of its events, its given
    /// lead, pedal, sections and fade-out. Notes that start together as a
    /// chord keep their distances, but for the melody's in a harmony with a
    /// lead, which comes a little earlier ([`RubatoStyle::melody_lead`]). A
    /// start or a length that is refused stays as it is.
    pub fn apply(&self, track: Track) -> Track {
        self.play(track)
    }
}

/// How [`rubato()`] plays; a strength alone is one, too, with the
/// rest as [`RubatoStyle::new`] has it.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RubatoStyle {
    /// From 0, none, to 1, much, as a pianist takes who takes a lot. More
    /// than 1 counts as 1, less than 0 and NaN as 0.
    pub strength: f64,
    /// Whether the end of the track is that of the piece, and slows down.
    pub slow_ending: bool,
    /// How much earlier than the notes struck with it a note of the melody
    /// starts, whatever the strength, from 0 to 30 ms; none: 16 ms times the
    /// strength, and on the piano more the louder it is than they are, less
    /// where softer: twice as much at 9 dB, by their
    /// [`TrackNote::gain_db`](crate::TrackNote::gain_db).
    pub melody_lead: Option<Micros>,
}

impl RubatoStyle {
    /// Of `strength`, with a slow ending and the melody ahead by it.
    pub fn new(strength: f64) -> RubatoStyle {
        RubatoStyle {
            strength,
            slow_ending: true,
            melody_lead: None,
        }
    }

    /// Without the slow ending, for a part of a piece or one that is
    /// repeated: it then ends at its written time.
    pub fn slow_ending(self, slow_ending: bool) -> RubatoStyle {
        RubatoStyle {
            slow_ending,
            ..self
        }
    }

    /// [`RubatoStyle::melody_lead`]; 0 strikes chords together.
    pub fn melody_lead(self, melody_lead: Micros) -> RubatoStyle {
        RubatoStyle {
            melody_lead: Some(melody_lead),
            ..self
        }
    }
}

impl From<f64> for RubatoStyle {
    fn from(strength: f64) -> RubatoStyle {
        RubatoStyle::new(strength)
    }
}
