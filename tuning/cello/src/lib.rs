//! The cello's recipe: chiff's cello tuned to recordings.
//!
//! - [`scales`]: the notes of scales on each string taken apart into harmonics;
//! - [`wood`]: what they share by frequency, as resonances, and what is left to
//!   each string;
//! - [`playing`]: how a cellist moves, measured on parts of quartets and on
//!   chiff playing the same notes;
//! - [`track`]: the pitch and the filters both need.
//!
//! `emit --refit` writes the wood and the strings into chiff. How the bow moves
//! is chosen by hand (`inputs.toml`), and `check` holds what comes of it against
//! the cellist.

use chiff::InstrumentKind;
use chiff::tuning::cello as tuning;
use chiff_tune::cache;
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::play::write_wav;
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{self, Context, Corpus, Fields, Recipe};
use chiff_tune::{Error, Result, Workspace};
use playing::{Scored, Value};
use scales::{Bowed, STRINGS};
use serde::{Deserialize, Serialize};
use std::fmt::Write;
use std::path::Path;
use std::process::ExitCode;
use wood::{BRIGHT, Mode};

pub mod playing;
pub mod scales;
pub mod track;
pub mod wood;

/// The corpora: scales on each string, and the cello of quartets and a quintet.
const SCALES: &str = "iowa-cello";
const PARTS: &str = "urmp-cello";

/// How a part of detached notes is noted.
const DETACHED: &str = "detached ";

/// The wood is compared at this many points an octave, from 80 Hz to 11 kHz.
const COMPARED: f64 = 6.0;

/// The cello's recipe.
pub struct CelloRecipe;

/// What is measured on one recording.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Heard {
    /// The notes of a scale.
    Scale(Vec<Bowed>),
    /// A part: the notes of the passage compared, each its start, Hz and length,
    /// what is measured on them, and the harmonics of all notes of the part.
    Passage(Vec<[f64; 3]>, Vec<Value>, Vec<Bowed>),
    /// A part of detached notes: those of the passage compared, and how they fade.
    Detached(Vec<[f64; 3]>, Vec<Value>),
}

/// The wood and the strings, what is chosen by hand, and how it plays.
pub struct Tuned {
    modes: Vec<Mode>,
    strings: Vec<([f64; wood::HARMONICS], [f64; 4])>,
    /// By name (`[fixed]` in the inputs).
    chosen: Vec<(&'static str, Vec<f64>)>,
    /// The medians of what [`playing::measure`] measures.
    playing: Vec<(String, f64)>,
    /// How far the harmonics lie from the wood and the strings together, in dB, in
    /// the scales and in the parts, and the resonances from the curve; none of the
    /// shipped values.
    off: Option<[f64; 3]>,
}

/// Where the wood is compared, in Hz.
fn compared() -> impl Iterator<Item = f64> {
    let count = ((11_000.0f64 / 80.0).log2() * COMPARED) as i32;
    (0..=count).map(|k| 80.0 * (f64::from(k) / COMPARED).exp2())
}

impl Fields for Tuned {
    /// `wood.<Hz>`, `string.<string>.<harmonic>` and `bright.<string>.<Hz>` in dB,
    /// `chosen.<name>.<number>`, and what [`playing::names`] lists.
    fn fields(&self) -> Vec<(String, f64)> {
        let wood = compared().map(|hz| {
            let level = wood::gain_at(&self.modes, hz);
            (format!("wood.{hz:.0}"), level)
        });
        let mut fields: Vec<_> = wood.collect();
        for (name, (harmonics, bright)) in STRINGS.iter().zip(&self.strings) {
            let harmonics = (1..).zip(harmonics);
            fields.extend(harmonics.map(|(n, db)| (format!("string.{name}.{n}"), *db)));
            let bright = BRIGHT.iter().zip(bright);
            fields.extend(bright.map(|(hz, db)| (format!("bright.{name}.{hz}"), *db)));
        }
        for (name, values) in &self.chosen {
            let values = values.iter().enumerate();
            fields.extend(values.map(|(i, value)| (format!("chosen.{name}.{i}"), *value)));
        }
        fields.extend(self.playing.iter().cloned());
        fields
    }
}

/// Where the notes of the part of `row` are listed, by path in its corpus; none
/// where `row` is no part.
fn score_of(row: &Row) -> Option<String> {
    let part = row.note.starts_with("cello ") || row.note.starts_with(DETACHED);
    part.then(|| row.path.replace("AuSep_", "Notes_").replace(".wav", ".txt"))
}

/// The notes listed at `score`.
fn all_notes(score: &Path) -> Result<Vec<Scored>> {
    let text = std::fs::read_to_string(score)
        .map_err(|e| Error::new(format!("{}: {e}", score.display())))?;
    playing::scored(&text)
}

/// The passage of the part of `row`, noted `cello <from>-<to>` or `detached
/// <from>-<to>` in s, its audio at
/// `file` and all its notes at `score`.
fn passage(file: &Path, score: &Path, row: &Row) -> Result<(Audio, Vec<Scored>)> {
    let wrong = || Error::new(format!("{}: want cello or detached <from>-<to>", row.path));
    let number = |text: &str| text.parse::<f64>().ok();
    let within = row.note.strip_prefix("cello ");
    let within = within.or_else(|| row.note.strip_prefix(DETACHED));
    let (from, to) = within.and_then(|w| w.split_once('-')).ok_or_else(wrong)?;
    let within = number(from).ok_or_else(wrong)?..number(to).ok_or_else(wrong)?;
    let mut notes = all_notes(score)?;
    notes.retain(|note| within.contains(&note.start));
    playing::passage(&Audio::read_wav(file)?, &notes).ok_or_else(wrong)
}

impl Recipe for CelloRecipe {
    const NAME: &'static str = "cello";
    const INSTRUMENT: Option<InstrumentKind> = Some(InstrumentKind::Cello);
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "crates/chiff/src/instrument/cello/recorded.rs";
    type Measured = Heard;
    type Tuned = Tuned;

    fn corpora(&self) -> Vec<&'static str> {
        vec![SCALES, PARTS]
    }

    fn measure(&self, file: &Path, row: &Row, corpus: &Corpus<'_>) -> Result<Option<Heard>> {
        if corpus.manifest.corpus == SCALES {
            return Ok(Some(Heard::Scale(scales::measure(
                &Audio::read_aiff(file)?,
                row,
            )?)));
        }
        let Some(score) = score_of(row) else {
            return Ok(None);
        };
        let score = corpus.file(&score)?;
        if row.note.starts_with(DETACHED) {
            let (audio, notes) = passage(file, &score, row)?;
            let values = playing::fades(&audio, &notes);
            let notes = notes.iter().map(|n| [n.start, n.hz, n.length]).collect();
            return Ok(Some(Heard::Detached(notes, values)));
        }
        let whole = playing::levels(&Audio::read_wav(file)?, &all_notes(&score)?);
        let (audio, notes) = passage(file, &score, row)?;
        let values = playing::measure(&audio, &notes);
        let notes = notes.iter().map(|n| [n.start, n.hz, n.length]).collect();
        Ok(Some(Heard::Passage(notes, values, whole)))
    }

    fn columns(&self) -> Vec<String> {
        ["string", "loud", "hz", "levels_db"]
            .map(String::from)
            .to_vec()
    }

    fn lines(&self, value: &Heard, _row: &Row) -> Vec<Vec<String>> {
        let Heard::Scale(notes) = value else {
            return Vec::new();
        };
        let line = |note: &Bowed| {
            let levels = note.levels.iter().map(|level| format!("{level:.1}"));
            vec![
                STRINGS[note.string].to_string(),
                note.loud.to_string(),
                format!("{:.2}", note.hz),
                levels.collect::<Vec<_>>().join(" "),
            ]
        };
        notes.iter().map(line).collect()
    }

    fn summary(&self, measured: &[&Heard]) -> String {
        let count = |heard: &&Heard| match heard {
            Heard::Scale(notes) => notes.len(),
            Heard::Passage(_, _, whole) => whole.len(),
            Heard::Detached(notes, _) => notes.len(),
        };
        format!("{} notes", measured.iter().map(count).sum::<usize>())
    }

    fn fit(&self, data: &Selection<'_, Heard>, cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        let heard = data.items().iter().map(|m| &m.value);
        let notes = heard.clone().filter_map(|heard| match heard {
            Heard::Scale(notes) => Some(notes),
            Heard::Passage(..) | Heard::Detached(..) => None,
        });
        let notes: Vec<&Bowed> = notes.flatten().collect();
        let failed = || Error::new("the wood does not fit");
        let curve = wood::curve(&notes).ok_or_else(failed)?;
        let parts = heard.clone().filter_map(|heard| match heard {
            Heard::Passage(_, _, whole) => Some(whole),
            Heard::Scale(_) | Heard::Detached(..) => None,
        });
        let parts: Vec<&Bowed> = parts.flatten().collect();
        let (points, played_off) = wood::another(&parts, &curve).ok_or_else(failed)?;
        let modes = wood::modes(&points).ok_or_else(failed)?;
        let near = points.iter().filter(|p| p.0 >= 80.0 && p.0 <= 11_000.0);
        let missed = near.map(|&(hz, db)| (wood::gain_at(&modes, hz) - db).powi(2));
        let missed: Vec<f64> = missed.collect();
        let missed = (missed.iter().sum::<f64>() / missed.len() as f64).sqrt();
        let chosen = tuning::chosen().into_iter().map(|(name, _)| {
            let entry = cx.inputs.fixed(name)?;
            Ok((name, entry.numbers()?))
        });
        let values = heard.filter_map(|heard| match heard {
            Heard::Passage(_, values, _) | Heard::Detached(_, values) => Some(values),
            Heard::Scale(_) => None,
        });
        Ok(data.fitted(Tuned {
            modes,
            strings: curve.strings,
            chosen: chosen.collect::<Result<_>>()?,
            playing: playing::medians(values.flatten()),
            off: Some([curve.off, played_off, missed]),
        }))
    }

    /// Its passages are those measured last: their notes played by chiff.
    fn shipped(&self) -> Tuned {
        let play = || -> Result<Vec<(String, f64)>> {
            let measured = recipe::measured(self, &Workspace::here())?;
            let mut values = Vec::new();
            for measured in &measured {
                let (notes, detached) = match &measured.value {
                    Heard::Scale(_) => continue,
                    Heard::Passage(notes, ..) => (notes, false),
                    Heard::Detached(notes, _) => (notes, true),
                };
                let notes = notes
                    .iter()
                    .map(|&[start, hz, length]| Scored { start, hz, length });
                let notes: Vec<Scored> = notes.collect();
                let played = playing::played(&notes)?;
                values.extend(if detached {
                    playing::fades(&played, &notes)
                } else {
                    playing::measure(&played, &notes)
                });
            }
            Ok(playing::medians(values.iter()))
        };
        Tuned {
            modes: tuning::modes(),
            strings: tuning::strings().to_vec(),
            chosen: tuning::chosen(),
            playing: play().expect("chiff plays the passages measured"),
            off: None,
        }
    }

    fn emit(&self, tuned: &Tuned) -> String {
        let mut text =
            "/// A resonance of the wood: its Hz, its quality, and what it answers in phase\n\
             /// with the string and a quarter of a period off.\n\
             pub(super) type Mode = (f64, f64, f64, f64);\n\n\
             /// The wood, as the bridge drives it.\n\
             #[rustfmt::skip]\npub(super) const MODES: &[Mode] = &[\n"
                .to_string();
        for [hz, quality, along, across] in &tuned.modes {
            let _ = writeln!(
                text,
                "    ({hz:.1}, {quality:.1}, {along:.3}, {across:.3}),"
            );
        }
        text += "];\n\n\
             /// Of the C, G, D and A string: its first sixteen harmonics in dB beside those\n\
             /// of a string drawn aside and let slip once a period (1/n), and what it gives\n\
             /// in dB beside that at 1, 2, 4 and 8 kHz whatever the harmonic.\n\
             #[rustfmt::skip]\n\
             pub(super) const STRINGS: [([f64; 16], [f64; 4]); 4] = [\n";
        let list = |values: &[f64]| {
            // Adding 0 leaves no -0.0.
            let cells = values
                .iter()
                .map(|v| format!("{:.1}", (v * 10.0).round() / 10.0 + 0.0));
            cells.collect::<Vec<_>>().join(", ")
        };
        for (harmonics, bright) in &tuned.strings {
            let _ = writeln!(text, "    ([{}], [{}]),", list(harmonics), list(bright));
        }
        text + "];\n"
    }

    fn report(&self, fit: &Fitted<Tuned>, _: &Selection<'_, Heard>) -> Result<String> {
        let tuned = fit.value();
        let mut text = "# The cello\n\n".to_string();
        if let Some([off, played, missed]) = tuned.off {
            let _ = writeln!(
                text,
                "The harmonics lie {off:.1} dB (RMS) from the wood and the strings together\n\
                 in the scales, {played:.1} dB in the parts, and {} resonances {missed:.1} dB from the wood's curve.\n",
                tuned.modes.len()
            );
        }
        text += "| | the cellist | chiff |\n|---|---|---|\n";
        for ((name, theirs), (_, ours)) in tuned.playing.iter().zip(self.shipped().playing) {
            let _ = writeln!(text, "| {name} | {theirs:.2} | {ours:.2} |");
        }
        Ok(text)
    }
}

/// Writes each passage into `folder`: as recorded, and as chiff plays its notes,
/// as loud on the whole.
fn listen(folder: &Path) -> Result<()> {
    let ws = Workspace::here();
    let manifest = ws.manifest(PARTS)?;
    cache::verify(&ws.cache, &manifest, &manifest.rows)?;
    std::fs::create_dir_all(folder)
        .map_err(|e| Error::new(format!("{}: {e}", folder.display())))?;
    let power = |x: &[f64]| x.iter().map(|x| x * x).sum::<f64>() / x.len() as f64;
    for row in &manifest.rows {
        let Some(score) = score_of(row) else {
            continue;
        };
        let score = ws.cache.raw(PARTS).join(score);
        let (recorded, notes) = passage(&ws.cache.file(PARTS, row), &score, row)?;
        let played = playing::played(&notes)?;
        let gain = (power(&played.samples) / power(&recorded.samples)).sqrt();
        let name = Path::new(&row.path).file_stem().unwrap_or_default();
        let name = name.to_string_lossy();
        for (what, audio, gain) in [("recorded", &recorded, gain), ("chiff", &played, 1.0)] {
            let samples = audio.samples.iter().map(|x| (x * gain) as f32);
            let path = folder.join(format!("{name}-{what}.wav"));
            write_wav(&path, audio.rate, &samples.collect::<Vec<f32>>())?;
        }
    }
    Ok(())
}

/// Runs the tool from the command line: a stage of the recipe or `listen`.
pub fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["listen", folder] => listen(Path::new(folder)),
        ["listen", ..] => Err(Error::new("usage: tune-cello listen <folder>")),
        _ => return recipe::main(CelloRecipe),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}
