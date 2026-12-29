//! What emphasis changes: how much more or less each partial sounds against
//! the fundamental where a clarinet is played ff or pp instead of mf, by key
//! and Hz.

use crate::{KINDS, Kind, Played, SILENT, middle, rendered};
use chiff::ClarinetSound;
use chiff::tuning::clarinet::{HZ, Row, Rows};
use chiff_tune::inputs::Inputs;
use chiff_tune::measure::held::Held;
use chiff_tune::{Error, Result};
use std::fmt::Write;

/// The change at an anchor is the median of the notes this near.
const NEAR: u8 = 3;

/// A partial counts towards the [`HZ`] within this many octaves of it, the
/// less the farther.
const WIDTH: f64 = 2.0 / 3.0;

/// The emphasis at which chiff is to sound as recorded at ff, and at its
/// negative as at pp.
pub(crate) fn recorded(inputs: &Inputs) -> Result<f64> {
    inputs.adjust("emphasis_recorded")?.number()
}

/// The notes of each kind at pp, mf and ff.
pub(crate) type Dynamics = Vec<(&'static str, [Vec<Played>; 3])>;

/// What is added to the partials of one kind where it is played strongly and
/// gently, at its anchors.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    kind: &'static str,
    keys: &'static [u8],
    strong: Vec<Row>,
    gentle: Vec<Row>,
}

impl Change {
    /// These changes, recorded at an emphasis of `at`, at one of 1.
    pub(crate) fn at_full(&self, at: f64) -> Change {
        let farther = |rows: &[Row]| {
            let rows = rows.iter().map(|row| row.map(|db| (db / at).round() + 0.0));
            rows.collect()
        };
        Change {
            strong: farther(&self.strong),
            gentle: farther(&self.gentle),
            ..*self
        }
    }

    /// `<strong or gentle>.<kind>.<key>.<Hz>`, after `prefix`.
    pub(crate) fn fields(&self, prefix: &str) -> Vec<(String, f64)> {
        let mut fields = Vec::new();
        for (name, rows) in [("strong", &self.strong), ("gentle", &self.gentle)] {
            for (key, row) in self.keys.iter().zip(rows) {
                for (hz, db) in HZ.iter().zip(row) {
                    let field = format!("{prefix}{name}.{}.{key}.{hz}", self.kind);
                    fields.push((field, *db));
                }
            }
        }
        fields
    }

    /// Its lines of the emitted table.
    pub(crate) fn lines(&self) -> String {
        let mut text = String::new();
        for (name, rows) in [("strong", &self.strong), ("gentle", &self.gentle)] {
            for (key, row) in self.keys.iter().zip(rows) {
                let _ = write!(text, "{name}\t{}\t{key}", self.kind);
                for db in row {
                    let _ = write!(text, "\t{db}");
                }
                text.push('\n');
            }
        }
        text
    }
}

/// The head of the emitted table.
pub(crate) fn head() -> String {
    let hz = HZ.map(|hz| hz.to_string()).join("\t");
    format!("emphasis\tkind\tkey\t{hz}\n")
}

/// How much louder the partials of `note` around each of [`HZ`] are than
/// those of `plain` at the same key, in dB, both against their fundamental;
/// None where `plain` has none. A partial that sank into the noise counts as
/// silent.
fn change(note: &Held, plain: &Held) -> Option<[Option<f64>; HZ.len()]> {
    let (first, plain_first) = ((*note.levels.first()?)?, (*plain.levels.first()?)?);
    let power = |db: f64| 10f64.powf(db / 10.0);
    Some(HZ.map(|at| {
        let (mut own, mut before) = (0.0, 0.0);
        for (n, level) in plain.levels.iter().enumerate().skip(1) {
            let away = ((n + 1) as f64 * plain.hz / at).log2().abs() / WIDTH;
            let (Some(level), true) = (level, away < 1.0) else {
                continue;
            };
            let found = note.levels.get(n).copied().flatten().unwrap_or(SILENT);
            own += (1.0 - away) * power(found.max(SILENT) - first);
            before += (1.0 - away) * power(level - plain_first);
        }
        (before > 0.0).then(|| 10.0 * (own / before).log10())
    }))
}

/// The change from `plain` to `notes` at `keys`: the medians of the notes
/// near each, evened with those of the keys beside it, and never turning back
/// from one Hz to the next, as the highest partials are lost in the noise;
/// `sign` 1 where it is to brighten, -1 where to dull.
fn rows(notes: &[Played], plain: &[Played], keys: &[u8], sign: f64) -> Result<Vec<Row>> {
    let mut changes = Vec::new();
    for note in notes {
        for before in plain.iter().filter(|p| p.key == note.key) {
            changes.extend(change(&note.held, &before.held).map(|row| (note.key, row)));
        }
    }
    let medians: Vec<[Option<f64>; HZ.len()]> = keys
        .iter()
        .map(|key| {
            let near = changes.iter().filter(|(k, _)| k.abs_diff(*key) <= NEAR);
            let near: Vec<_> = near.collect();
            std::array::from_fn(|i| middle(near.iter().filter_map(|(_, row)| row[i]).collect()))
        })
        .collect();
    let evened = |k: usize, i: usize| {
        let own = medians[k][i]?;
        let beside = |k: Option<usize>| {
            let row = k.and_then(|k| medians.get(k));
            row.and_then(|row| row[i]).unwrap_or(own)
        };
        Some((beside(k.checked_sub(1)) + 2.0 * own + beside(Some(k + 1))) / 4.0)
    };
    (0..keys.len())
        .map(|k| {
            let row: [Option<f64>; HZ.len()] = std::array::from_fn(|i| evened(k, i));
            let lowest = row.iter().flatten().next();
            let none = || Error::new(format!("no change measured near {}", keys[k]));
            let mut last = sign * lowest.ok_or_else(none)?;
            Ok(row.map(|db| {
                last = f64::max(last, db.map_or(last, |db| sign * db)).max(0.0);
                // Not -0.
                (sign * last).round() + 0.0
            }))
        })
        .collect()
}

/// What emphasis changes in each kind of `dynamics`.
pub(crate) fn changes(dynamics: &Dynamics) -> Result<Vec<Change>> {
    let of = |kind: &Kind| {
        let found = dynamics.iter().find(|(name, _)| *name == kind.name);
        let (_, [pp, mf, ff]) = found.ok_or_else(|| Error::new(format!("no {}", kind.name)))?;
        Ok(Change {
            kind: kind.name,
            keys: kind.anchors,
            strong: rows(ff, mf, kind.anchors, 1.0)?,
            gentle: rows(pp, mf, kind.anchors, -1.0)?,
        })
    };
    KINDS.iter().map(of).collect()
}

/// chiff's tables.
pub(crate) fn shipped() -> Vec<Change> {
    let of = |kind: &Kind| {
        let (strong, gentle) = chiff::tuning::clarinet::emphasis(kind.kind);
        let at = |rows: &Rows| {
            let key = |key: &u8| rows.iter().find(|(k, _)| *k == i32::from(*key));
            let rows = kind.anchors.iter().map(|k| key(k).expect("its anchors").1);
            rows.collect()
        };
        Change {
            kind: kind.name,
            keys: kind.anchors,
            strong: at(strong),
            gentle: at(gentle),
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hz_of;

    /// Notes of six harmonics at `levels`, from C4 up two octaves.
    fn notes(levels: [Option<f64>; 6]) -> Vec<Played> {
        let note = |key| Played {
            key,
            held: Held {
                hz: hz_of(key),
                levels: levels.to_vec(),
                noise_db: -40.0,
                rise_ms: Some(50.0),
                onsets_ms: vec![Some(0.0); 6],
            },
        };
        (60..84).map(note).collect()
    }

    #[test]
    fn reads_a_change_against_the_fundamental() {
        let plain = notes([-3.0, -10.0, 0.0, -20.0, -20.0, -20.0].map(Some));
        let louder = notes([-9.0, -10.0, 0.0, -20.0, -20.0, -20.0].map(Some));
        let rows = rows(&louder, &plain, &[65, 74], 1.0).unwrap();
        assert!(rows.iter().flatten().all(|&db| db == 6.0), "{rows:?}");
    }

    #[test]
    fn a_partial_lost_in_the_noise_counts_as_silent() {
        let plain = notes([0.0, -10.0, -10.0, -20.0, -20.0, -20.0].map(Some));
        let mut levels = [0.0, -10.0, -10.0, -20.0, -20.0, -20.0].map(Some);
        levels[3..].fill(None);
        let rows = rows(&notes(levels), &plain, &[65], -1.0).unwrap();
        let last = rows[0][HZ.len() - 1];
        assert!(last <= -35.0 && rows[0][0] == 0.0, "{rows:?}");
        assert!(rows[0].is_sorted_by(|a, b| a >= b), "{rows:?}");
    }
}
