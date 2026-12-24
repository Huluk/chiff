//! The guitar's recipe: chiff's guitars tuned to recordings. How the
//! partials of low and high notes lie against each other, and how fast they
//! fall.

use chiff::{Guitar, InstrumentKind};
use chiff_tune::manifest::Row;
use chiff_tune::measure::plucked::{Fall, Partial, Plucked};
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{self, Context, Corpus, Fields, Recipe};
use chiff_tune::{Error, Result};
use std::path::Path;
use std::process::ExitCode;

pub mod notes;
pub mod play;

/// Each guitar's name and attack, the corpus it is compared with and the
/// layer of it played as chiff's emphasis 0.
const GUITARS: [(&str, &str, &str, u8); 3] = [
    ("flat_top", "pick", "meta-steel-guitar", 2),
    ("arch_top", "pick", "shinyguitar", 3),
    ("classical", "finger", "meta-nylon-guitar", 1),
];

/// The keys of the notes counted as low and as high.
const REGISTERS: [(&str, u8, u8); 2] = [("low", 40, 54), ("high", 55, 84)];

/// The bands partials are gathered in, by their middle in Hz, an octave
/// wide each.
const BANDS: [f64; 5] = [350.0, 700.0, 1400.0, 2800.0, 5600.0];

/// The column of the levels compared, 60 ms after the pluck.
const AT: usize = 1;

/// The guitar's recipe.
pub struct GuitarRecipe;

/// Medians over notes: the partials' levels against the note's below
/// 500 Hz, in dB, and their losses over the first 15 dB, per second.
pub struct Tuned(Vec<(String, f64)>);

impl Fields for Tuned {
    fn fields(&self) -> Vec<(String, f64)> {
        self.0.clone()
    }
}

impl Tuned {
    fn of<'a>(guitar: &str, notes: impl Iterator<Item = &'a Plucked>) -> Vec<(String, f64)> {
        let notes: Vec<&Plucked> = notes.collect();
        let mut fields = Vec::new();
        for (register, low, high) in REGISTERS {
            let (mut levels, mut losses) = (vec![Vec::new(); 5], vec![Vec::new(); 5]);
            for note in notes.iter().filter(|n| (low..=high).contains(&n.key)) {
                let found = |low: f64, high: f64| {
                    let within = note.partials.iter();
                    within.filter(move |p| p.hz >= low && p.hz < high)
                };
                let bass = median(found(0.0, 500.0).filter_map(level).collect());
                for (i, hz) in BANDS.iter().enumerate() {
                    let edge = 2f64.sqrt();
                    for partial in found(hz / edge, hz * edge) {
                        if let (Some(level), Some(bass)) = (level(partial), bass) {
                            levels[i].push(level - bass);
                        }
                        losses[i].extend(partial.fall.as_ref().map(loss));
                    }
                }
            }
            for (name, values) in [("level_db", levels), ("loss", losses)] {
                for (hz, values) in BANDS.iter().zip(values) {
                    let value = median(values).unwrap_or(f64::NAN);
                    let value = (10.0 * value).round() / 10.0;
                    fields.push((format!("{name}.{guitar}.{register}.{hz}"), value));
                }
            }
        }
        fields
    }

    fn table(&self) -> String {
        let lines = self.0.iter();
        let lines = lines.map(|(field, value)| format!("{field}\t{value}\n"));
        std::iter::once("field\tvalue\n".to_string())
            .chain(lines)
            .collect()
    }
}

/// A partial's level, that of the noise around it where it does not stand
/// out: left out instead, a recording would seem brighter than it is.
fn level(partial: &Partial) -> Option<f64> {
    partial.levels[AT].or(partial.between[AT])
}

/// The loss per second at which a partial falls by its first 15 dB.
fn loss(fall: &Fall) -> f64 {
    let slow = 10f64.powf(fall.rest.min(0.0) / 10.0);
    let level = |t: f64| {
        let fast = (1.0 - slow) * (-2.0 * fall.fast * t).exp();
        10.0 * (fast + slow * (-2.0 * fall.slow * t).exp() + 1e-30).log10()
    };
    let (mut low, mut high) = (0.0, 60.0);
    for _ in 0..40 {
        let middle = (low + high) / 2.0;
        if level(middle) > -15.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    15.0 / 8.686 / low
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied()
}

impl Recipe for GuitarRecipe {
    const NAME: &'static str = "guitar";
    const INSTRUMENT: InstrumentKind = InstrumentKind::Guitar;
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "tuning/guitar/notes.tsv";
    type Measured = Vec<Plucked>;
    type Tuned = Tuned;

    fn corpora(&self) -> Vec<&'static str> {
        GUITARS.iter().map(|g| g.2).collect()
    }

    fn measure(
        &self,
        file: &Path,
        row: &Row,
        _corpus: &Corpus<'_>,
    ) -> Result<Option<Vec<Plucked>>> {
        notes::of_row(file, row)
    }

    fn columns(&self) -> Vec<String> {
        notes::columns()
    }

    fn lines(&self, value: &Vec<Plucked>, _row: &Row) -> Vec<Vec<String>> {
        notes::lines(value)
    }

    fn fit(&self, data: &Selection<'_, Vec<Plucked>>, _cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        let mut fields = Vec::new();
        for (guitar, _, corpus, layer) in GUITARS {
            let items = data.items().iter();
            let notes = items
                .filter(|m| m.manifest().corpus == corpus)
                .flat_map(|m| &m.value)
                .filter(|n| n.layer == layer);
            fields.extend(Tuned::of(guitar, notes));
        }
        Ok(data.fitted(Tuned(fields)))
    }

    /// chiff's own notes, rendered and measured as the recordings are.
    fn shipped(&self) -> Tuned {
        let mut fields = Vec::new();
        for (name, attack, ..) in GUITARS {
            let guitar = play::guitar(&format!("{name}:{attack}"));
            let notes: Vec<Plucked> = (40..=84)
                .map(|key| notes::of_chiff(&guitar, key, 0.0).expect("chiff's own notes measure"))
                .collect();
            fields.extend(Tuned::of(name, notes.iter()));
        }
        Tuned(fields)
    }

    /// The recordings' medians; the constants in chiff's `guitar/kinds.rs`
    /// were fitted note by note and rounded by hand.
    fn emit(&self, tuned: &Tuned) -> String {
        tuned.table()
    }

    fn report(
        &self,
        fit: &Fitted<Tuned>,
        validation: &Selection<'_, Vec<Plucked>>,
    ) -> Result<String> {
        let held_back = validation.items().len();
        Ok(format!(
            "# The guitar's notes\n\nRecordings ({held_back} files held back):\n\n```\n{}```\n\n\
             chiff:\n\n```\n{}```\n",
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
        ["play", out, guitar, ref strokes @ ..] => play::play(out, guitar, strokes),
        ["chiff", kind, attack, emphasis] => own(&format!("{kind}:{attack}"), emphasis),
        ["play" | "chiff", ..] => Err(Error::new(
            "usage: tune-guitar play <out.wav> <kind[:attack]> <keys:ms[:emphasis[:seed[:up]]]>...\n       \
             tune-guitar chiff <kind> <attack> <emphasis>",
        )),
        _ => return recipe::main(GuitarRecipe),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

/// Prints chiff's notes from E2 to C6, measured, as the recordings' table.
fn own(guitar: &str, emphasis: &str) -> Result<()> {
    let guitar: Guitar = play::guitar(guitar);
    let emphasis = emphasis
        .parse()
        .map_err(|_| Error::new(format!("emphasis {emphasis:?}")))?;
    println!("path\tsplit\ttake\t{}", notes::columns().join("\t"));
    for key in 40..=84 {
        for line in notes::lines(&[notes::of_chiff(&guitar, key, emphasis)?]) {
            println!("chiff\t-\t1\t{}", line.join("\t"));
        }
    }
    Ok(())
}
