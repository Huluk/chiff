//! What the grand's recipe (`tuning/piano`) sees of its tables.

use super::kinds::{GRAND, Kind};
use super::strings::{self, Struck};
use super::{fade, render, tables};
use crate::renderer::Scratch;
use crate::time::Micros;

/// The keys of a [`Table`]'s rows.
pub const KEYS: [f64; 10] = tables::KEYS;

/// The numbers of the partials of its columns.
pub const NUMBERS: [f64; 12] = tables::NUMBERS;

/// Where the hammer strikes, as a share of the string.
pub const STRIKE: f64 = strings::STRIKE;

/// A value for each of [`KEYS`] and [`NUMBERS`].
pub type Table = [[f64; NUMBERS.len()]; KEYS.len()];

/// How the partials of the grand start and fall; each table is described
/// where chiff holds it, in `piano/tables.rs`.
#[derive(Debug, Clone, PartialEq)]
pub struct Tables {
    /// The level each starts at.
    pub level: Table,
    /// The logarithm of the faster loss.
    pub fast: Table,
    /// That of the slower.
    pub slow: Table,
    /// Where the slower part starts.
    pub rest: Table,
    /// What an emphasis of 1 adds.
    pub strong: Table,
    /// What an emphasis of -1 adds.
    pub gentle: Table,
}

/// The tables of the grand.
pub fn tables() -> Tables {
    Tables {
        level: tables::LEVEL,
        fast: tables::FAST,
        slow: tables::SLOW,
        rest: tables::REST,
        strong: tables::STRONG,
        gentle: tables::GENTLE,
    }
}

/// The grand's note at `hz`, its pedal up, as [`crate::Renderer`] renders it
/// at `rate` with the seed 0, but by `tables`; its dampers fall shortly before
/// `length` is over.
pub fn note(tables: &Tables, hz: f64, emphasis: f64, length: Micros, rate: u32) -> Vec<f32> {
    let kind = Kind {
        level: &tables.level,
        fast: &tables.fast,
        slow: &tables.slow,
        rest: &tables.rest,
        strong: &tables.strong,
        gentle: &tables.gentle,
        ..GRAND
    };
    let struck = Struck::new(&kind, hz, emphasis, false, 0, rate);
    let mut out = Vec::new();
    render(
        &struck,
        fade(hz),
        length,
        rate,
        &mut Scratch::default(),
        &mut out,
    );
    out
}
