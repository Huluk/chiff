//! The recipe of the cello's pizzicato: chiff's strings tuned to recorded plucks.
//!
//! - [`plucks`]: the plucks cut out of recorded scales;
//! - [`body`]: what sounds beside the string, the cello's body;
//! - [`wood`]: the wood of chiff's bowed cello in place of the recorded one's;
//! - the strings themselves are taken apart and evened as the harp's (`tune_harp`).
//!
//! `emit --refit` writes every string into chiff, how much plucks differ, what an
//! emphasis changes and how the body rings with a pluck.

use body::{Rest, Tap};
use chiff::tuning::pizzicato as tuning;
use chiff::{Cello, CelloTechnique, Instrument, InstrumentKind};
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::{db, median};
use chiff_tune::play::play;
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{self, Context, Corpus, Fields, Recipe};
use chiff_tune::verify::note::Listening;
use chiff_tune::{Error, Result, Workspace};
use plucks::{DYNAMICS, OPEN, STRINGS};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;
use std::process::ExitCode;
use tune_cello::scales::{self, Bowed};
use tune_harp::partials::Swing;
use tune_harp::strings::{self, Change, Pluck, Spread};
use tune_harp::{Emphasis, Plays, Whole, level, levelled, notes, partials, whole};
use wood::Wood;

pub mod body;
pub mod listen;
pub mod plucks;
pub mod wood;

const CORPUS: &str = "iowa-cello-pizzicato";

/// The same cello bowed, by which its wood is known.
const SCALES: &str = "iowa-cello";

/// The dynamic the strings are taken from, a place in [`DYNAMICS`].
const MEDIUM: usize = 1;

/// The partials compared by [`Recipe::check`], and when, in s after the onset.
const PARTIALS: u32 = 6;
const AT: [f64; 2] = [0.06, 0.4];

/// The notes at which [`Emphasis`] is given: semitones above a string's pitch, and
/// from B2 to B6.
const ABOVE: [i32; 3] = [0, 12, 24];
const NOTES: [i32; 5] = [47, 59, 71, 83, 95];

/// How [`less_peaked`] turns partials: up to which, by how many steps to a full turn,
/// and how many times over.
const TURNED: u32 = 25;
const TURNS: u32 = 6;
const ROUNDS: usize = 2;

/// When the pitch of a pluck on `key` is heard: above C5 it is gone within some 0.2 s.
fn heard_at(key: u8) -> Listening {
    let until = if key > 72 { 0.2 } else { 0.8 };
    Listening {
        until,
        ..Listening::default()
    }
}

/// The slips compared, in ms, and the lowest keys of the ranges compared.
const SLIPS: [f64; 6] = [1.5, 3.0, 6.0, 10.0, 15.0, 25.0];
const RANGES: [u8; 5] = [36, 43, 50, 57, 69];

/// The recipe of the cello's pizzicato.
pub struct PizzicatoRecipe;

/// A recorded pluck.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Heard {
    /// A place in [`DYNAMICS`].
    pub dynamic: usize,
    /// A place in [`STRINGS`].
    pub string: usize,
    /// The MIDI key nearest to its pitch.
    pub key: u8,
    /// The swings of its string.
    pub swings: Vec<Swing>,
    /// How it starts, see [`notes::start`].
    pub start: Vec<f64>,
    /// What sounds beside the string.
    pub rest: Rest,
}

/// What is measured on one recording.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Measured {
    /// Plucks of a scale.
    Plucks(Vec<Heard>),
    /// Bowed notes of a scale.
    Bowed(Vec<Bowed>),
}

/// The string that plays `key`: the highest whose open string is not above it.
pub fn string_of(key: u8) -> usize {
    OPEN.iter().rposition(|&open| open <= key).unwrap_or(0)
}

/// The strings by key, the lowest first, and all else of a pluck.
pub struct Tuned {
    strings: Vec<Pluck>,
    spread: Spread,
    emphasis: Emphasis,
    taps: Vec<Tap>,
    /// By how many dB more an emphasis of 1 taps the body.
    harder: f64,
    /// What was chosen by hand (`[fixed]` in the inputs).
    chosen: Vec<(String, f64)>,
    /// None of the shipped values: see [`Found`].
    found: Option<Found>,
}

/// What the fit tells on the way, for `report`.
struct Found {
    /// What share of what sounds beside the strings the body explains.
    explained: f64,
    /// What the wood adds, in dB by Hz, a third of an octave apart.
    wood: Vec<(f64, f64)>,
    /// How far chiff's notes start from the recorded ones, in dB, by range and slip.
    slips: Vec<[f64; SLIPS.len()]>,
    /// What an emphasis changes from pp to mf, and from mf to ff; and by how many dB
    /// the body is tapped harder.
    steps: [(Emphasis, f64); 2],
    /// How many pairs of plucks the spread is taken from.
    pairs: usize,
}

impl Fields for Tuned {
    fn fields(&self) -> Vec<(String, f64)> {
        let mut fields = vec![
            ("fades".to_string(), self.spread.losses),
            ("harder".to_string(), self.harder),
        ];
        let levels = self.spread.levels.iter().zip(1..);
        fields.extend(levels.map(|(level, n)| (format!("varies.{n}"), *level)));
        for (name, curve) in [
            ("brighter", &self.emphasis.brighter),
            ("sooner", &self.emphasis.sooner),
        ] {
            fields.extend(curve.iter().map(|(at, v)| (format!("{name}.{at}"), *v)));
        }
        for (i, (hz, loss, level, phase)) in self.taps.iter().enumerate() {
            fields.push((format!("tap_hz.{i}"), *hz));
            fields.push((format!("tap_loss.{i}"), *loss));
            fields.push((format!("tap_db.{i}"), *level));
            fields.push((format!("tap_phase.{i}"), *phase));
        }
        fields.extend(self.chosen.iter().cloned());
        for (key, swings) in &self.strings {
            let all = db(swings.iter().map(|s| s.size * s.size).sum());
            for n in 1..=PARTIALS {
                for at in AT {
                    let level = (level(swings, n, at) - all).max(-60.0);
                    fields.push((format!("string.{key}.{n}.{}", at * 1000.0), level));
                }
            }
        }
        fields
    }
}

/// Every two plucks on one string, equally strong and nearest to the same key: up to a
/// semitone apart, as the recorded scales hit none twice.
fn pairs<'a>(heard: &[&'a Heard]) -> Vec<(&'a [Swing], &'a [Swing])> {
    let mut takes: BTreeMap<(usize, usize, u8), Vec<&[Swing]>> = BTreeMap::new();
    for h in heard {
        let of = takes.entry((h.dynamic, h.string, h.key)).or_default();
        of.push(&h.swings);
    }
    let two = takes.values().filter(|of| of.len() > 1);
    two.map(|of| (of[0], of[1])).collect()
}

/// How the partials of each string change from the plucks of one dynamic to those of
/// the next on the same key.
fn changes(heard: &[&Heard], from: usize) -> Vec<Change> {
    let mut found: BTreeMap<(usize, u8), [Vec<&[Swing]>; 2]> = BTreeMap::new();
    for h in heard {
        if h.dynamic == from || h.dynamic == from + 1 {
            let of = found.entry((h.string, h.key)).or_default();
            of[h.dynamic - from].push(&h.swings);
        }
    }
    let both = found
        .into_iter()
        .filter(|(_, of)| of.iter().all(|p| !p.is_empty()));
    let change = |((_, key), [softer, louder]): (_, [Vec<&[Swing]>; 2])| {
        strings::changes(notes::hz_of(key), &softer, &louder)
    };
    both.flat_map(change).collect()
}

/// What `changes` come to, above `from` Hz.
fn emphasis(changes: &[&Change], from: f64) -> Emphasis {
    let above = |c: &Change| 12.0 * (c.hz / c.own.max(from)).log2();
    let note = |hz: f64| 69.0 + 12.0 * (hz / 440.0).log2();
    let levels: Vec<_> = changes.iter().map(|c| (above(c), c.level)).collect();
    let losses: Vec<_> = changes.iter().map(|c| (note(c.hz), c.loss)).collect();
    let levels = strings::medians(&levels, &ABOVE);
    let losses = strings::medians(&losses, &NOTES);
    // Against the lowest, as a note is as loud whatever its emphasis.
    let levels = levels.iter().map(|level| level - levels[0]);
    Emphasis {
        brighter: ABOVE.into_iter().zip(levels).collect(),
        sooner: NOTES.into_iter().zip(losses).collect(),
    }
}

/// When a partial is as loud as it strikes the ear, in s after the onset.
const STRIKES: f64 = 0.02;

/// Turns down each partial above the first that stands out: over `most` dB louder,
/// beside its string, than the median string up to `within` semitones off has the same
/// partial. One that strikes alone is heard as a tone of its own.
fn none_stands_out(strings: &[Pluck], most: f64, within: f64) -> Vec<Pluck> {
    let beside = |swings: &[Swing], n: u32| {
        let power = |s: &Swing| (s.size * (-s.loss * STRIKES).exp()).powi(2);
        let all: f64 = swings.iter().map(power).sum();
        let of: f64 = swings.iter().filter(|s| s.partial == n).map(power).sum();
        db(of / all)
    };
    let kept = |(key, swings): &Pluck| {
        let near = |other: &&Pluck| {
            other.0 != *key && (f64::from(other.0) - f64::from(*key)).abs() <= within
        };
        let down = |n: u32| {
            let others = strings.iter().filter(near).filter(|other| {
                // One without it was heard too little to tell.
                other.1.iter().any(|s| s.partial == n)
            });
            let others: Vec<f64> = others.map(|other| beside(&other.1, n)).collect();
            let over = median(&others).map_or(0.0, |usual| beside(swings, n) - usual - most);
            if n == 1 { 0.0 } else { over.max(0.0) }
        };
        let swing = |s: &Swing| Swing {
            size: s.size * 10f64.powf(-down(s.partial) / 20.0),
            ..*s
        };
        (*key, swings.iter().map(swing).collect())
    };
    strings.iter().map(kept).collect()
}

/// Turns the partials of the string on `key` against each other, the swings of each
/// together, until its note peaks as little as it can: a recorded pluck peaks higher
/// against its loudness than chiff lets a note, and how partials stand to each other
/// at the start is hardly heard, unlike [`levelled`] turning them down.
fn less_peaked(plays: Plays, key: u8, swings: &mut [Swing]) {
    let peaks = |swings: &[Swing]| {
        let swings: Vec<Whole> = swings.iter().map(whole).collect();
        let over = [key - 2, key, key + 2].map(|played| {
            let (_, loudness, peak) = plays((key, &swings), notes::hz_of(played), None);
            20.0 * peak.log10() - loudness
        });
        over.into_iter().fold(f64::MIN, f64::max)
    };
    let own = swings.iter().map(|s| s.size * s.size).sum::<f64>().sqrt();
    swings.iter_mut().for_each(|s| s.size /= own);
    let turned = |swings: &[Swing], n: u32, by: f64| {
        let mut swings = swings.to_vec();
        let of = swings.iter_mut().filter(|s| s.partial == n);
        of.for_each(|s| s.phase = (s.phase + by).fract());
        swings
    };
    let mut least = peaks(swings);
    for n in (0..ROUNDS).flat_map(|_| 2..=TURNED) {
        let from = swings.to_vec();
        for turn in 1..TURNS {
            let tried = turned(&from, n, f64::from(turn) / f64::from(TURNS));
            let peak = peaks(&tried);
            if peak < least {
                least = peak;
                swings.copy_from_slice(&tried);
            }
        }
    }
}

/// How far the starts of chiff's notes on `strings` lie from the recorded ones, by
/// range and slip: the RMS over the bands in dB, the median over the keys, both
/// in the same `wood`.
fn slips(
    taps: &[Tap],
    strings: &[Pluck],
    recorded: &BTreeMap<u8, &[f64]>,
    wood: &Wood,
) -> Vec<[f64; 6]> {
    let recorded: BTreeMap<u8, Vec<f64>> = recorded
        .iter()
        .map(|(&key, start)| (key, wood.start(start)))
        .collect();
    let off = |key: u8, swings: &[Swing], slip: f64| {
        let swings: Vec<Whole> = swings.iter().map(whole).collect();
        let (samples, _, _) = tuning::heard(taps, (key, &swings), notes::hz_of(key), Some(slip));
        let start = notes::start(&Audio {
            samples,
            rate: 48_000,
        });
        let off = start.iter().zip(&recorded[&key]);
        (off.map(|(a, b)| (a - b).powi(2)).sum::<f64>() / start.len() as f64).sqrt()
    };
    let range = |r: usize| {
        let to = RANGES.get(r + 1).copied().unwrap_or(u8::MAX);
        SLIPS.map(|slip| {
            let within = strings.iter().filter(|s| (RANGES[r]..to).contains(&s.0));
            let off = within.map(|(key, swings)| off(*key, swings, slip));
            median(&off.collect::<Vec<f64>>()).unwrap_or(f64::NAN)
        })
    };
    (0..RANGES.len()).map(range).collect()
}

/// Rounded as chiff keeps them.
fn kept(taps: &[Tap]) -> Vec<Tap> {
    let round = |v: f64, by: f64| (v * by).round() / by;
    let tap = |&(hz, loss, level, phase): &Tap| {
        (
            round(hz, 10.0),
            round(loss, 10.0),
            round(level, 10.0),
            round(phase, 100.0),
        )
    };
    taps.iter().map(tap).collect()
}

impl Recipe for PizzicatoRecipe {
    const NAME: &'static str = "cello-pizzicato";
    const INSTRUMENT: Option<InstrumentKind> = Some(InstrumentKind::PluckedCello);
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "crates/chiff/src/instrument/cello/plucks.rs";
    type Measured = Measured;
    type Tuned = Tuned;

    fn corpora(&self) -> Vec<&'static str> {
        vec![CORPUS, SCALES]
    }

    fn measure(&self, file: &Path, row: &Row, corpus: &Corpus<'_>) -> Result<Option<Measured>> {
        if corpus.manifest.corpus == SCALES {
            let notes = scales::measure(&Audio::read_aiff(file)?, row)?;
            return Ok(Some(Measured::Bowed(notes)));
        }
        let (dynamic, string, _) = plucks::noted(row)?;
        let cuts = plucks::cut(&Audio::read_aiff(file)?, row)?;
        let heard = |cut: plucks::Cut| {
            let (hz, swings) = partials::apart(&cut.audio, cut.key);
            Heard {
                dynamic,
                string,
                key: cut.key,
                start: notes::start(&cut.audio),
                rest: body::rest(&cut.audio, hz, &swings),
                swings,
            }
        };
        Ok(Some(Measured::Plucks(
            cuts.into_iter().map(heard).collect(),
        )))
    }

    fn columns(&self) -> Vec<String> {
        ["key", "partial", "ratio", "loss", "size_db", "phase"]
            .map(String::from)
            .to_vec()
    }

    fn lines(&self, value: &Measured, _row: &Row) -> Vec<Vec<String>> {
        let Measured::Plucks(value) = value else {
            return Vec::new();
        };
        let line = |key: u8, s: &Swing| {
            vec![
                key.to_string(),
                s.partial.to_string(),
                format!("{:.5}", s.ratio),
                format!("{:.1}", s.loss),
                format!("{:.1}", db(s.size * s.size)),
                format!("{:.3}", s.phase),
            ]
        };
        let of = |h: &Heard| h.swings.iter().map(|s| line(h.key, s)).collect::<Vec<_>>();
        value.iter().flat_map(of).collect()
    }

    fn summary(&self, measured: &[&Measured]) -> String {
        let (mut plucks, mut bowed) = (0, 0);
        for of in measured {
            match of {
                Measured::Plucks(of) => plucks += of.len(),
                Measured::Bowed(of) => bowed += of.len(),
            }
        }
        format!("{plucks} plucks, {bowed} bowed notes")
    }

    fn fit(&self, data: &Selection<'_, Measured>, cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        let limit = |name: &str| cx.inputs.limit(name)?.number();
        let (fundamental, evened) = (limit("fundamental_db")?, limit("evened")?);
        let most_peak = limit("most_peak_db")?;
        let (neighbours, from) = (limit("neighbours")?, limit("brighter_from_hz")?);
        let (mut heard, mut bowed): (Vec<&Heard>, Vec<&Bowed>) = Default::default();
        for m in data.items() {
            match &m.value {
                Measured::Plucks(of) => heard.extend(of),
                Measured::Bowed(of) => bowed.extend(of),
            }
        }
        let reach = cx.inputs.limit("wood_hz")?.numbers()?;
        let wood = Wood::between(&bowed, (reach[0], reach[1]), limit("wood_share")?)?;
        let of = |dynamic: usize| {
            let of = heard.iter().filter(move |h| h.dynamic == dynamic);
            of.map(|h| &h.rest).collect::<Vec<&Rest>>()
        };
        let (taps, explained) = body::fit(&of(MEDIUM), &cx.inputs.limit("body_hz")?.numbers()?);
        let taps = kept(&taps);
        let tapped: Vec<Vec<f64>> = (0..DYNAMICS.len())
            .map(|dynamic| body::levels(&of(dynamic), &taps))
            .collect();
        let medium = heard.iter().filter(|h| h.dynamic == MEDIUM);
        let medium: Vec<(f64, &[Swing])> = medium.map(|h| (h.rest.hz, &h.swings[..])).collect();
        let taps = kept(&wood.taps(&taps, &medium));
        let harder = |from: usize| {
            let steps = tapped[from].iter().zip(&tapped[from + 1]);
            median(&steps.map(|(a, b)| b - a).collect::<Vec<_>>()).unwrap_or(0.0)
        };

        let mut own: BTreeMap<u8, Vec<&Heard>> = BTreeMap::new();
        let medium = heard.iter().filter(|h| h.dynamic == MEDIUM);
        let left_out = cx.inputs.limit("left_out")?.numbers()?;
        let kept =
            |h: &&&Heard| h.string == string_of(h.key) && !left_out.contains(&f64::from(h.key));
        for h in medium.filter(kept) {
            own.entry(h.key).or_default().push(h);
        }
        let mut strings = Vec::new();
        for string in 0..STRINGS.len() {
            // Each is evened with those on its own string.
            let on = own.iter().filter(|(key, _)| string_of(**key) == string);
            let on = on.map(|(&key, takes)| {
                let takes: Vec<&[Swing]> = takes.iter().map(|h| &h.swings[..]).collect();
                (
                    key,
                    wood.string(notes::hz_of(key), &strings::between(&takes)),
                )
            });
            let on: Vec<Pluck> = on.collect();
            strings.extend(strings::evened(&on, evened, neighbours));
        }
        let mut strings = none_stands_out(&strings, limit("stands_out_db")?, neighbours);
        let plays = |string: (u8, &[Whole]), hz: f64, slip: Option<f64>| {
            tuning::heard(&taps, string, hz, slip)
        };
        // Each on a thread of its own: what comes out is the same.
        std::thread::scope(|scope| {
            for (key, swings) in &mut strings {
                scope.spawn(|| {
                    less_peaked(&plays, *key, swings);
                    *swings = levelled(
                        &plays,
                        *key,
                        swings,
                        fundamental,
                        most_peak,
                        &heard_at(*key),
                    );
                });
            }
        });
        let starts = own.iter().map(|(&key, takes)| (key, &takes[0].start[..]));
        let slips = slips(&taps, &strings, &starts.collect(), &wood);

        let both = [changes(&heard, 0), changes(&heard, 1)];
        let steps = [0, 1].map(|from_dynamic| {
            let of: Vec<&Change> = both[from_dynamic].iter().collect();
            (emphasis(&of, from), harder(from_dynamic))
        });
        let mean = |of: fn(&Emphasis) -> &Vec<(i32, f64)>| {
            let pairs = of(&steps[0].0).iter().zip(of(&steps[1].0));
            pairs.map(|(a, b)| (a.0, (a.1 + b.1) / 2.0)).collect()
        };
        let chosen = tuning::chosen().into_iter().map(|(name, _)| {
            let value = cx.inputs.fixed(&name)?.number()?;
            Ok((name, value))
        });
        let pairs = pairs(&heard);
        let chance = limit("chance")?;
        let apart = strings::spread(&pairs);
        Ok(data.fitted(Tuned {
            strings,
            spread: Spread {
                levels: apart.levels.iter().map(|level| chance * level).collect(),
                losses: chance * apart.losses,
            },
            emphasis: Emphasis {
                brighter: mean(|e| &e.brighter),
                sooner: mean(|e| &e.sooner),
            },
            harder: (steps[0].1 + steps[1].1) / 2.0,
            taps,
            chosen: chosen.collect::<Result<_>>()?,
            found: Some(Found {
                explained,
                wood: wood.thirds(),
                slips,
                steps,
                pairs: pairs.len(),
            }),
        }))
    }

    fn shipped(&self) -> Tuned {
        let string = |&(key, swings): &tuning::PluckedString<'_>| {
            let swing = |&(ratio, loss, size, phase): &Whole| {
                let ratio = f64::from(ratio) / 1e5;
                Swing {
                    partial: chiff::tuning::harp::partial_of(ratio) as u32,
                    ratio,
                    loss: f64::from(loss) / 10.0,
                    size: 10f64.powf(f64::from(size) / 2000.0),
                    phase: f64::from(phase) / 1000.0,
                }
            };
            (key, swings.iter().map(swing).collect())
        };
        let (taps, harder) = tuning::body();
        let (levels, losses) = tuning::varies();
        let [brighter, sooner] = tuning::emphasis().map(<[_]>::to_vec);
        Tuned {
            strings: tuning::strings().iter().map(string).collect(),
            spread: Spread {
                levels: levels.to_vec(),
                losses,
            },
            emphasis: Emphasis { brighter, sooner },
            taps: taps.to_vec(),
            harder,
            chosen: tuning::chosen(),
            found: None,
        }
    }

    fn emit(&self, tuned: &Tuned) -> String {
        let mut text = "use crate::synth::plucked::{PluckedString, Tap};\n".to_string();
        let levels: Vec<String> = tuned
            .spread
            .levels
            .iter()
            .map(|l| format!("{l:.1}"))
            .collect();
        let curve = |of: &[(i32, f64)], digits: usize| {
            let points = of.iter().map(|(at, v)| format!("({at}, {v:.digits$})"));
            points.collect::<Vec<_>>().join(", ")
        };
        let _ = write!(
            text,
            "\n/// How much one pluck of a string differs from another, as a standard\n\
             /// deviation: the level of each partial in dB, the last also for those above.\n\
             #[rustfmt::skip]\npub(super) const VARIES: &[f64] = &[{}];\n\
             \n/// The same of the logarithm of a partial's loss.\n\
             pub(super) const FADES: f64 = {:.2};\n\
             \n/// What an emphasis of 1 adds to a partial's level, in dB, by the semitones it lies\n\
             /// above its string's pitch, or above `BRIGHTER_FROM` where that is higher.\n\
             #[rustfmt::skip]\n\
             pub(super) const BRIGHTER: &[(i32, f64)] = &[{}];\n\
             \n/// What it adds to the logarithm of a partial's loss, by note.\n\
             #[rustfmt::skip]\n\
             pub(super) const SOONER: &[(i32, f64)] = &[{}];\n\
             \n/// By how many dB more it taps the body.\n\
             pub(super) const TAPPED_HARDER: f64 = {:.1};\n\
             \n/// The body as a pluck taps it.\n\
             #[rustfmt::skip]\npub(super) const TAPS: &[Tap] = &[\n",
            levels.join(", "),
            tuned.spread.losses,
            curve(&tuned.emphasis.brighter, 1),
            curve(&tuned.emphasis.sooner, 2),
            tuned.harder,
        );
        for (hz, loss, level, phase) in &tuned.taps {
            let _ = writeln!(text, "    ({hz:.1}, {loss:.1}, {level:.1}, {phase:.2}),");
        }
        text += "];\n\n/// The strings, each by its key.\n\
                 #[rustfmt::skip]\npub(super) const STRINGS: &[PluckedString] = &[\n";
        for (key, swings) in &tuned.strings {
            let _ = writeln!(text, "    ({key}, &[");
            for some in swings.chunks(5) {
                let cells = some.iter().map(|s| format!("{:?}", whole(s)));
                let _ = writeln!(text, "        {},", cells.collect::<Vec<_>>().join(", "));
            }
            text += "    ]),\n";
        }
        text + "];\n"
    }

    fn report(&self, fit: &Fitted<Tuned>, _: &Selection<'_, Measured>) -> Result<String> {
        let tuned = fit.value();
        let mut text = "# The cello plucked\n\n".to_string();
        let Some(found) = &tuned.found else {
            return Ok(text);
        };
        let swings: usize = tuned.strings.iter().map(|s| s.1.len()).sum();
        let _ = writeln!(
            text,
            "{} strings of {swings} swings; plucks differ by {} pairs: {:.1?} dB, {:.2}.\n\n\
             The body explains {:.0} % of what sounds beside the strings below 650 Hz:\n\n\
             | Hz | loss per s | dB | phase |\n|---|---|---|---|",
            tuned.strings.len(),
            found.pairs,
            tuned.spread.levels,
            tuned.spread.losses,
            100.0 * found.explained,
        );
        for (hz, loss, level, phase) in &tuned.taps {
            let _ = writeln!(text, "| {hz:.1} | {loss:.1} | {level:.1} | {phase:.2} |");
        }
        for (name, (emphasis, harder)) in ["pp to mf", "mf to ff"].iter().zip(&found.steps) {
            let _ = writeln!(
                text,
                "\nFrom {name}: dB by semitones above the string {:.1?}; the logarithm of the \
                 loss by note {:.2?}; the body {harder:.1} dB harder.",
                emphasis.brighter, emphasis.sooner
            );
        }
        text +=
            "\nWhat the bowed cello's wood adds to the recorded one's:\n\n| Hz | dB |\n|---|---|\n";
        for (hz, level) in &found.wood {
            let _ = writeln!(text, "| {hz:.0} | {level:.1} |");
        }
        text += "\nHow far chiff's notes start from the recorded ones, in dB, by how long the\n\
                 string takes to slip off the finger:\n\n| keys from |";
        SLIPS.iter().for_each(|ms| text += &format!(" {ms} ms |"));
        text += &format!("\n|---{}|\n", "|---".repeat(SLIPS.len()));
        for (from, off) in RANGES.iter().zip(&found.slips) {
            let _ = write!(text, "| {from} |");
            off.iter().for_each(|off| text += &format!(" {off:.1} |"));
            text.push('\n');
        }
        Ok(text)
    }
}

/// The cello as it is plucked.
pub fn cello() -> Instrument {
    Instrument::Cello(Cello::default().technique(CelloTechnique::Pizzicato))
}

/// Runs the tool from the command line: a stage of the recipe, `listen` or `play`.
pub fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["play", out, ref strokes @ ..] => play(out, &cello(), strokes),
        ["listen", folder] => listen::write(&Workspace::here(), Path::new(folder)),
        ["play" | "listen", ..] => Err(Error::new(
            "usage: tune-cello-pizzicato play <out.wav> <keys:ms[:emphasis[:seed]]>... | listen <folder>",
        )),
        _ => return recipe::main(PizzicatoRecipe),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}
