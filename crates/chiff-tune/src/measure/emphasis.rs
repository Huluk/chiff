//! What emphasis changes: how much more or less each partial sounds against
//! the fundamental where a wind is played ff or pp instead of mf, by key
//! and Hz.

use super::held::Held;
use super::scale::{Played, middle};
use crate::inputs::Inputs;
use crate::{Error, Result};
use chiff::tuning::emphasis::{Change as Table, HZ, Row};
use std::fmt::Write;

/// Levels at or below this count as silent, in dB.
const SILENT: f64 = -60.0;

/// The change at an anchor is the median of the notes this near.
const NEAR: u8 = 3;

/// A partial counts towards the [`HZ`] within this many octaves of it, the
/// less the farther.
const WIDTH: f64 = 2.0 / 3.0;

/// How a change is read off the partials.
#[derive(Debug, Clone, Copy)]
pub struct Reading {
    /// Partials fainter than this at mf do not count, in dB against the
    /// loudest.
    pub faintest: f64,
    /// A change at some Hz counts where this share of the notes near a key
    /// have one.
    pub share: f64,
    /// How it is kept from turning back from one Hz to the next, as it seems to
    /// where the highest partials are lost in the noise.
    pub rising: Rising,
}

/// How a row is made to go one way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rising {
    /// Each value at least that before it: for a change that grows with Hz.
    Held,
    /// Values out of order replaced by their mean: for a change nearly the
    /// same at every Hz, whose scatter the largest would overstate.
    Pooled,
}

impl Rising {
    /// `values` in rising order.
    fn of(self, values: &[f64]) -> Vec<f64> {
        // Each its mean and how many values it stands for.
        let mut pools: Vec<(f64, usize)> = Vec::new();
        for &value in values {
            let mut pool = (value, 1);
            while let Some(&(before, count)) = pools.last().filter(|(mean, _)| *mean > pool.0) {
                pools.pop();
                let mean = match self {
                    Rising::Held => before,
                    Rising::Pooled => {
                        let sum = before * count as f64 + pool.0 * pool.1 as f64;
                        sum / (count + pool.1) as f64
                    }
                };
                pool = (mean, count + pool.1);
            }
            pools.push(pool);
        }
        let values = pools.iter().flat_map(|&(mean, count)| vec![mean; count]);
        values.collect()
    }
}

/// The emphasis at which chiff is to sound as recorded at ff, and at its
/// negative as at pp.
pub fn recorded(inputs: &Inputs) -> Result<f64> {
    inputs.adjust("emphasis_recorded")?.number()
}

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
    /// What changes in `kind` from its notes at mf to those at pp and ff, at
    /// its anchors `keys`; each of `takes` against its own mf.
    pub fn measured(
        kind: &'static str,
        keys: &'static [u8],
        takes: &[[Vec<Played>; 3]],
        reading: Reading,
    ) -> Result<Change> {
        Ok(Change {
            kind,
            keys,
            strong: rows(takes.iter().map(|[_, mf, ff]| (ff, mf)), keys, 1.0, reading)?,
            gentle: rows(
                takes.iter().map(|[pp, mf, _]| (pp, mf)),
                keys,
                -1.0,
                reading,
            )?,
        })
    }

    /// chiff's own tables of `kind`, which hold each of `keys`.
    pub fn shipped(
        kind: &'static str,
        keys: &'static [u8],
        (strong, gentle): (&Table, &Table),
    ) -> Change {
        let at = |rows: &Table| {
            let key = |key: &u8| rows.iter().find(|(k, _)| *k == i32::from(*key));
            let rows = keys.iter().map(|k| key(k).expect("its anchors").1);
            rows.collect()
        };
        Change {
            kind,
            keys,
            strong: at(strong),
            gentle: at(gentle),
        }
    }

    /// These changes, `share` as large from `key` up.
    pub fn less_from(&self, key: u8, share: f64) -> Change {
        let less = |rows: &[Row]| {
            let rows = self.keys.iter().zip(rows);
            let rows = rows.map(|(&k, row)| match k >= key {
                true => row.map(|db| db * share + 0.0),
                false => *row,
            });
            rows.collect()
        };
        Change {
            strong: less(&self.strong),
            gentle: less(&self.gentle),
            ..*self
        }
    }

    /// These changes, recorded at an emphasis of `at`, at one of 1.
    pub fn at_full(&self, at: f64) -> Change {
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
    pub fn fields(&self, prefix: &str) -> Vec<(String, f64)> {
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
    pub fn lines(&self) -> String {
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
pub fn head() -> String {
    let hz = HZ.map(|hz| hz.to_string()).join("\t");
    format!("emphasis\tkind\tkey\t{hz}\n")
}

/// How much louder the partials of `note` around each of [`HZ`] are than
/// those of `plain` at the same key, in dB, both against their fundamental;
/// None where `plain` has none above `faintest`. A partial that sank into the noise counts as
/// silent.
fn change(note: &Held, plain: &Held, faintest: f64) -> Option<[Option<f64>; HZ.len()]> {
    let (first, plain_first) = ((*note.levels.first()?)?, (*plain.levels.first()?)?);
    let power = |db: f64| 10f64.powf(db / 10.0);
    Some(HZ.map(|at| {
        let (mut own, mut before) = (0.0, 0.0);
        for (n, level) in plain.levels.iter().enumerate().skip(1) {
            let away = ((n + 1) as f64 * plain.hz / at).log2().abs() / WIDTH;
            let (Some(level), true) = (level.filter(|db| *db >= faintest), away < 1.0) else {
                continue;
            };
            let found = note.levels.get(n).copied().flatten().unwrap_or(SILENT);
            own += (1.0 - away) * power(found.max(SILENT) - first);
            before += (1.0 - away) * power(level - plain_first);
        }
        (before > 0.0).then(|| 10.0 * (own / before).log10())
    }))
}

/// The change at `keys` from the second to the first notes of each of `takes`: the medians of the notes
/// near each, evened with those of the keys beside it, and never turning back
/// from one Hz to the next;
/// `sign` 1 where it is to brighten, -1 where to dull.
fn rows<'a>(
    takes: impl Iterator<Item = (&'a Vec<Played>, &'a Vec<Played>)>,
    keys: &[u8],
    sign: f64,
    reading: Reading,
) -> Result<Vec<Row>> {
    let mut changes = Vec::new();
    for (notes, plain) in takes {
        for note in notes {
            for before in plain.iter().filter(|p| p.key == note.key) {
                changes.extend(
                    change(&note.held, &before.held, reading.faintest).map(|row| (note.key, row)),
                );
            }
        }
    }
    let medians: Vec<[Option<f64>; HZ.len()]> = keys
        .iter()
        .map(|key| {
            let near = changes.iter().filter(|(k, _)| k.abs_diff(*key) <= NEAR);
            let near: Vec<_> = near.collect();
            std::array::from_fn(|i| {
                let found: Vec<f64> = near.iter().filter_map(|(_, row)| row[i]).collect();
                let enough = found.len() as f64 >= reading.share * near.len() as f64;
                enough.then(|| middle(found)).flatten()
            })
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
            let mut last = *lowest.ok_or_else(none)?;
            let filled = row.map(|db| {
                last = db.unwrap_or(last);
                sign * last
            });
            let rising = reading.rising.of(&filled);
            // Not -0.
            Ok(std::array::from_fn(|i| {
                (sign * rising[i].max(0.0)).round() + 0.0
            }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::scale::hz_of;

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

    const HELD: Reading = Reading {
        faintest: f64::NEG_INFINITY,
        share: 0.0,
        rising: Rising::Held,
    };

    #[test]
    fn a_row_is_made_to_rise() {
        let values = [1.0, 4.0, 2.0, 3.0, 9.0, 5.0];
        let held = Rising::Held.of(&values);
        assert_eq!(held, [1.0, 4.0, 4.0, 4.0, 9.0, 9.0]);
        let pooled = Rising::Pooled.of(&values);
        assert_eq!(pooled, [1.0, 3.0, 3.0, 3.0, 7.0, 7.0]);
    }

    #[test]
    fn a_faint_partial_does_not_count() {
        let plain = notes([0.0, -10.0, -10.0, -10.0, -50.0, -50.0].map(Some));
        let louder = notes([0.0, -4.0, -4.0, -4.0, -20.0, -20.0].map(Some));
        let reading = Reading {
            faintest: -45.0,
            ..HELD
        };
        let rows = rows([(&louder, &plain)].into_iter(), &[65], 1.0, reading).unwrap();
        assert!(rows.iter().flatten().all(|&db| db == 6.0), "{rows:?}");
    }

    #[test]
    fn reads_a_change_against_the_fundamental() {
        let plain = notes([-3.0, -10.0, 0.0, -20.0, -20.0, -20.0].map(Some));
        let louder = notes([-9.0, -10.0, 0.0, -20.0, -20.0, -20.0].map(Some));
        let rows = rows([(&louder, &plain)].into_iter(), &[65, 74], 1.0, HELD).unwrap();
        assert!(rows.iter().flatten().all(|&db| db == 6.0), "{rows:?}");
    }

    #[test]
    fn a_partial_lost_in_the_noise_counts_as_silent() {
        let plain = notes([0.0, -10.0, -10.0, -20.0, -20.0, -20.0].map(Some));
        let mut levels = [0.0, -10.0, -10.0, -20.0, -20.0, -20.0].map(Some);
        levels[3..].fill(None);
        let rows = rows([(&notes(levels), &plain)].into_iter(), &[65], -1.0, HELD).unwrap();
        let last = rows[0][HZ.len() - 1];
        assert!(last <= -35.0 && rows[0][0] == 0.0, "{rows:?}");
        assert!(rows[0].is_sorted_by(|a, b| a >= b), "{rows:?}");
    }
}
