//! The harp's recipe: chiff's folk harp tuned to recordings of one. How
//! loud the partials of its strings start and how fast they fall.

use chiff::{Harp, HarpKind, Instrument, InstrumentKind};
use chiff_tune::manifest::Row;
use chiff_tune::measure::median;
use chiff_tune::measure::plucked::{self, Fall, Plucked};
use chiff_tune::play::play;
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{self, Context, Corpus, Fields, Recipe};
use chiff_tune::{Error, Result};
use std::path::Path;
use std::process::ExitCode;

pub mod notes;

/// The keys recorded, a whole tone apart.
const KEYS: std::ops::RangeInclusive<u8> = 36..=92;

/// The keys of the notes gathered together.
const REGISTERS: [(&str, u8, u8); 4] = [
    ("bass", 36, 47),
    ("tenor", 48, 59),
    ("middle", 60, 75),
    ("top", 76, 92),
];

/// How many partials are compared.
const PARTIALS: usize = 6;

/// The column of the levels compared, 60 ms after the pluck.
const AT: usize = 1;

/// The harp's recipe.
pub struct HarpRecipe;

/// Medians over notes: each partial's level against all of its note, in
/// dB, and its loss over the first 15 dB, per second.
pub struct Tuned(Vec<(String, f64)>);

impl Fields for Tuned {
    fn fields(&self) -> Vec<(String, f64)> {
        self.0.clone()
    }
}

impl Tuned {
    fn of(notes: &[&Plucked]) -> Tuned {
        let mut fields = Vec::new();
        for (register, low, high) in REGISTERS {
            let mut levels = vec![Vec::new(); PARTIALS];
            let mut losses = vec![Vec::new(); PARTIALS];
            for note in notes.iter().filter(|n| (low..=high).contains(&n.key)) {
                let powers = note.partials.iter().filter_map(|p| p.level(AT));
                let whole: f64 = powers.map(|l| 10f64.powf(l / 10.0)).sum();
                for (i, partial) in note.partials.iter().take(PARTIALS).enumerate() {
                    levels[i].extend(partial.level(AT).map(|l| l - 10.0 * whole.log10()));
                    losses[i].extend(partial.fall.as_ref().map(Fall::loss));
                }
            }
            for (name, values) in [("level_db", levels), ("loss", losses)] {
                for (i, values) in values.iter().enumerate() {
                    // Too few of the highest partials are heard.
                    if register == "top" && i >= 3 {
                        continue;
                    }
                    let value = median(values).unwrap_or(f64::NAN);
                    let value = (10.0 * value).round() / 10.0;
                    fields.push((format!("{name}.{register}.{}", i + 1), value));
                }
            }
        }
        Tuned(fields)
    }

    fn table(&self) -> String {
        let lines = self.0.iter();
        let lines = lines.map(|(field, value)| format!("{field}\t{value}\n"));
        std::iter::once("field\tvalue\n".to_string())
            .chain(lines)
            .collect()
    }
}

/// chiff's folk harp.
pub fn folk() -> Harp {
    Harp::default().kind(HarpKind::Folk)
}

impl Recipe for HarpRecipe {
    const NAME: &'static str = "harp";
    const INSTRUMENT: InstrumentKind = InstrumentKind::Harp;
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "tuning/harp/folk.tsv";
    type Measured = Plucked;
    type Tuned = Tuned;

    fn corpora(&self) -> Vec<&'static str> {
        vec!["vcsl-folk-harp"]
    }

    fn measure(&self, file: &Path, row: &Row, _corpus: &Corpus<'_>) -> Result<Option<Plucked>> {
        notes::of_row(file, row)
    }

    fn columns(&self) -> Vec<String> {
        plucked::columns()
    }

    fn lines(&self, value: &Plucked, _row: &Row) -> Vec<Vec<String>> {
        plucked::lines(std::slice::from_ref(value))
    }

    fn fit(&self, data: &Selection<'_, Plucked>, _cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        let notes: Vec<&Plucked> = data.items().iter().map(|m| &m.value).collect();
        Ok(data.fitted(Tuned::of(&notes)))
    }

    /// chiff's own notes, rendered and measured as the recordings are.
    fn shipped(&self) -> Tuned {
        let notes: Vec<Plucked> = KEYS
            .step_by(2)
            .map(|key| notes::of_chiff(&folk(), key).expect("chiff's own notes measure"))
            .collect();
        Tuned::of(&notes.iter().collect::<Vec<_>>())
    }

    /// The recordings' medians; the constants in chiff's `harp/folk.rs` were
    /// fitted note by note and smoothed.
    fn emit(&self, tuned: &Tuned) -> String {
        tuned.table()
    }

    fn report(&self, fit: &Fitted<Tuned>, _validation: &Selection<'_, Plucked>) -> Result<String> {
        Ok(format!(
            "# The folk harp's notes\n\nRecordings:\n\n```\n{}```\n\nchiff:\n\n```\n{}```\n",
            fit.value().table(),
            self.shipped().table()
        ))
    }
}

/// Runs the tool from the command line: a stage of the recipe, or `play`
/// or `chiff`.
pub fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["play", out, name, ref strokes @ ..] => {
            harp(name).and_then(|harp| play(out, &Instrument::Harp(harp), strokes))
        }
        ["chiff", name] => harp(name).and_then(|harp| own(&harp)),
        ["play" | "chiff", ..] => Err(Error::new(
            "usage: tune-harp play <out.wav> <concert|folk> <keys:ms>...\n       \
             tune-harp chiff <concert|folk>",
        )),
        _ => return recipe::main(HarpRecipe),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

fn harp(name: &str) -> Result<Harp> {
    match name {
        "concert" => Ok(Harp::default()),
        "folk" => Ok(folk()),
        _ => Err(Error::new(format!("no harp {name:?}"))),
    }
}

/// Prints `harp`'s notes on the keys recorded, measured, as the
/// recordings' table.
fn own(harp: &Harp) -> Result<()> {
    println!("path\tsinger\tsplit\t{}", plucked::columns().join("\t"));
    for key in KEYS.step_by(2) {
        for line in plucked::lines(&[notes::of_chiff(harp, key)?]) {
            println!("chiff\t-\t-\t{}", line.join("\t"));
        }
    }
    Ok(())
}
