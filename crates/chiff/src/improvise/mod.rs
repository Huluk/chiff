//! What a player adds unasked, made up from the notes of a track: ornaments,
//! an expression and a rubato. A left hand under a melody is written by the
//! package `chiff-score`, to add before them.
//!
//! Each step takes a track and gives one back, or what to change about it, to
//! look at or edit before it is planned. They are independent, but where
//! several are used their order matters:
//!
//! ```
//! use chiff::improvise::{self, Bars, OrnamentStyle};
//! use chiff::{Event, Harpsichord, Instrument, Micros, Pitch, Style, Track, TrackNote};
//!
//! let keys = [72, 74, 76, 77, 79, 77, 76, 74];
//! let notes = keys.into_iter().zip(0..).map(|(key, i)| {
//!     Event::Note(TrackNote::new(Pitch::Key(key), Micros(i * 500_000), Micros(500_000)))
//! });
//! let instrument = Instrument::Harpsichord(Harpsichord::default());
//! let track = Track::new(instrument, Style::Melody, notes.collect());
//! let bars = Bars::new(vec![Micros(0), Micros(2_000_000), Micros(4_000_000)], 4);
//!
//! let rubato = improvise::rubato(&track, 0.5);
//! let ornaments = improvise::ornaments(&track, &bars, OrnamentStyle::Classical, 0.5);
//! let track = improvise::expression(track, 0.5);
//! let track = rubato.apply(chiff::play_ornaments(track, &ornaments));
//! assert!(track.events.len() > 8);
//! ```
//!
//! The same track gives the same result every time. See `doc/planner.md`.

mod bars;
mod expression;
mod melody;
mod ornaments;
mod rubato;

pub use bars::Bars;
pub use expression::expression;
pub use ornaments::{OrnamentStyle, ornaments};
pub use rubato::{Rubato, RubatoStyle, rubato};
