//! Writes notes for chiff to play. The rest of chiff plays the notes it is
//! given, this module arranges a tune; nothing there uses it.
//!
//! Only with the feature `arrange`, off by default. The scores its tables are
//! counted from and fitted to are credited in `CREDITS.md`.
//!
//! It writes a left hand under a melody ([`left_hand()`]) and notes under the
//! melody for a piano's right hand ([`right_hand()`]), in the key and the
//! chords of a [`Harmony`], and says which notes get an ornament
//! ([`ornaments()`]), as signs that [`crate::play_ornaments`] plays:
//!
//! ```
//! use chiff::arrange::{
//!     Bars, Chord, ChordKind, Figure, Harmony, Key, Mode, OrnamentStyle, left_hand, ornaments,
//! };
//! use chiff::{Event, Harpsichord, Instrument, Micros, Pitch, Style, Track, TrackNote};
//! use chiff::{improvise, play_ornaments};
//!
//! let keys = [74, 76, 77, 79, 81, 79, 77, 76];
//! let notes = keys.into_iter().zip(0..).map(|(key, i)| {
//!     Event::Note(TrackNote::new(Pitch::Key(key), Micros(i * 500_000), Micros(500_000)))
//! });
//! let instrument = Instrument::Harpsichord(Harpsichord::default());
//! let track = Track::new(instrument, Style::Melody, notes.collect());
//! let bars = Bars::new(vec![Micros(0), Micros(2_000_000), Micros(4_000_000)], 4);
//!
//! // D Dorian: D minor for a bar, then C.
//! let key = Key::new(2, Mode::Dorian);
//! let given = Harmony::new(key, vec![
//!     (Micros(0), Chord::new(2, ChordKind::Minor)),
//!     (Micros(2_000_000), Chord::new(0, ChordKind::Major)),
//! ]);
//! let track = left_hand(track, &bars, Figure::MovingBass, &given)?;
//! assert!(track.events.len() > 8);
//!
//! let signs = ornaments(&track, &bars, OrnamentStyle::Classical, 0.5);
//! let track = improvise::expression(track, 0.5);
//! let track = play_ornaments(track, &signs, Some(key.scale()));
//! # Ok::<(), chiff::arrange::HandError>(())
//! ```
//!
//! The hands play a harmony and find none. Where the chords are not known,
//! [`harmonize()`] finds them for a track and [`chords()`] for a [`Tune`] read
//! from a score, which says more: both in a key the caller knows, or takes from
//! [`guess_key()`] for a track and [`key()`] for a tune. [`downbeat()`] finds a
//! tune's first bar line.
//!
//! The right hand comes before the left, the left before what
//! [`crate::improvise`] adds, the ornaments are played after its expression.
//! The same track gives the same notes every time. See `doc/arranging.md`.

mod bars;
mod error;
mod harmony;
mod harp;
mod style;
mod tune;

// What does the work, private to this module.
mod bass;
mod block_chords;
mod chain;
mod check;
mod chord_tables;
mod chords;
mod downbeat;
mod form;
mod guess_key;
mod hands;
mod harmonize;
mod left_hand;
mod lute_style;
mod metre;
mod moving_voice;
mod open_chords;
mod ornaments;
mod path;
mod places;
mod right_figures;
mod right_hand;
mod right_tables;
mod suspensions;
#[cfg(test)]
mod testing;
#[cfg(feature = "tuning")]
#[doc(hidden)]
pub mod tuning;
mod voices;

pub use bars::Bars;
pub use error::{HandError, TuneError};
pub use harmony::{Chord, ChordKind, Harmony, Key, Mode, StruckChord};
pub use style::{Figure, OrnamentStyle, RightFigure};
pub use tune::{Chant, Metre, Tune, TuneNote};

use crate::{Ornament, Track, TrackChord};
use chord_tables::TABLES;

/// `track` with a left hand made up under its melody, for a piano, a
/// harpsichord, an organ or a harp: to call before
/// [`crate::improvise::expression()`] and [`crate::Part::track`].
///
/// It plays the chords of `harmony`, which [`harmonize()`] finds where they are
/// not known; the key is read by [`Figure::MovingBass`], [`Figure::OpenChords`]
/// and [`Figure::Rising`] alone. A chord changes
/// on a beat, and each beat has the one that sounds longest in it, the earlier
/// of equals; one that ends before the first of them has no notes. The notes of
/// `figure` are added after the events of the track, of
/// [`Hand::Lower`](crate::Hand::Lower), without a weight, at 0 dB but for a
/// hymn's and those of open chords, each below the melody that sounds with it. They
/// start with the bar the melody starts in (after an upbeat of less than half a bar, with the
/// next) and end with the melody. A [`Style::Melody`](crate::Style::Melody)
/// becomes a [`Style::Harmony`](crate::Style::Harmony) led by its highest
/// notes; the events there stay as they are. The same track, bars and harmony
/// give the same left hand. A harp and a harpsichord roll their chords, from
/// the lowest note on.
///
/// Without a note or a chord in the bars the track comes back as it is. It is
/// refused on another instrument, in another style, where a note is already of
/// the lower hand, where its times are refused, and where the bars are
/// not as [`Bars`] says.
pub fn left_hand(
    track: Track,
    bars: &Bars,
    figure: Figure,
    harmony: &Harmony,
) -> Result<Track, HandError> {
    left_hand::add(track, bars, figure, harmony)
}

/// The chords of `strikes` as they are struck, all the notes of each at once, to add to
/// a track of any instrument that plays a harmony
/// ([`Style::Harmony`](crate::Style::Harmony)). It needs no melody, bars or key.
///
/// The lowest note is the root, from E2 to E flat 3. Above it lies the whole chord in
/// close position, its lowest note from E3 to E flat 4, in the inversion nearest these
/// upper notes of the chord before in the list: the fewest semitones from each note to
/// the nearest one there, added up; the earlier inversion of equals, the root position
/// first. The first chord goes by B flat 3. So a chord depends on all before it: give a
/// song as one list, not phrase by phrase.
///
/// Each comes with the start and the length of its strike, unchecked until the track is
/// played, at 0 dB. No note is left out for a melody. An instrument that rolls chords in
/// a [`Style::Strums`](crate::Style::Strums) or a [`Style::Single`](crate::Style::Single)
/// rolls these there too.
pub fn block_chords(strikes: &[StruckChord]) -> Vec<TrackChord> {
    block_chords::voice(strikes)
}

/// `track` with notes made up under its melody, in the hand that plays it,
/// for a piano: to call before [`left_hand()`], which stays below them.
///
/// The key and the chords are those of `harmony`, best the same for both hands;
/// [`harmonize()`] finds the chords where they are not
/// known. Before the first of them nothing is added.
///
/// `amount` is how many, from 0, none, to 1, two under nearly every note; more
/// than 1 counts as 1, less than 0 and NaN as 0. At a half there are about as
/// many as in the songs of 19th-century composers: more on beats and long
/// notes, fewer on quick ones, and the same number for a while.
///
/// The notes last as long as the melody's and lie at most an octave under it.
/// They are added after the events of the track; a
/// [`Style::Melody`](crate::Style::Melody) becomes a
/// [`Style::Harmony`](crate::Style::Harmony) led by its highest notes. The same
/// track and bars give the same notes.
///
/// It is refused on another instrument, in another style or without a lead,
/// where a note is already of the lower hand, where its times are
/// refused, and for the bars as in [`left_hand()`].
pub fn right_hand(
    track: Track,
    bars: &Bars,
    amount: f64,
    harmony: &Harmony,
) -> Result<Track, HandError> {
    right_hand::add(track, bars, amount, harmony)
}

/// `track` with a voice made up under its melody as `figure` says, in the hand
/// that plays it, for the instruments of [`left_hand()`]: to call before that, which
/// stays below the voice and leaves it the notes it comes to.
///
/// [`RightFigure::usual`] says which suits an instrument; a piano has
/// [`right_hand()`] besides. The notes are added after the events of the track, one
/// at a time, but [`RightFigure::LuteStyle`] holds two, none below G3 and none nearer
/// the melody than a tone but in a suspension. They are 4 dB softer than the melody,
/// but as loud on a harpsichord, where one hand cannot play softer, and
/// [`RightFigure::MovingVoice`] is on an organ, and a [`Figure::Hymn`] written under
/// it is too.
///
/// The harmony, the style and what is refused are as for [`right_hand()`], but for
/// the instrument.
pub fn right_hand_in(
    track: Track,
    bars: &Bars,
    figure: RightFigure,
    harmony: &Harmony,
) -> Result<Track, HandError> {
    right_figures::add(track, bars, figure, harmony)
}

/// Ornaments a player adds unasked to `track`, by the place of their notes in
/// [`Track::events`], in the order they sound: to play with
/// [`crate::play_ornaments`], or to look at or change first, or to print as
/// signs.
///
/// `amount` is how many, from 0, none, to 1, many; more than 1 counts as 1,
/// less than 0 and NaN as 0. At a half in [`OrnamentStyle::Folk`] a dance tune
/// has about as many as Irish flute players add, a note in four; in
/// [`OrnamentStyle::Harp`] 0.33 is recommended, a note in five. `bars` says
/// where the beats are; a note outside them gets no ornament, nor does one too
/// short for it, nor, but in [`OrnamentStyle::Harp`], one right after another
/// with one.
///
/// They go on the melody and, in [`OrnamentStyle::Classical`], fewer on a
/// left hand of a harmony that has a line of its own, such as
/// [`Figure::MovingBass`]: one note at a time, often
/// by step. Chords, whole or broken, get none, and neither does a note under
/// one of the melody that has one.
///
/// Each is drawn by how well it suits its place, from the track's
/// [`Track::seed`], the start and the pitch: the same track gives the same
/// ornaments, another seed others.
///
/// [`OrnamentStyle::Harp`] chooses over the whole track, so pass a song as one
/// and not phrase by phrase: it hears where phrases end, varies its ornaments
/// from one to the next, and plays a tune that comes again richer than the first
/// time.
///
/// [`OrnamentStyle::Harp`] adds notes of the chords that [`harmonize()`] finds
/// in the key that [`guess_key()`] does: where the chords are known, as under a
/// left hand, call [`ornaments_over()`]. It adds chords only where the track is
/// the melody alone.
///
/// None for a track of another style than a melody or a harmony with a lead,
/// for one whose times are refused, and where the bars are not as
/// [`Bars`] says. The melody of a harmony is its lead; its chord events
/// get none.
pub fn ornaments(
    track: &Track,
    bars: &Bars,
    style: OrnamentStyle,
    amount: f64,
) -> Vec<(usize, Ornament)> {
    ornaments_by(track, bars, style, amount, None)
}

/// [`ornaments()`] over the chords of `harmony`, best those of the
/// [`left_hand()`], which [`OrnamentStyle::Harp`] alone reads.
pub fn ornaments_over(
    track: &Track,
    bars: &Bars,
    style: OrnamentStyle,
    amount: f64,
    harmony: &Harmony,
) -> Vec<(usize, Ornament)> {
    ornaments_by(track, bars, style, amount, Some(harmony))
}

fn ornaments_by(
    track: &Track,
    bars: &Bars,
    style: OrnamentStyle,
    amount: f64,
    harmony: Option<&Harmony>,
) -> Vec<(usize, Ornament)> {
    if amount > 0.0 && bars.are_valid() {
        ornaments::chosen(track, bars, style, amount.min(1.0), harmony).unwrap_or_default()
    } else {
        Vec::new()
    }
}

/// Chords to accompany the melody of `track` in `key`, as
/// [`chords()`] finds them, for [`left_hand()`] and
/// [`right_hand()`]: the same for both.
///
/// The melody is the track's lead, the highest notes where it has none, each
/// until the next; notes before and after `bars` are left out. It may be for
/// any instrument. A track has no phrases, no changes of metre and no chant:
/// where the score is known, [`chords()`] reads more from it.
///
/// One key is taken for the whole track. The same track, bars and key give the
/// same chords; a track without notes has none.
pub fn harmonize(track: &Track, bars: &Bars, key: Key) -> Result<Harmony, HandError> {
    harmonize::harmonize_by(&TABLES, track, bars, key)
}

/// The likeliest key of the melody of `track` in `bars`, major or minor, for
/// [`harmonize()`] where the caller does not know it, which
/// reads the melody in the same way.
///
/// It is one for the whole track. Dorian and Mixolydian are never guessed: a
/// tune in them gets a major or minor key. Where the score is known, [`key()`]
/// tells Dorian too and goes by a signature. The same track and bars give the
/// same key.
pub fn guess_key(track: &Track, bars: &Bars) -> Result<Key, HandError> {
    guess_key::guess_key_by(&TABLES, track, bars)
}

/// The likeliest key of `tune`: major, minor or Dorian, for [`chords()`] where the
/// caller does not know it; `None` without a note.
///
/// It goes by how long each note is and by the last one, not by the bars, so
/// [`Tune::downbeat`] may be found before or after. Dorian is a minor key whose
/// major sixth is sung more than the minor one, without a leading note that
/// outweighs the minor seventh. Mixolydian is never guessed.
///
/// With a [`Tune::signature`] it is the major, the minor or the Dorian key of that
/// signature. One of 0 is passed over where the notes speak against it, as many
/// files give it that know no key. It is one key for the whole tune. The same tune
/// gives the same key; one that is not as [`Tune`] says is refused.
pub fn key(tune: &Tune) -> Result<Option<Key>, TuneError> {
    guess_key::key_by(&TABLES, tune)
}

/// Chords to accompany `tune` in `key`, each from its tick until the next
/// one's: what a [`Harmony`] takes, once its ticks are times.
/// For a track [`harmonize()`] does both.
///
/// Each bar has one chord, or one for each half in 4/4, 2/2, 6/8 and the like; one
/// that goes on is not repeated. An upbeat of at most half a bar has none. In major
/// and minor the chords are major and minor triads, few of them outside the key,
/// some diminished ones, and dominants with a seventh where it is sung; in Dorian
/// and Mixolydian six triads of the mode. Phrases are not looked at but in chant.
///
/// A [`Chant`] has few chords, after the accompaniments of the Solesmes
/// tradition: they change where a neume starts, rather at the start of a phrase,
/// and the other notes pass. In minor it has none of the raised seventh.
///
/// The same tune and key give the same chords; a tune without notes has none. One
/// that is not as [`Tune`] says is refused.
pub fn chords(tune: &Tune, key: Key) -> Result<Vec<(i64, Chord)>, TuneError> {
    chords::chords_by(&TABLES, tune, key)
}

/// The first bar line of `tune`: 0, or where an upbeat before it ends. For
/// [`Tune::downbeat`], which is not read here.
///
/// It is a beat or half of one within the first bar, that which puts long notes
/// and the ends of phrases on the strongest places; 0 if no other is better.
/// Without notes and in chant it is 0. A tune that is not as [`Tune`] says is
/// refused.
pub fn downbeat(tune: &Tune) -> Result<i64, TuneError> {
    downbeat::first_bar_line(tune)
}
