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
//! [`guess_key()`]. [`downbeat()`] finds a tune's first bar line.
//!
//! The right hand comes before the left, the left before what
//! [`crate::improvise`] adds, the ornaments are played after its expression.
//! The same track gives the same notes every time. See `doc/planner.md`.

mod bars;
mod bass;
mod chain;
mod chord_tables;
mod chords;
mod downbeat;
mod guess_key;
mod hands;
mod harmonize;
mod harmony;
mod left_hand;
mod metre;
mod ornaments;
mod places;
mod right_hand;
#[cfg(test)]
mod testing;
mod tune;
#[cfg(feature = "tuning")]
#[doc(hidden)]
pub mod tuning;
mod voices;

pub use bars::Bars;
pub use chords::chords;
pub use downbeat::downbeat;
pub use guess_key::guess_key;
pub use hands::HandError;
pub use harmonize::harmonize;
pub use harmony::{Chord, ChordKind, Harmony, Key, Mode};
pub use left_hand::{Figure, left_hand};
pub use metre::Metre;
pub use ornaments::{OrnamentStyle, ornaments};
pub use right_hand::right_hand;
pub use tune::{Chant, Tune, TuneError, TuneNote};
