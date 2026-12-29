//! The recipe of the guitar's hammer-ons and pull-offs: how much of a
//! string's partials sounds on when a finger changes its pitch, and how much
//! the finger adds, against a pluck of the new pitch.

mod listen;
mod measure;

pub use listen::listen;

use chiff::InstrumentKind;
use chiff_tune::least_squares;
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::{db, median};
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{Context, Corpus, Fields, Recipe};
use chiff_tune::{Error, Result};
use measure::{Partial, RATE, Slurred};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Steel-string guitars: hammer-ons of a semitone.
const ACOUSTIC: &str = "ag-pt-set";
/// An electric one: both, over one to three semitones.
const ELECTRIC: &str = "eg-ipt";

/// The keys of the open strings, the first to the sixth.
const OPEN: [u8; 6] = [64, 59, 55, 50, 45, 40];

/// The Hz the fit is given at, straight between them in dB over octaves.
const KNOTS: [f64; 4] = [200.0, 600.0, 1800.0, 5400.0];

/// How far a partial stands out of what sounds beside it where its level
/// counts, and a pluck's, which others are held against, in dB.
const CLEAR: f64 = 6.0;
const REFERENCE: f64 = 10.0;

/// The bands of the report, in Hz.
const BANDS: [f64; 7] = [80.0, 200.0, 400.0, 800.0, 1600.0, 3200.0, 6400.0];

/// The recipe.
pub struct SlursRecipe;

/// The slurs of one recording; its `player` one of the manifest's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Measured {
    /// Who plays how strongly on which string: levels compare within it.
    take: String,
    player: String,
    /// From 1, the highest.
    string: usize,
    strength: String,
    slurs: Vec<Slurred>,
}

/// A partial slurred to, its levels against the pluck's of its pitch, in dB.
#[derive(Debug, Clone, Copy)]
struct Heard {
    hz: f64,
    semitones: f64,
    /// How strong it is, at most where `clear` is false.
    level: f64,
    clear: bool,
    /// What the string held there before the slur.
    before: f64,
    weight: f64,
}

/// A finger's fit, named as chiff's constants are.
#[derive(Debug, Clone, Copy)]
struct Finger {
    carried: [f64; KNOTS.len()],
    fresh: [f64; KNOTS.len()],
    wider: f64,
}

/// What the recipe tunes, field by field.
pub struct Tuned(Vec<(String, f64)>);

impl Fields for Tuned {
    fn fields(&self) -> Vec<(String, f64)> {
        self.0.clone()
    }
}

impl Tuned {
    /// All fields, one to a line.
    fn table(&self) -> String {
        let lines = self.0.iter().map(|(f, v)| format!("{f}\t{v}\n"));
        std::iter::once("field\tvalue\n".to_string())
            .chain(lines)
            .collect()
    }
}

/// The technique, string and strength a row's note names.
fn played(row: &Row) -> Result<(&str, usize, &str)> {
    let fields: Vec<&str> = row.note.split(' ').collect();
    if let [technique, string, strength] = fields[..]
        && let Ok(string @ 1..=6) = string.parse()
    {
        return Ok((technique, string, strength));
    }
    Err(Error::new(format!("{}: note {:?}", row.path, row.note)))
}

/// `values`, one at each knot, at `hz`.
fn at(values: &[f64], hz: f64) -> f64 {
    let next = KNOTS.partition_point(|&k| k < hz).clamp(1, KNOTS.len() - 1);
    let (low, high) = (KNOTS[next - 1], KNOTS[next]);
    let t = ((hz / low).ln() / (high / low).ln()).clamp(0.0, 1.0);
    values[next - 1] + (values[next] - values[next - 1]) * t
}

fn power(level: f64) -> f64 {
    10f64.powf(level / 10.0)
}

/// The level of `partials` at `hz`, straight between them.
fn between(partials: &[Partial], hz: f64) -> f64 {
    let last = partials.len() - 1;
    let next = partials.partition_point(|p| p.hz < hz);
    let (a, b) = (partials[next.saturating_sub(1)], partials[next.min(last)]);
    if a.hz >= b.hz {
        return a.level;
    }
    a.level + (b.level - a.level) * (hz / a.hz).ln() / (b.hz / a.hz).ln()
}

/// Every partial slurred to in `takes` whose pitch is also plucked in the
/// same take.
fn heard(takes: &[&Measured]) -> Vec<Heard> {
    let mut plucks: BTreeMap<(&str, u8), Vec<&Vec<Partial>>> = BTreeMap::new();
    for take in takes {
        for slur in &take.slurs {
            let own = plucks.entry((&take.take, slur.from)).or_default();
            own.push(&slur.plucked);
        }
    }
    let mut all = Vec::new();
    for take in takes {
        for slur in take.slurs.iter().filter(|s| !s.before.is_empty()) {
            let Some(plucks) = plucks.get(&(take.take.as_str(), slur.to)) else {
                continue;
            };
            for (n, partial) in slur.slurred.iter().enumerate() {
                let mean = |of: fn(&Partial) -> f64| {
                    let powers: Vec<f64> = plucks
                        .iter()
                        .filter_map(|p| p.get(n).map(|p| power(of(p))))
                        .collect();
                    db(powers.iter().sum::<f64>() / powers.len() as f64)
                };
                let pluck = mean(|p| p.level);
                if !pluck.is_finite() || pluck - mean(|p| p.beside) < REFERENCE {
                    continue;
                }
                let clear = partial.level - partial.beside > CLEAR;
                let level = if clear { partial.level } else { partial.beside };
                all.push(Heard {
                    hz: partial.hz,
                    semitones: f64::from(slur.from.abs_diff(slur.to)),
                    level: level - pluck,
                    clear,
                    before: between(&slur.before, partial.hz) - pluck,
                    weight: 1.0,
                });
            }
        }
    }
    all
}

/// The finger that misses `heard` least, what it adds growing with the
/// interval where `widens`.
fn finger(heard: &[Heard], widens: bool) -> Finger {
    let split = |x: &[f64]| Finger {
        carried: core::array::from_fn(|i| x[i]),
        fresh: core::array::from_fn(|i| x[KNOTS.len() + i]),
        wider: x[2 * KNOTS.len()],
    };
    let mut start = vec![-4.0; KNOTS.len()];
    start.extend([-13.0; KNOTS.len()]);
    start.push(0.0);
    let mut bounds = vec![(-40.0, 0.0); 2 * KNOTS.len()];
    bounds.push((0.0, if widens { 10.0 } else { 0.0 }));
    let misses = |x: &[f64]| {
        let finger = split(x);
        let miss = |h: &Heard| h.weight * finger.miss(h);
        heard.iter().map(miss).collect()
    };
    split(&least_squares::fit(&start, &bounds, misses))
}

impl Finger {
    /// How far above its own level it puts `heard`, in dB; not below one
    /// that is not clear.
    fn miss(&self, heard: &Heard) -> f64 {
        let carried = heard.before + at(&self.carried, heard.hz);
        let fresh = at(&self.fresh, heard.hz) + self.wider * (heard.semitones - 1.0);
        let off = db(power(carried) + power(fresh)) - heard.level;
        if heard.clear { off } else { off.max(0.0) }
    }

    /// This finger, as much apart from `own` as `other` is.
    fn moved(self, own: &Finger, other: &Finger) -> Finger {
        let moved =
            |this: [f64; KNOTS.len()], own: [f64; KNOTS.len()], other: [f64; KNOTS.len()]| {
                core::array::from_fn(|i| (this[i] + other[i] - own[i]).min(0.0))
            };
        Finger {
            carried: moved(self.carried, own.carried, other.carried),
            fresh: moved(self.fresh, own.fresh, other.fresh),
            wider: other.wider,
        }
    }

    fn fields(&self, name: &str) -> Vec<(String, f64)> {
        let tenth = |v: f64| (v * 10.0).round() / 10.0 + 0.0;
        let named = |what: &str, values: &[f64]| -> Vec<(String, f64)> {
            let knots = KNOTS.iter().zip(values);
            knots
                .map(|(hz, v)| (format!("{name}.{what}.{hz}"), tenth(*v)))
                .collect()
        };
        let mut fields = named("carried", &self.carried);
        fields.extend(named("fresh", &self.fresh));
        fields.push((format!("{name}.wider"), tenth(self.wider)));
        fields
    }
}

/// The partials slurred to on the acoustic guitars, every string of every
/// player counting alike.
fn acoustic(takes: &[&Measured]) -> Vec<Heard> {
    let mut strings: BTreeMap<(&str, usize), Vec<&Measured>> = BTreeMap::new();
    for take in takes {
        let own = strings.entry((&take.player, take.string)).or_default();
        own.push(take);
    }
    let strings: Vec<Vec<Heard>> = strings
        .values()
        .map(|takes| heard(takes))
        .filter(|heard| !heard.is_empty())
        .collect();
    let mean = strings.iter().map(Vec::len).sum::<usize>() as f64 / strings.len().max(1) as f64;
    let weighted = strings.into_iter().flat_map(|heard| {
        let weight = mean / heard.len() as f64;
        heard.into_iter().map(move |h| Heard { weight, ..h })
    });
    weighted.collect()
}

/// The partials of the `hammered`-on slurs of `takes`, or of the others.
fn slurred(takes: &[&Measured], hammered: bool) -> Vec<Heard> {
    let slurs = takes.iter().map(|take| Measured {
        slurs: take
            .slurs
            .iter()
            .map(|slur| Slurred {
                // Every pluck counts as a reference.
                before: if (slur.to > slur.from) == hammered {
                    slur.before.clone()
                } else {
                    Vec::new()
                },
                ..slur.clone()
            })
            .collect(),
        ..(*take).clone()
    });
    let slurs: Vec<Measured> = slurs.collect();
    heard(&slurs.iter().collect::<Vec<_>>())
}

/// The takes of `data` in `corpus`, those of `strengths` where any are
/// given.
fn takes<'a>(
    data: &Selection<'a, Measured>,
    corpus: &str,
    strengths: &[&str],
) -> Vec<&'a Measured> {
    data.items()
        .iter()
        .filter(|item| item.manifest().corpus == corpus)
        .map(|item| &item.value)
        .filter(|take| strengths.is_empty() || strengths.contains(&take.strength.as_str()))
        .collect()
}

/// The strengths of [`ACOUSTIC`] the fit uses.
const STRENGTHS: [&str; 2] = ["mf", "f"];

impl Recipe for SlursRecipe {
    const NAME: &'static str = "guitar-slurs";
    const INSTRUMENT: Option<InstrumentKind> = Some(InstrumentKind::Guitar);
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "tuning/guitar-slurs/slurs.tsv";
    type Measured = Measured;
    type Tuned = Tuned;

    fn corpora(&self) -> Vec<&'static str> {
        vec![ACOUSTIC, ELECTRIC]
    }

    fn measure(&self, file: &Path, row: &Row, corpus: &Corpus<'_>) -> Result<Option<Measured>> {
        let (_, string, strength) = played(row)?;
        let audio = Audio::read_wav(file)?.halved_to(RATE);
        if audio.rate != RATE {
            return Err(Error::new(format!("{}: {} Hz", row.path, audio.rate)));
        }
        let open = OPEN[string - 1];
        let slurs = if corpus.manifest.corpus == ACOUSTIC {
            measure::hammered(&audio.samples, open)
        } else {
            measure::one(&audio.samples, open).into_iter().collect()
        };
        let player = row.singer.clone().unwrap_or_default();
        Ok(Some(Measured {
            take: format!("{player} {string} {strength}"),
            player,
            string,
            strength: strength.to_string(),
            slurs,
        }))
    }

    fn columns(&self) -> Vec<String> {
        [
            "string", "from", "to", "after", "partial", "hz", "plucked", "slurred",
        ]
        .map(String::from)
        .into()
    }

    fn lines(&self, measured: &Measured, _row: &Row) -> Vec<Vec<String>> {
        let slurs = measured.slurs.iter().flat_map(|slur| {
            let partials = (1..).zip(slur.plucked.iter().zip(&slur.slurred));
            partials.map(|(n, (plucked, slurred))| {
                vec![
                    measured.string.to_string(),
                    slur.from.to_string(),
                    slur.to.to_string(),
                    format!("{:.3}", slur.after),
                    format!("{n}"),
                    format!("{:.1}", slurred.hz),
                    format!("{:.1}", plucked.level),
                    format!("{:.1}", slurred.level),
                ]
            })
        });
        slurs.collect()
    }

    fn summary(&self, measured: &[&Measured]) -> String {
        let slurs: usize = measured.iter().map(|m| m.slurs.len()).sum();
        format!("{slurs} slurs\n{}", bands(measured))
    }

    fn fit(&self, data: &Selection<'_, Measured>, _cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        let steel = finger(&acoustic(&takes(data, ACOUSTIC, &STRENGTHS)), false);
        let electric = takes(data, ELECTRIC, &[]);
        let hammer = finger(&slurred(&electric, true), true);
        let pull = finger(&slurred(&electric, false), true);
        let mut fields = Finger {
            wider: hammer.wider,
            ..steel
        }
        .fields("hammer");
        fields.extend(steel.moved(&hammer, &pull).fields("pull"));
        Ok(data.fitted(Tuned(fields)))
    }

    fn shipped(&self) -> Tuned {
        Tuned(chiff::tuning::guitar::slurs())
    }

    fn emit(&self, tuned: &Tuned) -> String {
        tuned.table()
    }

    fn report(&self, fit: &Fitted<Tuned>, _validation: &Selection<'_, Measured>) -> Result<String> {
        let own = listen::own()?;
        let own: Vec<&Measured> = own.iter().collect();
        Ok(format!(
            "# The guitar's slurs\n\n```\n{}```\n\nchiff's own partials slurred to, \
             measured as the recordings are, the median in dB against a pluck of \
             their pitch, by octave from Hz:\n\n```\n{}```\n",
            fit.value().table(),
            bands(&own)
        ))
    }
}

/// How strong the partials slurred to in `takes` are, by technique,
/// interval and octave.
fn bands(takes: &[&Measured]) -> String {
    let mut table = "slur".to_string();
    BANDS.iter().for_each(|hz| table += &format!("\t{hz}"));
    table.push('\n');
    for (name, hammered) in [("hammer", true), ("pull", false)] {
        let heard = slurred(takes, hammered);
        for semitones in [1.0, 2.0, 3.0] {
            table += &format!("{name} {semitones}");
            for low in BANDS {
                let own = heard
                    .iter()
                    .filter(|h| h.semitones == semitones && (low..2.0 * low).contains(&h.hz));
                let levels: Vec<f64> = own.map(|h| h.level).collect();
                let cell = median(&levels).filter(|_| levels.len() >= 10);
                table += &cell.map_or("\t".to_string(), |v| format!("\t{v:.1}"));
            }
            table.push('\n');
        }
    }
    table
}
