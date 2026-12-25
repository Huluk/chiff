//! Writes notes for [`chiff`] to play: chiff plays the notes it is given,
//! this package makes up the score.
//!
//! So far it writes a left hand under a melody ([`left_hand()`]), in the key
//! and the chords the caller knows ([`Harmony`]) or in those it guesses:
//!
//! ```
//! use chiff::improvise::{self, Bars};
//! use chiff::{Event, Harpsichord, Instrument, Micros, Pitch, Style, Track, TrackNote};
//! use chiff_score::{Chord, ChordKind, Figure, Harmony, Key, Mode, left_hand};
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
//! let given = Harmony::default().key(Key::new(2, Mode::Dorian)).chords(vec![
//!     (Micros(0), Chord::new(2, ChordKind::Minor)),
//!     (Micros(2_000_000), Chord::new(0, ChordKind::Major)),
//! ]);
//! let track = left_hand(track, &bars, Figure::MovingBass, &given);
//! assert!(track.events.len() > 8);
//! let track = improvise::expression(track, 0.5);
//! ```
//!
//! The left hand comes before what [`chiff::improvise`] adds. The same track
//! gives the same notes every time. See `doc/planner.md`.

mod bass;
mod harmony;
mod left_hand;
mod voices;

pub use harmony::{Chord, ChordKind, Harmony, Key, Mode};
pub use left_hand::{Figure, left_hand};
