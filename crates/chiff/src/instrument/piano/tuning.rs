//! What the recipes of the pianos (`tuning/piano`, `tuning/upright`) see of
//! their tables.

use super::kinds::{self, Kind};
use super::strings::{self, Struck};
use super::{fade, render, tables};
use crate::instrument::{PianoKind, PianoPedal};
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

/// How the partials of a piano start and fall; each table is described
/// where chiff holds the grand's, in `piano/tables.rs`.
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

/// The tables of a `kind` of piano.
pub fn tables(kind: PianoKind) -> Tables {
    let kind = kinds::kind(kind);
    Tables {
        level: *kind.level,
        fast: *kind.fast,
        slow: *kind.slow,
        rest: *kind.rest,
        strong: *kind.strong,
        gentle: *kind.gentle,
    }
}

/// How strings fall with the pedal halfway, by key: `fast` and `slow` per s, and the
/// share `rest` that falls slowly.
pub fn halfway() -> Vec<(String, f64)> {
    let brushed = &strings::HALFWAY;
    let curves = [
        ("fast", brushed.fast),
        ("slow", brushed.slow),
        ("rest", brushed.rest),
    ];
    let named = curves.into_iter().flat_map(|(name, curve)| {
        let knots = curve.iter();
        knots.map(move |(key, v)| (format!("{name}.{key}"), *v))
    });
    named.collect()
}

/// The note of a `kind` of piano at `hz`, its pedal up, as [`crate::Renderer`] renders it
/// at `rate` with the seed 0, but by `tables`; its dampers fall shortly before
/// `length` is over.
pub fn note(
    kind: PianoKind,
    tables: &Tables,
    hz: f64,
    emphasis: f64,
    length: Micros,
    rate: u32,
) -> Vec<f32> {
    let kind = Kind {
        level: &tables.level,
        fast: &tables.fast,
        slow: &tables.slow,
        rest: &tables.rest,
        strong: &tables.strong,
        gentle: &tables.gentle,
        ..*kinds::kind(kind)
    };
    let struck = Struck::new(&kind, hz, emphasis, PianoPedal::UP, None, 0, rate);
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
