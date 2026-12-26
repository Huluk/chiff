//! Writes notes for [`chiff`] to play: chiff plays the notes it is given,
//! this package arranges a tune.
//!
//! It writes a left hand under a melody ([`left_hand()`]), in the key and the
//! chords the caller knows ([`Harmony`]) or in those it guesses, notes under
//! the melody for a piano's right hand ([`right_hand()`]), and says which notes get an ornament ([`ornaments()`]), as signs that
//! [`chiff::play_ornaments`] plays:
//!
//! ```
//! use chiff::{improvise, play_ornaments};
//! use chiff::{Event, Harpsichord, Instrument, Micros, Pitch, Style, Track, TrackNote};
//! use chiff_arrange::{
//!     Bars, Chord, ChordKind, Figure, Harmony, Key, Mode, OrnamentStyle, left_hand, ornaments,
//! };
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
//! let given = Harmony::default().key(key).chords(vec![
//!     (Micros(0), Chord::new(2, ChordKind::Minor)),
//!     (Micros(2_000_000), Chord::new(0, ChordKind::Major)),
//! ]);
//! let track = left_hand(track, &bars, Figure::MovingBass, &given);
//! assert!(track.events.len() > 8);
//!
//! let signs = ornaments(&track, &bars, OrnamentStyle::Classical, 0.5);
//! let track = improvise::expression(track, 0.5);
//! let track = play_ornaments(track, &signs, Some(key.scale()));
//! ```
//!
//! [`chords()`] finds chords to accompany a [`Tune`] read from a score, in a
//! key the caller knows, and [`downbeat()`] its first bar line.
//!
//! The right hand comes before the left, the left before what [`chiff::improvise`] adds, the ornaments
//! are played after its expression. The same track gives the same notes every
//! time. See `doc/planner.md`.

mod bars;
mod bass;
mod chords;
mod downbeat;
mod harmony;
mod left_hand;
mod metre;
mod ornaments;
mod random;
mod right_hand;
mod tune;
mod voices;

pub use bars::Bars;
pub use chords::chords;
pub use downbeat::downbeat;
pub use harmony::{Chord, ChordKind, Harmony, Key, Mode};
pub use left_hand::{Figure, left_hand};
pub use metre::Metre;
pub use ornaments::{OrnamentStyle, ornaments};
pub use right_hand::right_hand;
pub use tune::{Chant, Tune, TuneError, TuneNote};
