//! The clarinets at pp, mf and ff, as recorded and as chiff plays them.

use crate::{KINDS, Kind, rendered};
use chiff::ClarinetSound;
use chiff_tune::measure::emphasis::{Change, Reading, Rising};
use chiff_tune::measure::scale::Played;
use chiff_tune::{Error, Result};

/// The notes of each kind at pp, mf and ff.
pub(crate) type Dynamics = Vec<(&'static str, [Vec<Played>; 3])>;

/// A clarinet's change grows with Hz.
const READING: Reading = Reading {
    faintest: f64::NEG_INFINITY,
    share: 0.0,
    rising: Rising::Held,
};

/// What emphasis changes in each kind of `dynamics`.
pub(crate) fn changes(dynamics: &Dynamics) -> Result<Vec<Change>> {
    let of = |kind: &Kind| {
        let found = dynamics.iter().find(|(name, _)| *name == kind.name);
        let (_, notes) = found.ok_or_else(|| Error::new(format!("no {}", kind.name)))?;
        Change::measured(
            kind.name,
            kind.anchors,
            std::slice::from_ref(notes),
            READING,
        )
    };
    KINDS.iter().map(of).collect()
}

/// chiff's tables.
pub(crate) fn shipped() -> Vec<Change> {
    let of = |kind: &Kind| {
        let tables = chiff::tuning::clarinet::emphasis(kind.kind);
        Change::shipped(kind.name, kind.anchors, tables)
    };
    KINDS.iter().map(of).collect()
}

/// chiff's own notes at an emphasis of -`at`, 0 and `at`, at every key a kind is
/// recorded at.
pub(crate) fn own(at: f64) -> Result<Dynamics> {
    let of = |kind: &Kind| {
        let notes = |emphasis| {
            let keys = kind.kind.range();
            keys.map(|key| rendered(ClarinetSound::Only(kind.kind), key, emphasis))
                .collect::<Result<Vec<_>>>()
        };
        Ok((kind.name, [notes(-at)?, notes(0.0)?, notes(at)?]))
    };
    KINDS.iter().map(of).collect()
}
