//! chiff's tables of the grand (`piano/tables.rs`), fitted: how each partial
//! starts and falls, over the keys and the numbers of the partials.
//!
//! What the pianos' notes measure is gathered in a table each, their mean
//! taken and smoothed over the keys. A note rendered by these does not measure
//! as they say, as its strings beat and its partials reach into each other: in
//! three rounds the levels and losses are moved by what chiff's own notes
//! miss.

use crate::notes::{self, AT, GRANDS, decibels, power, whole};
use chiff::PianoKind;
use chiff::tuning::piano::{self as tuning, KEYS, NUMBERS, STRIKE, Table, Tables};
use chiff_tune::measure::plucked::{Fall, Plucked, TIMES};
use chiff_tune::{Error, Result};
use std::f64::consts::PI;
use std::fmt::Write;
use std::ops::RangeInclusive;

/// Which layers of each grand count as mezzo-forte, and how much: of the
/// levels, as the two Steinways B were recorded evenly over all keys.
const PLAIN: [(&str, RangeInclusive<u8>, f64); 4] = [
    ("iowa", 2..=2, 2.0),
    ("steinway", 3..=3, 2.0),
    ("yamaha", 7..=9, 1.0),
    ("kawai", 2..=3, 1.0),
];

/// The layers whose partials stand clear for long enough to see them fall.
const FALLING: [(&str, RangeInclusive<u8>, f64); 4] = [
    ("iowa", 2..=3, 1.0),
    ("steinway", 2..=4, 1.0),
    ("yamaha", 6..=16, 1.0),
    ("kawai", 3..=4, 1.0),
];

/// How far the change from mezzo-forte to fortissimo counts: the Kawai's
/// is 14 dB, the others' about 11.
const KAWAI: f64 = 11.0 / 14.0;

/// Rounds of correction, and how much of what is missing each adds.
const ROUNDS: usize = 3;
const SHARE: f64 = 0.8;

/// The most a round adds, in dB and to the logarithm of the loss.
const MOST: (f64, f64) = (12.0, 0.7);

/// chiff's own keys measured.
const OWN: std::ops::Range<u8> = 21..108;

/// Partials are gathered up to here, in Hz.
const TOP: f64 = 11_500.0;

/// No level lies lower, in dB, and how fast they go on falling beyond the
/// highest partial measured, in dB per octave.
const LOWEST: f64 = -95.0;
const FALLS_ON: f64 = 14.0;

const EMPTY: Table = [[f64::NAN; NUMBERS.len()]; KEYS.len()];
const ZERO: Table = [[0.0; NUMBERS.len()]; KEYS.len()];

/// A value measured on partial `2^octave` of `key`; NaN counts for nothing.
struct Point {
    key: f64,
    octave: f64,
    value: f64,
}

/// How far points count for a place of the table: over the keys and over the
/// octaves of the partials' numbers.
type Reach = (f64, f64);

/// The mean of the finite of `values`; NaN of none.
fn mean(values: impl Iterator<Item = f64>) -> f64 {
    let (sum, count) = values
        .filter(|v| v.is_finite())
        .fold((0.0, 0.0), |(sum, count), v| (sum + v, count + 1.0));
    sum / count
}

/// The middle of the finite of `values`, between the two of an even count;
/// NaN of none.
fn middle(values: &[f64]) -> f64 {
    let mut values: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    values.sort_by(f64::total_cmp);
    match values.len() {
        0 => f64::NAN,
        n => (values[(n - 1) / 2] + values[n / 2]) / 2.0,
    }
}

/// `f` of each place, by row and column.
fn each(f: impl Fn(usize, usize) -> f64) -> Table {
    let mut table = EMPTY;
    for (i, row) in table.iter_mut().enumerate() {
        for (j, value) in row.iter_mut().enumerate() {
            *value = f(i, j);
        }
    }
    table
}

/// The weighted median of `points` around each place; NaN where they weigh no
/// more than `least` of the partial's number.
fn gathered(points: &[Point], reach: Reach, least: impl Fn(f64) -> f64) -> Table {
    let mut points: Vec<&Point> = points.iter().filter(|p| p.value.is_finite()).collect();
    points.sort_by(|a, b| a.value.total_cmp(&b.value));
    each(|i, j| {
        let (key, n) = (KEYS[i], NUMBERS[j]);
        if n * 440.0 * 2f64.powf((key - 69.0) / 12.0) > TOP {
            return f64::NAN;
        }
        let weight = |p: &&&Point| {
            let (keys, octaves) = ((p.key - key) / reach.0, (p.octave - n.log2()) / reach.1);
            (-0.5 * (keys * keys + octaves * octaves)).exp()
        };
        let weights: Vec<f64> = points.iter().map(|p| weight(&p)).collect();
        let whole: f64 = weights.iter().sum();
        if whole <= least(n) {
            return f64::NAN;
        }
        let mut sum = 0.0;
        let half = points.iter().zip(&weights).find(|(_, w)| {
            sum += *w;
            sum >= whole / 2.0
        });
        half.map_or(f64::NAN, |(p, _)| p.value)
    })
}

/// The values `of` finds on the partials of `notes`, gathered; how much has to
/// be there, `least`, is less for the first two partials, an octave from the
/// next.
fn surface<'a>(
    notes: impl Iterator<Item = &'a Plucked>,
    of: impl Fn(&Plucked) -> Vec<f64>,
    least: f64,
) -> Table {
    let points: Vec<Point> = notes
        .flat_map(|note| {
            let key = f64::from(note.key);
            of(note)
                .into_iter()
                .enumerate()
                .map(move |(i, value)| Point {
                    key,
                    octave: (i as f64 + 1.0).log2(),
                    value,
                })
        })
        .collect();
    gathered(&points, (3.5, 0.16), |n| {
        least * if n > 2.0 { 1.0 } else { 0.4 }
    })
}

/// The places before and after each row's gaps joined by straight lines, held
/// beyond the ends.
fn filled(table: &Table) -> Table {
    each(|i, j| {
        let row = &table[i];
        let before = (0..=j).rev().find(|&k| row[k].is_finite());
        let after = (j..row.len()).find(|&k| row[k].is_finite());
        match (before, after) {
            (Some(a), Some(b)) if a < b => {
                row[a] + (row[b] - row[a]) * (j - a) as f64 / (b - a) as f64
            }
            (Some(k), _) | (None, Some(k)) => row[k],
            (None, None) => f64::NAN,
        }
    })
}

/// Each place half its own and half the mean of its neighbours over the keys.
fn smoothed(table: &Table) -> Table {
    each(|i, j| {
        let own = table[i][j];
        let near = [i.checked_sub(1), Some(i + 1)];
        let near = near.into_iter().flatten().filter_map(|i| table.get(i));
        let near = mean(near.map(|row| row[j]));
        if near.is_finite() && own.is_finite() {
            (own + near) / 2.0
        } else {
            own
        }
    })
}

/// The level of each partial of `note` against all of them, just under the
/// noise around it where it does not stand out. In the bass those the hammer's
/// place leaves out are NaN.
fn levels(note: &Plucked) -> Vec<f64> {
    let whole = whole(note);
    let of = |(i, p): (usize, &chiff_tune::measure::plucked::Partial)| {
        let level = p.levels[AT].unwrap_or(f64::NAN);
        let between = p.between[AT].unwrap_or(f64::NAN);
        let level = if level > between + 3.0 {
            level
        } else {
            between - 1.0
        };
        let left_out = (PI * (i as f64 + 1.0) * STRIKE).sin().abs() < 0.35;
        if note.key <= 60 && left_out {
            f64::NAN
        } else {
            level - whole
        }
    };
    note.partials.iter().enumerate().map(of).collect()
}

fn falls(note: &Plucked, of: impl Fn(&Fall) -> f64) -> Vec<f64> {
    let partials = note.partials.iter();
    partials
        .map(|p| p.fall.as_ref().map_or(f64::NAN, &of))
        .collect()
}

/// The logarithm of the loss over the first 15 dB.
fn losses(note: &Plucked) -> Vec<f64> {
    falls(note, |f| f.loss().ln())
}

/// How the levels change from `plain` to `other`, notes of one key, against the
/// change of the lowest partials.
fn change(plain: &Plucked, other: &Plucked) -> Vec<f64> {
    let clear = |p: &chiff_tune::measure::plucked::Partial| match (p.levels[AT], p.between[AT]) {
        (Some(level), Some(between)) if level > between + 4.0 => level,
        _ => f64::NAN,
    };
    let both = other.partials.iter().zip(&plain.partials);
    let changes: Vec<f64> = both.map(|(a, b)| clear(a) - clear(b)).collect();
    let lowest = if plain.key > 45 { 3 } else { 5 };
    let lowest = middle(&changes[..lowest.min(changes.len())]);
    changes.iter().map(|c| c - lowest).collect()
}

/// What the recordings measure.
struct Targets {
    /// The level of the partials at `TIMES[AT]`.
    level: Table,
    /// The logarithm of the loss over the first 15 dB, and of the slower part's.
    loss: Table,
    slow: Table,
    /// Where the slower part starts.
    rest: Table,
    strong: Table,
    gentle: Table,
}

/// What is added to the level and the loss, so that chiff's notes measure as
/// the recordings.
struct Correction {
    level: Table,
    loss: Table,
}

impl Targets {
    /// Those of `notes`, each with its piano, the pedal up.
    fn of(notes: &[(&str, &Plucked)]) -> Targets {
        let over = |pianos: &[(&str, RangeInclusive<u8>, f64)],
                    of: &dyn Fn(&Plucked) -> Vec<f64>| {
            let tables: Vec<(Table, f64)> = pianos
                .iter()
                .map(|(piano, layers, weight)| {
                    let own = notes
                        .iter()
                        .filter(|(name, note)| name == piano && layers.contains(&note.layer))
                        .map(|(_, note)| *note);
                    (surface(own, of, 2.5), *weight)
                })
                .collect();
            smoothed(&each(|i, j| {
                let heard = tables.iter().filter(|(t, _)| t[i][j].is_finite());
                let (sum, weights) = heard.fold((0.0, 0.0), |(sum, weights), (t, w)| {
                    (sum + w * t[i][j], weights + w)
                });
                sum / weights
            }))
        };
        let changed = |gentle: bool| {
            let tables: Vec<Table> = GRANDS
                .iter()
                .map(|(piano, layers)| {
                    let times = if *piano == "kawai" && !gentle {
                        KAWAI
                    } else {
                        1.0
                    };
                    let to = layers[if gentle { 0 } else { 2 }];
                    let of = |layer| {
                        let own = notes.iter().filter(move |(name, _)| name == piano);
                        own.map(|(_, note)| *note).filter(move |n| n.layer == layer)
                    };
                    let mut points = Vec::new();
                    for plain in of(layers[1]) {
                        for other in of(to).filter(|n| n.key == plain.key) {
                            let changes = change(plain, other).into_iter().enumerate();
                            points.extend(changes.map(|(i, change)| Point {
                                key: f64::from(plain.key),
                                octave: (i as f64 + 1.0).log2(),
                                value: times * change,
                            }));
                        }
                    }
                    gathered(&points, (5.0, 0.25), |_| 1.5)
                })
                .collect();
            each(|i, j| mean(tables.iter().map(|t| t[i][j])))
        };
        Targets {
            level: over(&PLAIN, &levels),
            loss: over(&FALLING, &losses),
            slow: over(&FALLING, &|note| {
                falls(note, |f| match f.rest < -1.0 {
                    true => f.slow.max(0.05).ln(),
                    false => f64::NAN,
                })
            }),
            rest: over(&FALLING, &|note| {
                falls(note, |f| match f.rest < 0.0 {
                    true => f.rest.max(-30.0),
                    false => f64::NAN,
                })
            }),
            strong: changed(false),
            gentle: changed(true),
        }
    }

    /// The tables by which notes come to measure as this, `correction` added.
    fn tables(&self, correction: &Correction) -> Tables {
        let mut level = filled(&self.level);
        for (row, measured) in level.iter_mut().zip(&self.level) {
            let last = measured.iter().rposition(|v| v.is_finite());
            for j in last.map_or(row.len(), |last| last + 1)..row.len() {
                let on = row[j - 1] - FALLS_ON * (NUMBERS[j] / NUMBERS[j - 1]).log2();
                row[j] = on.max(LOWEST);
            }
        }
        let (loss, slow, rest) = (filled(&self.loss), filled(&self.slow), filled(&self.rest));
        let fast = each(|i, j| {
            let loss = (loss[i][j] + correction.loss[i][j]).exp();
            faster(loss, slow[i][j].exp(), rest[i][j])
        });
        let level = each(|i, j| {
            let share = power(rest[i][j]);
            let left = |loss: f64| (-2.0 * loss * TIMES[AT]).exp();
            let left = (1.0 - share) * left(fast[i][j]) + share * left(slow[i][j].exp());
            level[i][j] + correction.level[i][j] - decibels(left)
        });
        let round = |table: &Table, digits: i32| {
            let ten = 10f64.powi(digits);
            each(|i, j| (table[i][j] * ten).round() / ten + 0.0)
        };
        let fast = each(|i, j| fast[i][j].ln());
        Tables {
            level: round(&level, 1),
            fast: round(&fast, 2),
            slow: round(&slow, 2),
            rest: round(&rest, 1),
            strong: round(&emphasised(&self.strong, 1.0, 24.0), 1),
            gentle: round(&emphasised(&self.gentle, -1.0, 32.0), 1),
        }
    }
}

/// The loss of the faster part of a partial that falls by its first 15 dB at
/// `loss`, the slower part losing `slow` from `rest` dB on.
fn faster(loss: f64, slow: f64, rest: f64) -> f64 {
    let (mut low, mut high) = (loss / 2.0, 60.0);
    for _ in 0..40 {
        let fast = f64::sqrt(low * high);
        let fall = Fall {
            from: 0.0,
            fast,
            slow,
            rest,
            beats: 0.0,
        };
        if fall.loss() < loss {
            low = fast;
        } else {
            high = fast;
        }
    }
    low.max(1.02 * slow)
}

/// `changes` as an emphasis of the `sign` adds them: from C4 up against the
/// fundamental, never less for a higher partial, at most `most`.
fn emphasised(changes: &Table, sign: f64, most: f64) -> Table {
    let table = filled(&smoothed(&each(|i, j| {
        let first = changes[i][0];
        let share = ((KEYS[i] - 40.0) / 16.0).clamp(0.0, 1.0);
        let first = if first.is_finite() { first } else { 0.0 };
        changes[i][j] - share * first
    })));
    let mut table = each(|i, j| {
        let up_to = table[i][..=j].iter();
        up_to.fold(0.0, |most: f64, v| most.max(sign * v))
    });
    // The highest keys hardly stand over their noise.
    for i in KEYS.len() - 2..KEYS.len() {
        for j in 0..NUMBERS.len() {
            table[i][j] = table[i][j].max(0.8 * table[i - 1][j]);
        }
    }
    each(|i, j| sign * table[i][j].min(most))
}

/// chiff's own notes on every other key by `tables`, measured.
fn own(tables: &Tables) -> Result<Vec<Plucked>> {
    const THREADS: u8 = 4;
    let of = |first: u8| -> Result<Vec<Plucked>> {
        (OWN.start + 2 * first..OWN.end)
            .step_by(2 * usize::from(THREADS))
            .map(|key| {
                let hz = notes::hz_of(key);
                let samples = tuning::note(
                    PianoKind::Grand,
                    tables,
                    hz,
                    0.0,
                    notes::LENGTH,
                    notes::OWN_RATE,
                );
                notes::measured(&notes::own_audio(&samples, notes::OWN_RATE), key)
            })
            .collect()
    };
    std::thread::scope(|scope| {
        let threads: Vec<_> = (0..THREADS).map(|t| scope.spawn(move || of(t))).collect();
        let mut notes = Vec::new();
        for thread in threads {
            notes.extend(thread.join().expect("measuring does not panic")?);
        }
        Ok(notes)
    })
}

/// The tables fitted to `notes`, each with its piano, the pedal up.
pub fn fitted(notes: &[(&str, &Plucked)]) -> Result<Tables> {
    if let Some((piano, _)) = GRANDS
        .iter()
        .find(|(piano, _)| !notes.iter().any(|(name, _)| name == piano))
    {
        return Err(Error::new(format!("no notes of {piano}")));
    }
    let targets = Targets::of(notes);
    let mut correction = Correction {
        level: ZERO,
        loss: ZERO,
    };
    for _ in 0..ROUNDS {
        let own = own(&targets.tables(&correction))?;
        let missing =
            |added: &Table, target: &Table, of: &dyn Fn(&Plucked) -> Vec<f64>, most: f64| {
                let own = surface(own.iter(), of, 0.8);
                each(|i, j| {
                    let missing: f64 = target[i][j] - own[i][j];
                    let missing = if missing.is_finite() { missing } else { 0.0 };
                    added[i][j] + SHARE * missing.clamp(-most, most)
                })
            };
        correction = Correction {
            level: missing(&correction.level, &targets.level, &levels, MOST.0),
            loss: missing(&correction.loss, &targets.loss, &losses, MOST.1),
        };
    }
    Ok(targets.tables(&correction))
}

const NAMES: [&str; 6] = ["level", "fast", "slow", "rest", "strong", "gentle"];

fn named(tables: &Tables) -> [&Table; 6] {
    [
        &tables.level,
        &tables.fast,
        &tables.slow,
        &tables.rest,
        &tables.strong,
        &tables.gentle,
    ]
}

/// The name of the value of `table` for partial `n` of `key`.
fn field(table: &str, key: f64, n: f64) -> String {
    format!("table.{table}.{key}.{n}")
}

/// All values of `tables`, named.
pub fn fields(tables: &Tables) -> Vec<(String, f64)> {
    let mut fields = Vec::new();
    for (name, table) in NAMES.iter().zip(named(tables)) {
        for (key, row) in KEYS.iter().zip(table) {
            for (n, value) in NUMBERS.iter().zip(row) {
                fields.push((field(name, *key, *n), *value));
            }
        }
    }
    fields
}

/// The tables in the recipe's output `text`, as they stand in chiff's
/// `piano/tables.rs`.
pub fn source(text: &str) -> Result<String> {
    let value = |name: String| {
        let line = text.lines().filter_map(|l| l.split_once('\t'));
        let found = line.into_iter().find(|(field, _)| *field == name);
        found
            .and_then(|(_, value)| value.parse::<f64>().ok())
            .ok_or_else(|| Error::new(format!("no value of {name}")))
    };
    let mut source = String::new();
    for name in NAMES {
        let digits = if matches!(name, "fast" | "slow") {
            2
        } else {
            1
        };
        let _ = writeln!(
            source,
            "pub(super) const {}: Table = [",
            name.to_uppercase()
        );
        for key in KEYS {
            let row: Result<Vec<String>> = NUMBERS
                .iter()
                .map(|n| Ok(format!("{:.digits$}", value(field(name, key, *n))?)))
                .collect();
            let _ = writeln!(source, "    [\n        {},\n    ],", row?.join(", "));
        }
        source += "];\n";
    }
    Ok(source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chiff::{Instrument, Micros, Note, Piano, Renderer, Sound};

    /// The recipe corrects what a caller of chiff hears.
    #[test]
    fn renders_as_chiff() {
        for (key, emphasis) in [(33, 0.0), (60, 1.0), (95, -1.0)] {
            let (hz, length) = (notes::hz_of(key), Micros(700_000));
            let note = Note::new(Instrument::Piano(Piano::default()), hz, length);
            let sound = Sound::Note(note.emphasis(emphasis));
            let theirs = Renderer::new(48_000).unwrap().render(&sound).unwrap();
            let own = tuning::note(
                PianoKind::Grand,
                &tuning::tables(PianoKind::Grand),
                hz,
                emphasis,
                length,
                48_000,
            );
            // Until the dampers fall.
            assert!(own[..24_000] == theirs.samples[..24_000], "{key}");
        }
    }

    /// The text for chiff, of the tables chiff has, is what chiff has.
    #[test]
    fn writes_chiffs_source() {
        let shipped = include_str!("../../../crates/chiff/src/instrument/piano/tables.rs");
        let lines = fields(&tuning::tables(PianoKind::Grand))
            .into_iter()
            .map(|(name, value)| format!("{name}\t{value}\n"));
        let source = source(&lines.collect::<String>()).unwrap();
        for table in source.split_inclusive("];\n") {
            assert!(shipped.contains(table), "{table}");
        }
        assert!(super::source("table.level.24.1\t0\n").is_err());
    }

    #[test]
    fn gathers_by_weight() {
        let point = |key, n: f64, value| Point {
            key,
            octave: n.log2(),
            value,
        };
        let points = [
            point(24.0, 1.0, 5.0),
            point(24.0, 1.0, 7.0),
            point(24.0, 1.0, 9.0),
            point(24.0, 1.0, f64::NAN),
            point(90.0, 1.0, 100.0),
        ];
        let table = gathered(&points, (3.5, 0.16), |_| 0.8);
        assert_eq!((table[0][0], table[8][0]), (7.0, 100.0));
        assert!(table[0][1].is_nan() && table[4][0].is_nan());
    }

    #[test]
    fn fills_and_smooths() {
        let mut table = EMPTY;
        (table[0][1], table[0][3]) = (2.0, 4.0);
        table[1][3] = 8.0;
        let full = filled(&table);
        assert_eq!(full[0][..5], [2.0, 2.0, 3.0, 4.0, 4.0]);
        assert!(full[2][0].is_nan());
        let smooth = smoothed(&table);
        assert_eq!((smooth[0][1], smooth[0][3], smooth[1][3]), (2.0, 6.0, 6.0));
    }

    /// The two parts together lose as much as asked for.
    #[test]
    fn finds_the_faster_part() {
        for (loss, slow, rest) in [(2.0, 0.3, -20.0), (8.0, 2.0, -16.0)] {
            let fast = faster(loss, slow, rest);
            let fall = Fall {
                from: 0.0,
                fast,
                slow,
                rest,
                beats: 0.0,
            };
            assert!((fall.loss() / loss - 1.0).abs() < 1e-6, "{fall:?}");
        }
        assert_eq!(faster(1.0, 3.0, -12.0), 1.02 * 3.0);
    }

    #[test]
    fn emphasis_never_turns_back() {
        let mut changes = EMPTY;
        changes[6][..4].copy_from_slice(&[1.0, 4.0, 3.0, 40.0]);
        let strong = emphasised(&changes, 1.0, 24.0);
        assert_eq!(strong[6][..5], [0.0, 3.0, 3.0, 24.0, 24.0]);
    }
}
