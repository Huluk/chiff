//! What a player adds unasked, made up from the notes of a track: a left hand
//! under a melody, ornaments, an expression and a rubato.
//!
//! Each step takes a track and gives one back, or what to change about it, to
//! look at or edit before it is planned. They are independent, but where
//! several are used their order matters:
//!
//! ```
//! use chiff::improvise::{self, Bars, Figure, OrnamentStyle};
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
//! let track = improvise::left_hand(track, &bars, Figure::MovingBass);
//! let rubato = improvise::rubato(&track, 0.5);
//! let ornaments = improvise::ornaments(&track, &bars, OrnamentStyle::Classical, 0.5);
//! let track = improvise::expression(track, 0.5);
//! let track = rubato.apply(chiff::play_ornaments(track, &ornaments));
//! assert!(track.events.len() > 8);
//! ```
//!
//! The same track gives the same result every time. See `doc/planner.md`.

mod bars;
mod bass;
mod expression;
mod left_hand;
mod melody;
mod ornaments;
mod rubato;
mod voices;

pub use bars::Bars;
pub use expression::expression;
pub use left_hand::{Figure, left_hand};
pub use ornaments::{OrnamentStyle, ornaments};
pub use rubato::{Rubato, RubatoStyle, rubato};
