//! Writes notes for chiff to play. The rest of chiff plays the notes it is
//! given, this module arranges a tune; nothing there uses it.
//!
//! Only with the feature `arrange`, off by default. The scores its tables are
//! counted from and fitted to are credited in `CREDITS.md`.
//!
//! It writes a left hand under a melody ([`left_hand()`]) and notes under the
//! melody for a piano's right hand ([`right_hand()`]), or has a guitar accompany
//! its own tune ([`fingerstyle()`]), in the key and the chords of a [`Harmony`], and says which notes get an ornament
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
//! let signs = ornaments(&track, &bars, OrnamentStyle::Harpsichord, 0.5, None);
//! let track = improvise::expression(track, 0.5);
//! let track = play_ornaments(track, &signs, Some(key.scale()));
//! # Ok::<(), chiff::arrange::HandError>(())
//! ```
//!
//! Each call returns what it decided and nothing the caller knew. One that finds
//! something, as [`chords()`], [`key()`] or [`ornaments()`], returns it as plain data; one
//! that writes notes for a track, as [`left_hand()`], returns the track with them.
//!
//! The hands play a harmony and find none. Where the chords are not known,
//! [`track_chords()`] finds them for a track and [`chords()`] for a [`Tune`] read
//! from a score, which says more: both in a key the caller knows, or takes from
//! [`track_key()`] for a track and [`key()`] for a tune. [`downbeat()`] finds a
//! tune's first bar line, [`strums()`] has a guitar strum its chords.
//!
//! The right hand comes before the left, the left before what
//! [`crate::improvise`] adds, the ornaments are played after its expression.
//! The same track gives the same notes every time. See `doc/arranging.md`.

mod bars;
mod error;
mod harmony;
mod harp;
mod strums;
mod style;
mod tune;

// What does the work, private to this module.
mod bass;
mod chain;
mod check;
mod chord_tables;
mod chords;
mod downbeat;
mod fingerstyle;
mod form;
mod galant;
mod grips;
mod guess_key;
mod hands;
mod harmonize;
mod harpsichord;
mod harpsichord_tables;
mod left_hand;
mod lute_style;
mod metre;
mod moving_voice;
mod open_chords;
mod organ;
mod ornaments;
mod path;
mod places;
mod right_figures;
mod right_hand;
mod right_tables;
mod solo_tables;
mod suspensions;
#[cfg(test)]
mod testing;
#[cfg(feature = "tuning")]
#[doc(hidden)]
pub mod tuning;
mod voices;
mod voicings;

pub use bars::Bars;
pub use error::{HandError, TuneError};
pub use harmony::{Chord, ChordKind, Harmony, Key, Mode};
pub use strums::{Strum, Strumming};
pub use style::{Figure, OrnamentStyle, RightFigure};
pub use tune::{Chant, Metre, Tune, TuneNote};

use crate::{Micros, Ornament, Track, TuningTable};
use chord_tables::TABLES;

/// `track` with a left hand made up under its melody, for a piano, a
/// harpsichord, an organ or a harp: to call before
/// [`crate::improvise::expression()`] and [`crate::Part::track`].
///
/// It plays the chords of `harmony`, which [`track_chords()`] finds where they are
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

/// `track` with notes made up under its melody as `figure` says, in the hand that plays
/// it, for the instruments of [`left_hand()`]: to call before that, which stays below them
/// and leaves a voice the notes it comes to.
///
/// [`RightFigure::usual`] says which suits an instrument. The key and the chords are those
/// of `harmony`, best the same for both hands; [`track_chords()`] finds the chords where
/// they are not known. Before the first of them nothing is added.
///
/// The notes are added after the events of the track; a
/// [`Style::Melody`](crate::Style::Melody) becomes a
/// [`Style::Harmony`](crate::Style::Harmony) led by its highest notes. The same
/// track and bars give the same notes.
///
/// But for [`RightFigure::Fuller`], they come one at a time, though
/// [`RightFigure::LuteStyle`] holds two, none below G3 and none nearer
/// the melody than a tone but in a suspension. They are 4 dB softer than the melody,
/// but as loud on a harpsichord, where one hand cannot play softer, and
/// [`RightFigure::MovingVoice`] is on an organ, and a [`Figure::Hymn`] written under
/// it is too.
///
/// It is refused on another instrument, [`RightFigure::Fuller`] on all but the piano, in
/// another style or without a lead, where a note is already of the lower hand, where its
/// times are refused, and for the bars as in [`left_hand()`].
pub fn right_hand(
    track: Track,
    bars: &Bars,
    figure: RightFigure,
    harmony: &Harmony,
) -> Result<Track, HandError> {
    right_figures::add(track, bars, figure, harmony)
}

/// `track`, a guitar's, with an accompaniment under its tune that the same player
/// plays: a bass for the thumb and between its notes a broken chord for the
/// fingers, where the tune leaves them time. To call before
/// [`crate::improvise::expression()`] and [`crate::Part::track`].
///
/// Each note lies on a string the tune does not need, all in reach of one hand, and
/// rings on until its string is plucked again or the hand moves on. Under notes that
/// no hand holds with a chord it rests. The last chord is rolled from the bass up.
///
/// It plays the chords of `harmony`, which [`track_chords()`] finds where they are not
/// known; its key is not read. Chords change, and the notes start and end, as in
/// [`left_hand()`]. They are added after the events of the track, of
/// [`Hand::Lower`](crate::Hand::Lower), 6 dB softer than the tune and those of the
/// broken chord 9 dB. A [`Style::Melody`](crate::Style::Melody) becomes a
/// [`Style::Harmony`](crate::Style::Harmony) led by its highest notes; the events there
/// stay as they are. The same track, bars and harmony give the same notes.
///
/// Without a note or a chord in the bars the track comes back as it is. It is refused
/// on another instrument than the guitar, and else as [`left_hand()`] is.
///
/// ```
/// use chiff::arrange::{Bars, Chord, ChordKind, Harmony, Key, Mode, fingerstyle};
/// use chiff::{Event, Guitar, Instrument, Micros, Pitch, Style, Track, TrackNote};
///
/// let notes = [64, 67, 72, 67].into_iter().zip(0..).map(|(key, i)| {
///     Event::Note(TrackNote::new(Pitch::Key(key), Micros(i * 500_000), Micros(500_000)))
/// });
/// let guitar = Instrument::Guitar(Guitar::default());
/// let track = Track::new(guitar, Style::Melody, notes.collect());
/// let bars = Bars::new(vec![Micros(0), Micros(2_000_000)], 4);
/// let c = (Micros(0), Chord::new(0, ChordKind::Major));
/// let harmony = Harmony::new(Key::new(0, Mode::Major), vec![c]);
/// let track = fingerstyle(track, &bars, &harmony)?;
/// assert!(track.events.len() > 4);
/// # Ok::<(), chiff::arrange::HandError>(())
/// ```
pub fn fingerstyle(track: Track, bars: &Bars, harmony: &Harmony) -> Result<Track, HandError> {
    fingerstyle::add(track, bars, harmony)
}

/// Ornaments a player adds unasked to `track`, by the place of their notes in
/// [`Track::events`], in the order they sound: to play with
/// [`crate::play_ornaments`], or to look at or change first, or to print as
/// signs.
///
/// `amount` is how many, from 0, none, to 1, many; more than 1 counts as 1,
/// less than 0 and NaN as 0. At a half in [`OrnamentStyle::Folk`] a dance tune
/// has about as many as Irish flute players add, a note in four; in
/// [`OrnamentStyle::Harp`] 0.33 is recommended, a note in five; in
/// [`OrnamentStyle::Galant`] a half, a note in ten; in [`OrnamentStyle::Harpsichord`] a
/// half, a note in seven; in [`OrnamentStyle::Hymn`] at a
/// half three lines in four are led on from; in [`OrnamentStyle::Coloured`] two notes in
/// three have one at 1. `bars` says
/// where the beats are; a note outside them gets no ornament, nor does one too
/// short for it, nor, but in [`OrnamentStyle::Harp`], [`OrnamentStyle::Coloured`] and now
/// and then [`OrnamentStyle::Harpsichord`], one right after another with one.
///
/// They go on the melody and, in [`OrnamentStyle::Classical`],
/// [`OrnamentStyle::Galant`] and [`OrnamentStyle::Harpsichord`], fewer on a
/// left hand of a harmony that has a line of its own, such as
/// [`Figure::MovingBass`]: one note at a time, often
/// by step. Chords, whole or broken, get none, and neither does a note under
/// one of the melody that has one.
///
/// Each is drawn by how well it suits its place, from the track's
/// [`Track::seed`], the start and the pitch: the same track gives the same
/// ornaments, another seed others.
///
/// All but [`OrnamentStyle::Classical`] and [`OrnamentStyle::Folk`] hear where phrases end,
/// so pass a song as one track and not phrase by phrase. [`OrnamentStyle::Harp`],
/// [`OrnamentStyle::Galant`] and [`OrnamentStyle::Harpsichord`] choose over the whole track, and
/// play a tune that comes again richer than the first time; the first two vary their
/// ornaments from one to the next.
///
/// These styles read `harmony`, best that of the [`left_hand()`]. Without one they take the
/// chords that [`track_chords()`] finds in the key that [`track_key()`] does. The harp
/// adds notes of the chords, but whole chords only where the track is the melody alone.
/// [`OrnamentStyle::Galant`] and [`OrnamentStyle::Harpsichord`] lean only on notes of chords that are heard: of a `harmony`
/// given, which another track may play, or where the track has more than the melody.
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
/// Each lasts from its start until the next one's, as a [`Harmony`] takes them. One key is
/// taken for the whole track. The same track, bars and key give the same chords; a track
/// without notes has none.
pub fn track_chords(
    track: &Track,
    bars: &Bars,
    key: Key,
) -> Result<Vec<(Micros, Chord)>, HandError> {
    harmonize::track_chords_by(&TABLES, track, bars, key)
}

/// The likeliest key of the melody of `track` in `bars`, major or minor, for
/// [`track_chords()`] where the caller does not know it, which
/// reads the melody in the same way; `None` without a note in them.
///
/// It is one for the whole track. Dorian and Mixolydian are never guessed: a
/// tune in them gets a major or minor key. Where the score is known, [`key()`]
/// tells Dorian too and goes by a signature. The same track and bars give the
/// same key.
pub fn track_key(track: &Track, bars: &Bars) -> Result<Option<Key>, HandError> {
    guess_key::track_key_by(&TABLES, track, bars)
}

/// The likeliest key of `tune`: major, minor or Dorian, for [`chords()`] where the
/// caller does not know it; `None` without a note.
///
/// It goes by how long each note is and by the last one, not by the bars, so
/// [`Tune::downbeat`] may be found before or after. Dorian is a minor key whose
/// major sixth is sung more than the minor one, without a leading note that
/// outweighs the minor seventh. Mixolydian is never guessed. A tune of fewer than six
/// notes leans to its first one as the tonic; a single C is in C major.
///
/// With a [`Tune::signature`] it is the major, the minor or the Dorian key of that
/// signature. One of 0 is passed over where the notes speak against it, as many
/// files give it that know no key. It is one key for the whole tune. The same tune
/// gives the same key; one that is not as [`Tune`] says is refused.
pub fn key(tune: &Tune) -> Result<Option<Key>, TuneError> {
    guess_key::key_by(&TABLES, tune, guess_key::FIRST_NOTE)
}

/// Chords to accompany `tune` in `key`, each from its tick until the next
/// one's: what a [`Harmony`] takes, once its ticks are times.
/// For a track [`track_chords()`] does both.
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

/// The MIDI keys to play each of `chords` on, from the lowest up, for a caller that knows
/// when and how to play them. It needs no melody, bars or key.
///
/// The lowest is the root, or the chord's own bass, from E2 to E flat 3. Above it lies the whole chord in close
/// position, its lowest note from E3 to E flat 4, in the inversion nearest these upper
/// notes of the chord before: the fewest semitones from each note to the nearest one
/// there, added up; the earlier inversion of equals, the root position first. The first
/// chord goes by B flat 3. So a chord depends on all before it: give a song as one list,
/// not phrase by phrase.
pub fn voicings(chords: &[Chord]) -> Vec<Vec<u8>> {
    voicings::voice(chords)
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

/// A guitar's strums to accompany `tune` by `chords`, each from its tick until the
/// next one's, as [`chords()`] finds them or as the caller knows them: in order,
/// one at a time.
///
/// Each bar is strummed by the metre at its start. In 3/4 it is down on each beat and
/// up after the last; in 6/8 down, up, down, up on the first, third, fourth and sixth
/// eighth; in 4/4, 2/2 and other bars as long down, down, up, up, down, up, the third
/// beat left out, or down on it where the chord changes there; in any other metre down
/// on each beat and up half a beat later, in 9/8 and 12/8 on its third eighth. A stroke on a bar line or a change of chord
/// strikes the whole [`grip()`], others only its upper strings, and softer. A chord that
/// changes elsewhere is struck there, one that changes in a caesura after it. The grips
/// are chosen for all chords, so that the hand moves little.
///
/// Each stroke lasts until the last of its strings is struck again or the chord changes:
/// in a track of [`Style::Strums`](crate::Style::Strums) each string rings until then.
///
/// The strums start at [`Strumming::from`], those before the first chord with that
/// chord where it comes with the first bar line of what is sung or before, else with the
/// first chord. After the start of the last note only changes of chord are struck, and
/// the last stroke rings to the end of the tune.
///
/// A [`Chant`] has no bars: a chord is struck where it changes and,
/// softer, where a phrase starts after a note marked as the end of one.
///
/// The same input gives the same strums; without notes or chords there are none. A
/// tune that is not as [`Tune`] says is refused.
///
/// ```
/// use chiff::arrange::{Chord, ChordKind, Strumming, Tune, TuneNote, strums};
/// use chiff::{Event, Guitar, Instrument, Micros, Pitch, Style, Track, TrackChord};
///
/// let notes = (0..8).map(|i| TuneNote::new(64, i * 480, 480)).collect();
/// let tune = Tune::new(notes, 480);
/// let chords = [(0, Chord::new(0, ChordKind::Major)), (1920, Chord::new(7, ChordKind::Major))];
/// let strums = strums(&tune, &chords, &Strumming::default())?;
///
/// // At 120 quarter notes a minute.
/// let time = |ticks: i64| Micros(ticks * 500_000 / 480);
/// let events = strums.iter().map(|strum| {
///     let pitches = strum.keys.iter().copied().map(Pitch::Key).collect();
///     let chord = TrackChord::new(pitches, time(strum.start), time(strum.length));
///     let emphasis = vec![strum.emphasis; strum.keys.len()];
///     Event::Chord(chord.direction(strum.direction).gain_db(strum.gain_db).emphasis(emphasis))
/// });
/// let guitar = Instrument::Guitar(Guitar::default());
/// let track = Track::new(guitar, Style::Strums, events.collect());
/// assert_eq!(track.events.len(), 11);
/// # Ok::<(), chiff::arrange::TuneError>(())
/// ```
pub fn strums(
    tune: &Tune,
    chords: &[(i64, Chord)],
    strumming: &Strumming,
) -> Result<Vec<Strum>, TuneError> {
    strums::strummed(tune, chords, strumming)
}

/// The keys a guitar in standard tuning plays `chord` with, rising from its root or its own bass:
/// four to six strings, open and low on the neck where it can.
///
/// In a `tuning` other than equal temperament they are two, so that nothing beats: the
/// lowest and the lowest fifth above it, or the lowest third where that fifth is more than
/// 10 cents from pure; over a bass with neither above it, a clean fourth or a sixth, or it
/// sounds alone.
pub fn grip(chord: Chord, tuning: &TuningTable) -> Vec<u8> {
    let keys = grips::gripped(&[chord]).swap_remove(0).keys;
    if grips::is_equal(tuning) {
        keys
    } else {
        grips::two_strings(&keys, tuning)
    }
}
