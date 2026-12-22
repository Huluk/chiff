//! Pictures of sound for tuning by eye: spectrograms on a log frequency
//! axis with note lines or in a vowel view on a Bark axis, and comparison
//! sheets of a reference against
//! renders with their level differences per band.
//!
//! - [`analysis`]: short-time spectra on a grid of seconds, and how
//!   inputs of other lengths and rates are brought together;
//! - [`bands`]: octave, third-octave and Bark band levels and their differences;
//! - [`axis`]: frequency and time axes, note names, Bark;
//! - [`mode`]: the views (pitch, vowel) and their defaults;
//! - [`input`]: WAV files and chiff's renders;
//! - [`sheet`]: the panels drawn, [`colours`]: their level colour maps; [`image`] and [`font`]: pixels, text
//!   and PNG;
//! - [`cli`]: the commands.

pub mod analysis;
pub mod axis;
pub mod bands;
pub mod cli;
pub mod colours;
pub mod font;
pub mod image;
pub mod input;
pub mod mode;
pub mod sheet;
