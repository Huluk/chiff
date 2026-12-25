//! The fit of the tables of partials to recordings: how loud each partial
//! starts, how its two parts fall and what emphasis adds. chiff's own notes
//! are rendered with the tables found so far, measured as the recordings are,
//! and the tables corrected by what they are off, in rounds. It writes only
//! into the cache: a table goes into chiff by hand.

mod decay;
mod grid;
mod strength;

use self::decay::{Curves, Falls};
use self::grid::{COLUMNS, Line, POINTS, ROWS, Reading, bend, follow, hz_of, point, smooth};
use crate::notes::{Held, RATE};
use chiff::tuning::{
    PIANO_KEYS as KEYS, PIANO_NUMBERS as NUMBERS, PianoTable, PianoTables, piano_note, piano_tables,
};
use chiff::{Micros, PianoKind};
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::plucked::{self, Plucked, TIMES};
use chiff_tune::provenance::{self, Purpose};
use chiff_tune::recipe::{self, Recipe};
use chiff_tune::{Error, Result, Workspace};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// The time levels are compared at, 0.1 s after the strike.
const AT: usize = 2;

type Note = Plucked;

/// One piano recorded, and how its strokes are read.
#[derive(Debug, Clone, Copy)]
pub struct Source {
    /// Its name in the corpus.
    pub name: &'static str,
    /// Its layer at an emphasis of 0.
    pub plain: u8,
    /// Its decay is read from this layer up.
    pub falls_from: u8,
    /// Pairs of layers, a softer and a harder one, that show an emphasis of
    /// 1, and of -1.
    pub strong: &'static [(u8, u8)],
    pub gentle: &'static [(u8, u8)],
    /// How much its levels count among the pianos'.
    pub share: f64,
    /// Its partials below these Hz are left out.
    pub from_hz: f64,
}

/// What to fit.
#[derive(Debug, Clone, Copy)]
pub struct Plan {
    /// The kind of piano, whose stiffness, body and action chiff keeps.
    pub kind: PianoKind,
    pub sources: &'static [Source],
    /// Tables to start from; else the recordings' own levels and falls.
    pub start: Option<PianoKind>,
    /// Whether the strokes' loudness is as played, so that their change can be
    /// scaled to a given one: not where files are levelled.
    pub scaled: bool,
    /// How far an emphasis of 1 and of -1 may change a partial, in dB.
    pub most: [f64; 2],
}

/// How often the tables are corrected.
const ROUNDS: usize = 6;

/// The recordings as the fit reads them.
struct Recorded<'a> {
    pianos: Vec<(&'a Source, Vec<&'a Note>)>,
    curves: Curves,
}

/// The tables fitted to `held`, notes each with its piano's name, and a text
/// for a person: how they and the shipped ones follow the recordings.
pub fn fit<'a>(
    plan: &'a Plan,
    held: impl Iterator<Item = (&'a str, &'a Held)>,
) -> Result<(PianoTables, String)> {
    let mut by_piano: BTreeMap<&str, Vec<&Note>> = BTreeMap::new();
    for (name, (note, _)) in held.filter(|(_, (_, pedal))| !pedal) {
        by_piano.entry(name).or_default().push(note);
    }
    let pianos = plan.sources.iter().map(|source| {
        let notes = by_piano.remove(source.name).unwrap_or_default();
        (source, notes)
    });
    let pianos: Vec<_> = pianos.collect();
    if let Some((source, _)) = pianos.iter().find(|(_, notes)| notes.is_empty()) {
        return Err(Error::new(format!("no notes of {}", source.name)));
    }
    let each = pianos
        .iter()
        .map(|(source, notes)| decay::curves(notes, source));
    let curves = decay::mean(&each.collect::<Vec<_>>());
    let recorded = Recorded { pianos, curves };
    let shipped = piano_tables(plan.kind);

    let mut tables = match plan.start {
        Some(kind) => piano_tables(kind),
        None => recorded.start(&shipped),
    };
    [tables.strong, tables.gentle] = strength::strengths(&recorded.pianos, plan.scaled, plan.most);
    let falls = Falls::new(&tables.fast, &tables.slow, &tables.rest);
    let mut falls = falls.follow(&recorded.curves, 1.5).held();
    [tables.fast, tables.slow, tables.rest] = falls.tables();

    let mut text = String::from("| | levels off, median | falls off, median |\n|---|---|---|\n");
    let mut say = |what: &str, own: &[Note]| {
        let (levels, falls) = recorded.off(own);
        let _ = writeln!(text, "| {what} | {levels:.2} dB | {falls:.2} dB |");
    };
    say("shipped", &rendered(plan.kind, &shipped)?);
    for round in 0..=ROUNDS {
        let own = rendered(plan.kind, &tables)?;
        say(&format!("round {round}"), &own);
        if round == ROUNDS {
            break;
        }
        for (at, more) in recorded.missing(&own).into_iter().enumerate() {
            tables.level[at / COLUMNS][at % COLUMNS] += 0.9 * more;
        }
        let off = recorded.falls_off(&own);
        let now = falls.curves();
        let wanted = now.iter().zip(&off).map(|(curve, off)| {
            // Where nothing is recorded, nothing is asked.
            std::array::from_fn(|t| match off[t] {
                Some(off) => curve[t] - 0.8 * off.clamp(-8.0, 8.0),
                None => f64::NAN,
            })
        });
        falls = falls.follow(&wanted.collect(), 1.0).held();
        [tables.fast, tables.slow, tables.rest] = falls.tables();
    }
    text += &differences(&shipped, &tables);
    Ok((tables, text))
}

/// chiff's notes every 3 semitones at an emphasis of 0, with `tables`.
fn rendered(kind: PianoKind, tables: &PianoTables) -> Result<Vec<Note>> {
    let keys: Vec<u8> = (21..=102).step_by(3).collect();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        let of = |first: usize| {
            let keys = keys.iter().skip(first).step_by(threads);
            scope.spawn(move || -> Result<Vec<Note>> {
                keys.map(|&key| {
                    let hz = hz_of(f64::from(key));
                    let sound = piano_note(kind, tables, hz, 0.0, Micros(8_000_000), 48_000);
                    let audio = Audio {
                        samples: sound.iter().map(|&v| f64::from(v)).collect(),
                        rate: 48_000,
                    };
                    let channels = [audio.halved_to(RATE)];
                    let mut note = plucked::measure_stiff(&channels, hz, crate::stiffness(hz))?;
                    (note.key, note.layer) = (key, 0);
                    Ok(note)
                })
                .collect()
            })
        };
        let played: Vec<_> = (0..threads).map(of).collect();
        let mut notes = Vec::new();
        for played in played {
            notes.extend(played.join().expect("measuring does not panic")?);
        }
        notes.sort_by_key(|note| note.key);
        Ok(notes)
    })
}

/// chiff's own notes as a source.
const OWN: Source = Source {
    name: "chiff",
    plain: 0,
    falls_from: 0,
    strong: &[],
    gentle: &[],
    share: 1.0,
    from_hz: 0.0,
};

/// The level of all partials of `note` together at [`AT`], in dB.
fn whole(note: &Note) -> f64 {
    let levels = note.partials.iter().filter_map(|p| p.levels[AT]);
    let power: f64 = levels.map(|level| 10f64.powf(level / 10.0)).sum();
    10.0 * power.max(1e-30).log10()
}

/// The number, level against the whole note and clearness of each partial.
fn levels(note: &Note) -> impl Iterator<Item = (usize, f64, bool)> + '_ {
    let whole = whole(note);
    note.partials.iter().enumerate().filter_map(move |(i, p)| {
        let clear = matches!((p.levels[AT], p.between[AT]), (Some(l), Some(b)) if l > b + 3.0);
        Some((i + 1, p.level(AT)? - whole, clear))
    })
}

impl Recorded<'_> {
    /// The partials of each piano's plain notes.
    fn plain(&self) -> impl Iterator<Item = (Reading, bool)> + '_ {
        let pianos = self.pianos.iter().enumerate();
        pianos.flat_map(|(piano, (source, notes))| {
            let notes = notes.iter().filter(|n| n.layer == source.plain);
            notes.flat_map(move |note| {
                levels(note)
                    .filter(|&(n, _, _)| note.partials[n - 1].hz >= source.from_hz)
                    .map(move |(n, value, clear)| {
                        let reading = Reading {
                            piano,
                            share: source.share,
                            key: f64::from(note.key),
                            n: n as f64,
                            value,
                            weight: if clear { 1.0 } else { 0.3 },
                        };
                        (reading, clear)
                    })
            })
        })
    }

    /// Tables read off the recordings, without chiff's: what it adds to a
    /// partial between the string and the ear is found in the rounds.
    fn start(&self, shipped: &PianoTables) -> PianoTables {
        let even = smooth(1.2, 0.6);
        let levels: Vec<Reading> = self
            .plain()
            .filter(|(_, clear)| *clear)
            .map(|(r, _)| r)
            .collect();
        let fall = |of: fn(&plucked::Fall) -> f64| {
            let mut readings = Vec::new();
            for (piano, (source, notes)) in self.pianos.iter().enumerate() {
                for note in notes.iter().filter(|n| n.layer >= source.falls_from) {
                    for (i, partial) in note.partials.iter().enumerate() {
                        let two = partial.fall.filter(|f| f.rest < -0.5);
                        let Some(fall) = two.filter(|_| partial.hz >= source.from_hz) else {
                            continue;
                        };
                        readings.push(Reading {
                            piano,
                            share: 1.0,
                            key: f64::from(note.key),
                            n: (i + 1) as f64,
                            value: of(&fall),
                            weight: 1.0,
                        });
                    }
                }
            }
            grid::table(&follow(&readings, &even, 1e-6))
        };
        PianoTables {
            level: grid::table(&follow(&levels, &even, 1e-6)),
            fast: fall(|f| f.fast.max(0.05).ln()),
            slow: fall(|f| f.slow.max(0.05).ln()),
            rest: fall(|f| f.rest),
            strong: shipped.strong,
            gentle: shipped.gentle,
        }
    }

    /// What the recorded partials lie above those of `own`, chiff's.
    fn above(&self, own: &[Note]) -> Vec<Reading> {
        let mut levels_of: BTreeMap<usize, Vec<(f64, f64)>> = BTreeMap::new();
        for note in own {
            for (n, level, _) in levels(note) {
                let of = levels_of.entry(n).or_default();
                of.push((f64::from(note.key), level));
            }
        }
        let above = self.plain().filter_map(|(reading, clear)| {
            let own = levels_of.get(&(reading.n as usize))?;
            let (first, last) = (own.first()?, own.last()?);
            if reading.key < first.0 - 3.0 || reading.key > last.0 + 2.0 {
                return None;
            }
            let after = own.partition_point(|(key, _)| *key <= reading.key);
            let there = match (after.checked_sub(1).map(|i| own[i]), own.get(after)) {
                (Some(low), Some(high)) => {
                    low.1 + (high.1 - low.1) * (reading.key - low.0) / (high.0 - low.0)
                }
                (Some(end), None) => end.1,
                (None, _) => first.1,
            };
            let value = reading.value - there;
            // Noise is no more than an upper bound.
            (clear || value <= 0.0).then_some(Reading { value, ..reading })
        });
        above.collect()
    }

    /// What the level of each point of the tables lacks for chiff's notes
    /// `own` to be as recorded.
    fn missing(&self, own: &[Note]) -> Vec<f64> {
        // Hardly recorded above 9 kHz: there it goes on as below.
        let far = |row: usize, column: usize| hz_of(KEYS[row]) * NUMBERS[column] > 9000.0;
        let mut lines: Vec<Line> = Vec::new();
        for row in 0..ROWS {
            for column in 0..COLUMNS {
                let at = point(row, column);
                if far(row, column) {
                    lines.push(vec![(at, 1.0), (at - 1, -1.0)]);
                    continue;
                }
                if row > 0 && row + 1 < ROWS {
                    lines.push(bend(at - COLUMNS, at, at + COLUMNS, 1.0));
                } else {
                    let next = if row == 0 { at + COLUMNS } else { at - COLUMNS };
                    lines.push(vec![(at, 0.3), (next, -0.3)]);
                }
                if column > 0 && column + 1 < COLUMNS && !far(row, column + 1) {
                    lines.push(bend(at - 1, at, at + 1, 0.6));
                }
            }
        }
        follow(&self.above(own), &lines, 0.0025)
    }

    /// How far the curves of chiff's notes `own` lie above the recorded.
    fn falls_off(&self, own: &[Note]) -> Vec<[Option<f64>; TIMES.len()]> {
        let own = decay::curves(&own.iter().collect::<Vec<_>>(), &OWN);
        let of = |(own, wanted): (&[f64; TIMES.len()], &[f64; TIMES.len()])| {
            std::array::from_fn(|t| {
                wanted[t].is_finite().then(|| {
                    if own[t].is_finite() {
                        own[t] - wanted[t]
                    } else {
                        0.0
                    }
                })
            })
        };
        own.iter().zip(&self.curves).map(of).collect()
    }

    /// How far the levels and the falls of `own` are off, in dB: medians, of
    /// the levels over what each point lacks, up to 9 kHz.
    fn off(&self, own: &[Note]) -> (f64, f64) {
        let lacks = self.missing(own);
        let heard =
            (0..POINTS).filter(|at| hz_of(KEYS[at / COLUMNS]) * NUMBERS[at % COLUMNS] <= 9000.0);
        let levels = heard.map(|at| (lacks[at].abs(), 1.0)).collect();
        let falls = self.falls_off(own).into_iter().flat_map(|curve| {
            let known = curve.into_iter().enumerate().filter(|(t, _)| *t != AT);
            known.filter_map(|(_, off)| Some((off?.abs(), 1.0)))
        });
        (median_of(levels), median_of(falls.collect()))
    }
}

/// The median of `values`, each with its weight.
fn median_of(mut values: Vec<(f64, f64)>) -> f64 {
    values.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = values.iter().map(|(_, w)| w).sum::<f64>() / 2.0;
    let mut sum = 0.0;
    for (value, weight) in values {
        sum += weight;
        if sum >= half {
            return value;
        }
    }
    f64::NAN
}

const NAMES: [&str; 6] = ["LEVEL", "FAST", "SLOW", "REST", "STRONG", "GENTLE"];

fn all(tables: &PianoTables) -> [&PianoTable; 6] {
    [
        &tables.level,
        &tables.fast,
        &tables.slow,
        &tables.rest,
        &tables.strong,
        &tables.gentle,
    ]
}

/// How far `fitted` lies from `shipped`, table by table, up to 9 kHz; of the
/// levels, without what all partials of a key differ by, as every note is set
/// to the same loudness.
fn differences(shipped: &PianoTables, fitted: &PianoTables) -> String {
    let mut text = String::from(
        "\n| table | off the shipped one, median | nine in ten within |\n|---|---|---|\n",
    );
    for ((name, shipped), fitted) in NAMES.iter().zip(all(shipped)).zip(all(fitted)) {
        let mut off = Vec::new();
        for row in 0..ROWS {
            let heard = (0..COLUMNS).filter(|&c| hz_of(KEYS[row]) * NUMBERS[c] <= 9000.0);
            let own: Vec<f64> = heard.map(|c| fitted[row][c] - shipped[row][c]).collect();
            let all = if *name == "LEVEL" {
                median_of(own.iter().map(|&v| (v, 1.0)).collect())
            } else {
                0.0
            };
            off.extend(own.iter().map(|v| (v - all).abs()));
        }
        off.sort_by(f64::total_cmp);
        let at = |share: f64| off[(share * (off.len() - 1) as f64).round() as usize];
        let _ = writeln!(text, "| `{name}` | {:.2} | {:.2} |", at(0.5), at(0.9));
    }
    text
}

/// Fits the tables to what `recipe` measured, `note` giving the note a file
/// holds, and keeps them as `tables.rs` in the cache; gives a text for a
/// person.
pub fn run<R: Recipe>(
    recipe: &R,
    plan: &Plan,
    note: fn(&R::Measured) -> Option<&Held>,
) -> Result<String> {
    let ws = Workspace::here();
    let measured = recipe::measured(recipe, &ws)?;
    let data = provenance::select(&measured, Purpose::Fit, &BTreeSet::new())?;
    let held = data.items().iter().filter_map(|m| {
        let piano = m.row.singer.as_deref()?;
        Some((piano, note(&m.value)?))
    });
    let (tables, mut text) = fit(plan, held)?;
    let fitted = data.fitted(tables);
    fitted.provenance().admit()?;
    let mut file = format!("// Fitted by tuning/{} (tables).\n", R::NAME);
    for (_, used) in fitted.provenance().corpora() {
        let _ = writeln!(
            file,
            "// Data: {} ({}, {}).",
            used.credit, used.licence, used.source
        );
    }
    file.push('\n');
    file += &source(fitted.value());
    let path = ws.cache.measured(R::NAME).join("tables.rs");
    std::fs::write(&path, file)?;
    let _ = writeln!(text, "\nThe tables: {}", path.display());
    Ok(text)
}

/// The tables as chiff's source holds them.
pub fn source(tables: &PianoTables) -> String {
    let mut text = String::new();
    for (name, table) in NAMES.iter().zip(all(tables)) {
        let digits = if matches!(*name, "FAST" | "SLOW") {
            2
        } else {
            1
        };
        let _ = writeln!(text, "pub(super) const {name}: Table = [");
        for row in table {
            // No -0.0.
            let cells = row.map(|v| format!("{:.digits$}", if v.abs() < 5e-3 { 0.0 } else { v }));
            let _ = writeln!(text, "    [\n        {},\n    ],", cells.join(", "));
        }
        text += "];\n\n";
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_median_weighs() {
        assert_eq!(median_of(vec![(3.0, 1.0), (1.0, 5.0), (2.0, 1.0)]), 1.0);
        assert!(median_of(Vec::new()).is_nan());
    }

    #[test]
    fn the_tables_read_as_source() {
        let text = source(&piano_tables(PianoKind::Upright));
        assert_eq!(text.matches("const").count(), 6);
        assert!(!text.contains("-0.0,") && !text.contains("NaN"));
    }
}
