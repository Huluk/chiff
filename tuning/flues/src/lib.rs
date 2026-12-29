//! The recipe of the organ's flue stops: the harmonics of their pipes and how
//! these speak, from recordings of organs pipe by pipe.

mod pipe;

use chiff::tuning::flues as tuning;
use chiff::{
    Instrument, InstrumentKind, Micros, Note, Organ, OrganStop, Registration, Renderer, Sound,
};
use chiff_tune::inputs::Inputs;
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::play::write_wav;
use chiff_tune::provenance::{Fitted, Measured, Selection};
use chiff_tune::recipe::{Context, Corpus, Fields, Recipe};
use chiff_tune::{Error, Result, Workspace, cache};
use pipe::Pipe;
use std::fmt::Write;
use std::path::Path;

/// The level in dB at which chiff leaves a partial out.
const SILENT: f64 = -60.0;

/// The rate `listen` renders at.
const RATE: u32 = 44_100;

/// The corpora: Piteå's organ and the Versilian library's.
const CORPORA: [&str; 2] = ["pitea", "vcsl-organ"];

/// The pipes of the Principal, which the other stops are compared with.
const PRINCIPAL: &str = "pitea:HVPrincipal8";

/// A voice fitted.
struct Stop {
    /// Its name in the inputs and in what is written.
    name: &'static str,
    /// What a comment calls it.
    title: &'static str,
    /// The recorded stops it is measured on, as `corpus:folder`; None where the
    /// inputs name them.
    on: Option<&'static str>,
    stop: OrganStop,
    /// Whether its level follows the recorded one along the keys.
    levelled: bool,
}

const STOPS: [Stop; 7] = [
    Stop {
        name: "principal",
        title: "The Principal 8′, and the Mixture",
        on: Some(PRINCIPAL),
        stop: OrganStop::Principal8,
        levelled: false,
    },
    Stop {
        name: "gedackt",
        title: "The Gedackt 8′, pooled from four stopped stops",
        on: None,
        stop: OrganStop::Gedackt8,
        levelled: false,
    },
    Stop {
        name: "octave",
        title: "The Octave 4′",
        on: Some("pitea:HVOktava4"),
        stop: OrganStop::Octave4,
        levelled: true,
    },
    Stop {
        name: "quint",
        title: "The Quint 2⅔′",
        on: Some("pitea:POSKvinta223"),
        stop: OrganStop::Quint2_2_3,
        levelled: true,
    },
    Stop {
        name: "superoctave",
        title: "The Superoctave 2′",
        on: Some("pitea:HVOktava2"),
        stop: OrganStop::Superoctave2,
        levelled: true,
    },
    Stop {
        name: "bourdon",
        title: "The Bourdon 16′",
        on: Some("pitea:SVBorduna16"),
        stop: OrganStop::Bourdon16,
        levelled: false,
    },
    Stop {
        name: "flute",
        title: "The Flute 4′, a Koppelflöte",
        on: Some("pitea:POSKoppelflojt4"),
        stop: OrganStop::Flute4,
        levelled: false,
    },
];

/// The recipe of the flue stops.
pub struct FluesRecipe;

/// A voice as chiff has it: rows by the MIDI note its pipes sound.
#[derive(Debug, Clone, PartialEq)]
pub struct Voice {
    name: String,
    /// The partials in dB against the first.
    harmonics: Vec<(i32, Vec<f64>)>,
    /// Milliseconds the first partial fades in over.
    broad: Vec<(i32, f64)>,
    /// The fades of the others, as parts of that.
    leads: Vec<(i32, Vec<f64>)>,
    /// How far each partial drifts in level, in dB RMS.
    drift: Vec<(i32, Vec<f64>)>,
    /// The wind from one harmonic to the next, in dB against the tone.
    wind: Vec<(i32, f64)>,
    /// How loud its first partial is, in dB against the stop's level.
    levels: Vec<(i32, f64)>,
    /// That level against the Principal's first partial, as recorded; for the
    /// report.
    recorded: Option<f64>,
}

/// The voices fitted.
#[derive(Debug, Clone, PartialEq)]
pub struct Voices {
    voices: Vec<Voice>,
    /// How far each recorded stop lies from its voice, for the report: the
    /// stop, the voice's name, and how far off it is, pipe by pipe and together,
    /// and together from the Principal's voice; then how loud it was recorded
    /// against the Principal, by the medians.
    against: Vec<(String, String, [f64; 4])>,
}

impl Fields for Voices {
    fn fields(&self) -> Vec<(String, f64)> {
        let mut fields = Vec::new();
        for voice in &self.voices {
            let name = &voice.name;
            let tables = [
                ("harmonics", &voice.harmonics),
                ("leads", &voice.leads),
                ("drift", &voice.drift),
            ];
            for (kind, rows) in tables {
                for (note, values) in rows {
                    for (i, &value) in values.iter().enumerate() {
                        fields.push((format!("{name}.{kind}.{note}.{i}"), value));
                    }
                }
            }
            for (kind, rows) in [
                ("broad", &voice.broad),
                ("wind", &voice.wind),
                ("levels", &voice.levels),
            ] {
                for &(note, value) in rows {
                    fields.push((format!("{name}.{kind}.{note}"), value));
                }
            }
        }
        fields
    }
}

/// The key a file's pipe is played by and how many semitones over it the pipe
/// sounds.
fn key_of(path: &str) -> Result<(i32, f64)> {
    let wrong = || Error::new(format!("{path}: no key in its name"));
    let (folder, file) = path.rsplit_once('/').ok_or_else(wrong)?;
    if let Some(key) = file.get(..3).and_then(|key| key.parse().ok()) {
        let over = match folder {
            "SVBorduna16" => -12.0,
            "HVOktava4" | "POSKoppelflojt4" => 12.0,
            "HVOktava2" => 24.0,
            "POSKvinta223" => 12.0 * 3f64.log2(),
            _ => 0.0,
        };
        return Ok((key, over));
    }
    // `…_F#3_rr1.wav`, the C of MIDI 36 being C1.
    let name = file.rsplit('_').nth(1).ok_or_else(wrong)?;
    let (letter, octave) = name.split_at(name.len() - 1);
    let names = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let step = names.iter().position(|n| *n == letter).ok_or_else(wrong)?;
    let octave: i32 = octave.parse().map_err(|_| wrong())?;
    Ok((12 * (octave + 2) + step as i32, 0.0))
}

fn hz_of(note: f64) -> f64 {
    440.0 * 2f64.powf((note - 69.0) / 12.0)
}

fn note_of(hz: f64) -> f64 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

/// The pipes of the recorded stop `on`, by the notes they sound.
fn pipes<'a>(data: &[&'a Measured<Pipe>], on: &str) -> Result<Vec<(f64, &'a Pipe)>> {
    let (corpus, folder) = on
        .split_once(':')
        .ok_or_else(|| Error::new(format!("{on}: not corpus:folder")))?;
    let mut found = Vec::new();
    for item in data {
        let inside = item.row.path.rsplit_once('/').map_or("", |(dir, _)| dir);
        if item.manifest().corpus == corpus
            && (inside == folder || inside.ends_with(&format!("/{folder}")))
        {
            found.push((note_of(item.value.hz), &item.value));
        }
    }
    if found.is_empty() {
        return Err(Error::new(format!("{on}: no pipes")));
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(found)
}

/// What the inputs choose.
struct Choices {
    step: i32,
    reach: f64,
    level: (f64, f64),
    lead: (f64, f64),
    /// The most a partial may drift, in dB.
    drift: f64,
    /// How much louder in dB the wind is than measured.
    wind: f64,
    /// How far each pipe is moved to its neighbours, as a share, and how many
    /// semitones off a pipe is none any more.
    evened: f64,
    neighbours: f64,
    /// How far a rank's level may move from its median, in dB.
    levels: f64,
}

impl Choices {
    fn of(inputs: &Inputs) -> Result<Choices> {
        let bounds = |name: &str| match inputs.limit(name)?.numbers()?[..] {
            [low, high] => Ok((low, high)),
            _ => Err(Error::new(format!("limits.{name}: not two numbers"))),
        };
        Ok(Choices {
            step: inputs.data("step")?.number()? as i32,
            reach: inputs.data("reach")?.number()?,
            level: bounds("level")?,
            lead: bounds("lead")?,
            drift: inputs.limit("drift")?.number()?,
            wind: inputs.limit("wind")?.number()?,
            evened: inputs.limit("evened")?.number()?,
            neighbours: inputs.limit("neighbours")?.number()?,
            levels: inputs.limit("levels")?.number()?,
        })
    }
}

/// `value` to `digits` after the point.
fn rounded(value: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    // Not -0.
    (value * scale).round() / scale + 0.0
}

/// The middle of `values`, of an even count the mean of the middle two: among
/// four stops neither the brighter nor the duller of these.
fn median(values: &[f64]) -> Option<f64> {
    let mut values = values.to_vec();
    values.sort_by(f64::total_cmp);
    let (low, high) = (values.len().checked_sub(1)? / 2, values.len() / 2);
    Some((values[low] + values[high]) / 2.0)
}

/// `values` made to fall or stay from each to the next, by the means of those
/// that do not (pool adjacent violators).
fn falling(values: &[f64]) -> Vec<f64> {
    let mut pools: Vec<(f64, usize)> = Vec::new();
    for &value in values {
        pools.push((value, 1));
        while let [.., (a, n), (b, m)] = pools[..]
            && b > a
        {
            pools.truncate(pools.len() - 2);
            let count = n + m;
            pools.push(((a * n as f64 + b * m as f64) / count as f64, count));
        }
    }
    let spread = |&(value, count): &(f64, usize)| std::iter::repeat_n(value, count);
    pools.iter().flat_map(spread).collect()
}

/// The level of partial `n` (from 0) of `pipe` in dB, within the limits.
fn level_of(pipe: &Pipe, n: usize, (floor, top): (f64, f64)) -> f64 {
    pipe.levels[n].unwrap_or(floor).clamp(floor, top)
}

/// How far partial `n` of the pipe at `note` stands out from its neighbours in
/// `pipes`, the nearest counting most, in dB; 0 where there is no pipe.
fn stands_out(pipes: &[(f64, &Pipe)], note: i32, n: usize, choices: &Choices) -> f64 {
    let off = |p: &(f64, &Pipe)| (p.0 - f64::from(note)).abs();
    let Some(own) = pipes.iter().find(|p| off(p) < 0.5) else {
        return 0.0;
    };
    let (mut sum, mut count) = (0.0, 0.0);
    for pipe in pipes.iter().filter(|p| off(p) >= 0.5) {
        let weight = (1.0 - off(pipe) / choices.neighbours).max(0.0);
        sum += weight * level_of(pipe.1, n, choices.level);
        count += weight;
    }
    if count == 0.0 {
        return 0.0;
    }
    level_of(own.1, n, choices.level) - sum / count
}

/// The voice `name` of the recorded stops `on`: at each row the median of the
/// pipes within reach of each stop, then of the stops. The harmonics have a row
/// for each key, on which the pipe there of `character` stands out from its
/// neighbours, less than recorded.
fn voice(
    name: &str,
    on: &[Vec<(f64, &Pipe)>],
    character: &[(f64, &Pipe)],
    choices: &Choices,
) -> Result<Voice> {
    let lowest = on.iter().map(|pipes| pipes[0].0.round() as i32);
    let highest = on
        .iter()
        .map(|pipes| pipes[pipes.len() - 1].0.round() as i32);
    let (low, high) = (
        lowest.min().unwrap_or_default(),
        highest.max().unwrap_or_default(),
    );
    let notes: Vec<i32> = (low..=high).step_by(choices.step as usize).collect();
    let mut voice = Voice {
        name: name.to_owned(),
        harmonics: Vec::new(),
        broad: Vec::new(),
        leads: Vec::new(),
        drift: Vec::new(),
        wind: Vec::new(),
        levels: vec![(low, 0.0)],
        recorded: None,
    };
    let nothing = |note: i32| Error::new(format!("{name}: no pipe speaks near {note}"));
    let mut rises = Vec::new();
    for note in low..=high {
        // Of each stop the pipes that count here.
        let near: Vec<Vec<&Pipe>> = on
            .iter()
            .map(|pipes| {
                let within =
                    |p: &&(f64, &Pipe)| (p.0 - f64::from(note)).abs() < choices.reach + 0.5;
                pipes.iter().filter(within).map(|p| p.1).collect::<Vec<_>>()
            })
            .filter(|pipes| !pipes.is_empty())
            .collect();
        let middle = |of: &dyn Fn(&[&Pipe]) -> Option<f64>| {
            let each: Vec<f64> = near.iter().filter_map(|pipes| of(pipes)).collect();
            median(&each)
        };
        let level = |n: usize| {
            let (floor, top) = choices.level;
            let of = |pipes: &[&Pipe]| {
                let levels = pipes.iter().map(|p| level_of(p, n, choices.level));
                median(&levels.collect::<Vec<_>>())
            };
            let smooth = middle(&of).ok_or_else(|| nothing(note))?;
            let own = (1.0 - choices.evened) * stands_out(character, note, n, choices);
            Ok(rounded((smooth + own).clamp(floor, top), 1))
        };
        let levels = (0..pipe::PARTIALS).map(level).collect::<Result<_>>()?;
        voice.harmonics.push((note, levels));
        if !notes.contains(&note) {
            continue;
        }
        let rise = |pipes: &[&Pipe]| median(&pipes.iter().map(|p| p.rise_ms).collect::<Vec<_>>());
        rises.push(middle(&rise).ok_or_else(|| nothing(note))?);
        let mut leads: Vec<f64> = Vec::new();
        for n in 1..pipe::SPOKEN {
            let of = |pipes: &[&Pipe]| {
                let span = |n: usize| {
                    median(
                        &pipes
                            .iter()
                            .filter_map(|p| p.spans_ms[n])
                            .collect::<Vec<_>>(),
                    )
                };
                Some(span(n)? / span(0)?)
            };
            // One never heard starts as the one below it.
            let lead = middle(&of).unwrap_or(leads.last().copied().unwrap_or(1.0));
            leads.push(rounded(lead.clamp(choices.lead.0, choices.lead.1), 2));
        }
        voice.leads.push((note, leads));
        let mut drift: Vec<f64> = Vec::new();
        for n in 0..pipe::PARTIALS {
            let of = |pipes: &[&Pipe]| {
                let drifts = pipes.iter().filter_map(|p| p.drift_db[n]);
                median(&drifts.collect::<Vec<_>>())
            };
            // One never heard drifts as the one below it.
            let far = middle(&of).or(drift.last().copied()).unwrap_or(0.0);
            drift.push(rounded(far.min(choices.drift), 1));
        }
        voice.drift.push((note, drift));
        let wind =
            |pipes: &[&Pipe]| median(&pipes.iter().filter_map(|p| p.wind_db).collect::<Vec<_>>());
        // Pipes so high that no gap is measured blow as those below them.
        let last = voice.wind.last().map(|w| w.1);
        let wind = middle(&wind)
            .map(|db| rounded(db + choices.wind, 1))
            .or(last);
        voice.wind.push((note, wind.ok_or_else(|| nothing(note))?));
    }
    let rises = falling(&rises);
    voice.broad = notes
        .iter()
        .zip(rises)
        .map(|(&note, ms)| (note, rounded(ms, 0)))
        .collect();
    Ok(voice)
}

/// How loud the first partial of `pipe` is, in dB, as its file has it.
fn first_of(pipe: &Pipe) -> f64 {
    let whole: f64 = pipe
        .levels
        .iter()
        .flatten()
        .map(|l| 10f64.powf(l / 10.0))
        .sum();
    pipe.level_db - 10.0 * whole.log10()
}

/// How loud the first partial of `pipes`, played `gain` dB louder than recorded,
/// is against that of the `principal`'s pipe on the same key: by the median
/// over the keys, then along them, every step from the lowest, against that median,
/// no further from it than the limit. `over` is how many semitones a pipe
/// sounds over its key's.
fn levels(
    pipes: &[(f64, &Pipe)],
    principal: &[(f64, &Pipe)],
    gain: f64,
    over: f64,
    choices: &Choices,
) -> Result<(f64, Vec<(i32, f64)>)> {
    let own = |&(note, pipe): &(f64, &Pipe)| {
        let key = note - over;
        let other = principal.iter().find(|p| (p.0 - key).abs() < 0.5)?;
        Some((key, first_of(pipe) + gain - first_of(other.1)))
    };
    let each: Vec<(f64, f64)> = pipes.iter().filter_map(own).collect();
    let nothing = || Error::new("no pipe on a key of the Principal's");
    // The median around each key, then the mean of these, the nearest counting most.
    let middle = |key: f64| {
        let near = each
            .iter()
            .filter(|e| (e.0 - key).abs() < choices.reach + 0.5);
        median(&near.map(|e| e.1).collect::<Vec<_>>()).ok_or_else(nothing)
    };
    let middles: Vec<(f64, f64)> = each
        .iter()
        .map(|e| Ok((e.0, middle(e.0)?)))
        .collect::<Result<_>>()?;
    let smooth = |key: f64| {
        let (mut sum, mut count) = (0.0, 0.0);
        for (other, level) in &middles {
            let weight = (1.0 - (other - key).abs() / choices.neighbours).max(0.0);
            sum += weight * level;
            count += weight;
        }
        sum / count
    };
    let all: Vec<f64> = each.iter().map(|e| smooth(e.0)).collect();
    let whole = median(&all).ok_or_else(nothing)?;
    let rows = each.iter().zip(&all).step_by(choices.step as usize);
    let row = |((key, _), level): (&(f64, f64), &f64)| {
        let off = (level - whole).clamp(-choices.levels, choices.levels);
        ((key + over).round() as i32, rounded(off, 1))
    };
    Ok((whole, rows.map(row).collect()))
}

fn shipped(name: &str, voice: tuning::Rows) -> Voice {
    // The partials left out in chiff.
    let whole = |(note, mut row): (i32, Vec<f64>)| {
        row.resize(pipe::PARTIALS, SILENT);
        (note, row)
    };
    Voice {
        name: name.to_owned(),
        harmonics: voice.harmonics.into_iter().map(whole).collect(),
        broad: voice.broad,
        leads: voice.leads,
        drift: voice.drift,
        wind: voice.wind,
        levels: voice.levels,
        recorded: None,
    }
}

/// How far in dB the partials 2 to 6 of `pipes` lie from the curve of `voice`,
/// by the median: pipe by pipe, and the pipes together (their median over
/// a table row's reach).
fn off(voice: &Voice, pipes: &[(f64, &Pipe)], choices: &Choices) -> [f64; 2] {
    let at = |note: f64, n: usize| {
        let rows = &voice.harmonics;
        let last = rows.len() - 1;
        let i = rows
            .iter()
            .position(|r| f64::from(r.0) > note)
            .unwrap_or(last)
            .max(1);
        let (a, b) = (&rows[i - 1], &rows[i]);
        let t = ((note - f64::from(a.0)) / f64::from(b.0 - a.0)).clamp(0.0, 1.0);
        a.1[n] + t * (b.1[n] - a.1[n])
    };
    let level = |p: &Pipe, n: usize| p.levels[n].unwrap_or(choices.level.0).max(choices.level.0);
    let (mut alone, mut together) = (Vec::new(), Vec::new());
    for &(note, pipe) in pipes {
        for n in 1..6 {
            alone.push((level(pipe, n) - at(note, n)).abs());
            let near: Vec<f64> = pipes
                .iter()
                .filter(|p| (p.0 - note).abs() < choices.reach + 0.5)
                .map(|p| level(p.1, n))
                .collect();
            together.push((median(&near).unwrap_or_default() - at(note, n)).abs());
        }
    }
    [alone, together].map(|all| median(&all).unwrap_or_default())
}

impl Recipe for FluesRecipe {
    const NAME: &'static str = "flues";
    const INSTRUMENT: Option<InstrumentKind> = Some(InstrumentKind::Organ);
    const CREDITS: &'static str = "crates/chiff-organ/CREDITS.md";
    const OUTPUT: &'static str = "crates/chiff-organ/data/flues.rs";
    type Measured = Pipe;
    type Tuned = Voices;

    fn corpora(&self) -> Vec<&'static str> {
        CORPORA.to_vec()
    }

    fn measure(&self, file: &Path, row: &Row, _: &Corpus<'_>) -> Result<Option<Pipe>> {
        let (key, over) = key_of(&row.path)?;
        let channels = Audio::read_channels(file)?;
        let pipe = pipe::measure(&channels, hz_of(f64::from(key) + over));
        let named = |e| Error::new(format!("{}: {e}", row.path));
        pipe.map(Some).map_err(named)
    }

    fn fit(&self, data: &Selection<'_, Pipe>, cx: &Context<'_>) -> Result<Fitted<Voices>> {
        let choices = Choices::of(cx.inputs)?;
        let recorded = |pipes: &[(f64, &Pipe)]| {
            let levels: Vec<f64> = pipes.iter().map(|p| p.1.level_db).collect();
            median(&levels).unwrap_or_default()
        };
        let first = pipes(data.items(), PRINCIPAL)?;
        let own = recorded(&first);
        let principal = voice("principal", std::slice::from_ref(&first), &first, &choices)?;
        let mut against = Vec::new();
        let mut compare = |on: &str, voice: &Voice, pipes: &[(f64, &Pipe)]| {
            let [alone, together] = off(voice, pipes, &choices);
            let [_, before] = off(&principal, pipes, &choices);
            against.push((
                on.into(),
                voice.name.clone(),
                [alone, together, before, recorded(pipes) - own],
            ));
        };
        let mut voices = Vec::new();
        for stop in &STOPS {
            let names = match stop.on {
                Some(on) => vec![on.to_owned()],
                None => cx.inputs.data(&format!("stops_{}", stop.name))?.names()?,
            };
            let on: Vec<_> = names
                .iter()
                .map(|on| pipes(data.items(), on))
                .collect::<Result<_>>()?;
            let character = match stop.on {
                Some(_) => on[0].clone(),
                None => {
                    let name = cx.inputs.data(&format!("character_{}", stop.name))?;
                    let place = names.iter().position(|n| name.value.as_str() == Some(n));
                    let none = || Error::new("a character of no stop it is pooled from");
                    on[place.ok_or_else(none)?].clone()
                }
            };
            let mut voice = voice(stop.name, &on, &character, &choices)?;
            if stop.levelled {
                let gain = |name: &str| {
                    let gain = cx.inputs.data(&format!("gain_{name}"))?.number()?;
                    Ok::<f64, Error>(20.0 * gain.log10())
                };
                let gain = gain(stop.name)? - gain("principal")?;
                let over = 12.0 * (8.0 / stop.stop.footage()).log2();
                let (whole, rows) = levels(&on[0], &first, gain, over, &choices)?;
                (voice.levels, voice.recorded) = (rows, Some(whole));
            }
            for (name, pipes) in names.iter().zip(&on) {
                compare(name, &voice, pipes);
            }
            voices.push(voice);
        }
        Ok(data.fitted(Voices { voices, against }))
    }

    fn shipped(&self) -> Voices {
        let of = |stop: &Stop| {
            let voice = tuning::shipped(&chiff_organ::STOPS, stop.stop);
            shipped(stop.name, voice.expect("a flue stop"))
        };
        Voices {
            voices: STOPS.iter().map(of).collect(),
            against: Vec::new(),
        }
    }

    fn emit(&self, voices: &Voices) -> String {
        let mut text = String::from(
            "// Licence of these values: CC BY-SA 4.0 (LICENSE-CC-BY-SA-4.0).
//
// Of each voice, by the MIDI note its pipes sound: its partials in dB; the ms
// its first partial fades in over; partials 2 to 9's fades as parts of that; how
// far each partial drifts, in dB; its wind in dB; how much louder than its stop's
// level it is, in dB. Partials left out are silent.

use chiff::organ_data::FlueVoice;
",
        );
        let list = |values: &[f64]| {
            let values: Vec<String> = values.iter().map(|v| format!("{v:?}")).collect();
            values.join(", ")
        };
        for (stop, voice) in STOPS.iter().zip(&voices.voices) {
            let rows = |rows: &[(i32, Vec<f64>)]| -> String {
                let row = |(note, values): &(i32, Vec<f64>)| {
                    format!("        ({note}, &[{}]),\n", list(values))
                };
                rows.iter().map(row).collect()
            };
            let pairs = |rows: &[(i32, f64)]| {
                let pairs: Vec<String> =
                    rows.iter().map(|(n, v)| format!("({n}, {v:?})")).collect();
                pairs.join(", ")
            };
            // Without the silent partials at a row's end.
            let heard = |(note, row): &(i32, Vec<f64>)| {
                let last = row.iter().rposition(|&db| db > SILENT).unwrap_or(0);
                (*note, row[..=last].to_vec())
            };
            let harmonics: Vec<_> = voice.harmonics.iter().map(heard).collect();
            let _ = write!(
                text,
                "
/// {}.
#[rustfmt::skip]
pub(crate) const {}: FlueVoice = FlueVoice::new(
    &[
{}    ],
    &[{}],
    &[
{}    ],
    &[
{}    ],
    &[{}],
    &[{}],
);
",
                stop.title,
                stop.name.to_uppercase(),
                rows(&harmonics),
                pairs(&voice.broad),
                rows(&voice.leads),
                rows(&voice.drift),
                pairs(&voice.wind),
                pairs(&voice.levels),
            );
        }
        text
    }

    fn report(&self, fit: &Fitted<Voices>, _: &Selection<'_, Pipe>) -> Result<String> {
        let mut text = String::from(
            "# Partials 2 to 6 against the recordings, in dB, by the median\n\n\
             | Recorded stop | Voice | Each pipe | Pipes together | Together, by the Principal's voice | Level |\n\
             |---|---|---|---|---|---|\n",
        );
        for (on, voice, [alone, together, before, level]) in &fit.value().against {
            let _ = writeln!(
                text,
                "| {on} | {voice} | {alone:.1} | {together:.1} | {before:.1} | {level:+.1} |"
            );
        }
        text += "\n# First partials against the Principal's, in dB, by the median of the keys\n\n";
        for voice in &fit.value().voices {
            if let Some(level) = voice.recorded {
                let _ = writeln!(text, "- {}: {level:+.1}", voice.name);
            }
        }
        Ok(text)
    }
}

/// Writes into `to`, for each voice fitted, `<voice>-recorded.wav`, pipes of
/// Piteå's as recorded, and `<voice>-chiff.wav`, chiff's on the same keys, for
/// `chiff-tune compare`.
pub fn listen(ws: &Workspace, to: &Path) -> Result<String> {
    std::fs::create_dir_all(to).map_err(|e| Error::new(format!("{}: {e}", to.display())))?;
    let manifest = ws.manifest("pitea")?;
    let failed = |e: chiff::Error| Error::new(e.to_string());
    let mut renderer = Renderer::new(RATE)
        .map_err(failed)?
        .with_data(chiff_organ::data());
    let second = RATE as usize;
    let mut written = Vec::new();
    for stop in &STOPS {
        let folder = stop.on.unwrap_or("pitea:POSGedakt8");
        let folder = folder.trim_start_matches("pitea:");
        let (mut recorded, mut own) = (Vec::new(), Vec::new());
        for key in [36, 48, 60, 72] {
            let named = |row: &&Row| {
                let start = format!("{folder}/{key:03}");
                row.path.starts_with(&start)
            };
            let row = manifest.rows.iter().find(named);
            let row = row.ok_or_else(|| Error::new(format!("{folder}: no key {key}")))?;
            cache::verify(&ws.cache, &manifest, [row])?;
            let channels = Audio::read_channels(&ws.cache.file("pitea", row))?;
            let organ = Organ::default().registration(Registration::new(&[stop.stop]));
            let note = Note::new(
                Instrument::Organ(organ),
                hz_of(f64::from(key)),
                Micros(1_500_000),
            );
            let note = renderer.render(&Sound::Note(note)).map_err(failed)?.samples;
            let count = channels.len() as f64;
            let mixed = |i: usize| {
                let sum: f64 = channels.iter().filter_map(|c| c.samples.get(i)).sum();
                (sum / count) as f32
            };
            let mut take: Vec<f32> = (0..3 * second / 2).map(mixed).collect();
            // As loud as chiff's, and let go as shortly.
            let rms = |x: &[f32]| {
                let part = &x[second / 2..5 * second / 4];
                part.iter()
                    .map(|v| f64::from(*v).powi(2))
                    .sum::<f64>()
                    .sqrt()
            };
            let gain = (rms(&note) / rms(&take)) as f32;
            let fade = second / 20;
            let length = take.len();
            for (i, value) in take.iter_mut().enumerate() {
                *value *= gain * ((length - i) as f32 / fade as f32).min(1.0);
            }
            for (samples, sound) in [(&mut recorded, take), (&mut own, note)] {
                samples.extend(&sound);
                samples.resize(samples.len().next_multiple_of(2 * second), 0.0);
            }
        }
        for (what, samples) in [("recorded", recorded), ("chiff", own)] {
            let path = to.join(format!("{}-{what}.wav", stop.name));
            write_wav(&path, RATE, &samples)?;
            written.push(path.display().to_string());
        }
    }
    Ok(written.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_keys_of_both_libraries() {
        assert_eq!(key_of("HVOktava2/067-G.wav").unwrap(), (67, 24.0));
        let path = "Aerophones/Pipe Organ/Quiet/NT5_Man3Quiet_D#2_rr1.wav";
        assert_eq!(key_of(path).unwrap(), (51, 0.0));
        assert!(key_of("HVOktava2/G.wav").is_err());
    }

    /// The levels chosen in the inputs are those the organ has.
    #[test]
    fn has_the_levels_of_its_ranks() {
        let inputs = Inputs::parse(include_str!("../inputs.toml")).unwrap();
        let ranks = include_str!("../../../crates/chiff-organ/data/ranks.tsv");
        for (name, stop) in [
            ("octave", "octave_4"),
            ("quint", "quint_2_2_3"),
            ("superoctave", "superoctave_2"),
            ("bourdon", "bourdon_16"),
            ("flute", "flute_4"),
        ] {
            let chosen = inputs.data(&format!("rank_level_{name}")).unwrap();
            let row = ranks.lines().find_map(|line| line.strip_prefix(stop));
            let level: f64 = row.unwrap().trim().parse().unwrap();
            assert_eq!(chosen.number().unwrap(), level, "{stop}");
        }
    }

    #[test]
    fn makes_a_scale_fall() {
        assert_eq!(falling(&[5.0, 3.0, 4.0, 1.0]), [5.0, 3.5, 3.5, 1.0]);
        assert_eq!(falling(&[1.0, 2.0, 6.0]), [3.0, 3.0, 3.0]);
    }
}
