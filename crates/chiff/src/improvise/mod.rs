//! What a player adds unasked to how a track is played: an expression and a
//! rubato. Notes of its own, a left hand under a melody and ornaments, are
//! written by `chiff::arrange`, with the feature `arrange`, to add before them.
//!
//! Each step takes a track and gives one back, or what to change about it, to
//! look at or edit before it is planned. They are independent, but where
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
//! The same track gives the same result every time. See `doc/planner.md`.

mod expression;
pub(crate) mod melody;
mod rubato;

pub use expression::{emphasis_for, expression};
pub use rubato::{Rubato, RubatoStyle, rubato};
