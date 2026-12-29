//! The guitar's recipe: chiff's guitars tuned to recordings.
//!
//! - [`strings`]: the strings' tone, losses and stiffness, and the body, from
//!   the partials of all notes;
//! - [`body`]: the body as resonances over a smooth curve;
//! - [`fit`]: chiff's constants from these, and what is chosen by hand;
//! - [`notes`]: the notes measured, the recordings' and chiff's own.
//!
//! Beside the constants it compares how the partials of low and high notes lie
//! against each other, how fast they fall, and how fast they do once the
//! strings are let go.

use chiff::tuning::guitar as tuning;
use chiff::{Guitar, GuitarAttack, GuitarKind, Instrument, InstrumentKind};
use chiff_tune::manifest::Row;
use chiff_tune::measure::median;
use chiff_tune::measure::plucked::{self, Fall, Plucked};
use chiff_tune::measure::release::{self, Clear, Regions, Release, Strings, Tuned as Released};
use chiff_tune::play::play;
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{self, Context, Corpus, Fields, Recipe};
use chiff_tune::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;

pub mod body;
pub mod curve;
pub mod fit;
pub mod notes;
pub mod strings;

/// A second classical guitar, played with a finger at three strengths.
const IOWA: &str = "iowa-guitar";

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

/// The keys of `DAMPED` in chiff's `guitar/strings.rs`. The hand's noise is
/// set by ear and not compared.
const REGIONS: Regions<'static> = Regions {
    falls: &[40, 52, 64, 84],
    noise: &[],
};

/// The strings of Shinyguitar, whose median inharmonicity lies around this
/// one.
const STRINGS: Strings = Strings {
    stiffness: |_| 1e-4,
    depth: 13.0,
    clear: Clear::OfMedian(12.0),
};

/// The guitar's recipe.
pub struct GuitarRecipe;

/// What one file holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Measured {
    /// Strings let go.
    Release(Release),
    /// Notes left to ring.
    Notes(Vec<Plucked>),
}

/// Medians over notes: the partials' levels against the note's below
/// 500 Hz, in dB, and their losses over the first 15 dB, per second; the
/// strings let go; and chiff's constants.
pub struct Tuned {
    notes: Vec<(String, f64)>,
    release: Released,
    constants: Vec<(String, f64)>,
    /// What the recordings gave where `constants` have a value chosen by hand
    /// or adjusted.
    instead_of: BTreeMap<String, f64>,
}

impl Fields for Tuned {
    fn fields(&self) -> Vec<(String, f64)> {
        let constants = self.constants.iter().cloned();
        let notes = self.notes.iter().cloned();
        let notes = notes.chain(self.release.fields());
        notes.chain(constants).collect()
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
                let bass = median(
                    &found(0.0, 500.0)
                        .filter_map(|p| p.level(AT))
                        .collect::<Vec<_>>(),
                );
                for (i, hz) in BANDS.iter().enumerate() {
                    let edge = 2f64.sqrt();
                    for partial in found(hz / edge, hz * edge) {
                        if let (Some(level), Some(bass)) = (partial.level(AT), bass) {
                            levels[i].push(level - bass);
                        }
                        losses[i].extend(partial.fall.as_ref().map(Fall::loss));
                    }
                }
            }
            for (name, values) in [("level_db", levels), ("loss", losses)] {
                for (hz, values) in BANDS.iter().zip(values) {
                    let value = median(&values).unwrap_or(f64::NAN);
                    let value = (10.0 * value).round() / 10.0;
                    fields.push((format!("{name}.{guitar}.{register}.{hz}"), value));
                }
            }
        }
        fields
    }

    fn table(&self) -> String {
        let mut table = "field\trecordings\tafter inputs.toml\n".to_string();
        for (field, value) in self.fields() {
            let line = match self.instead_of.get(&field) {
                Some(found) => format!("{field}\t{found}\t{value}\n"),
                None => format!("{field}\t{value}\t\n"),
            };
            table += &line;
        }
        table
    }
}

/// The constants chiff ships that the recipe fits, or that are chosen instead.
fn constants() -> Vec<(String, f64)> {
    let kinds = [
        GuitarKind::FlatTop,
        GuitarKind::ArchTop,
        GuitarKind::Classical,
    ];
    let mut fields = Vec::new();
    for (name, kind) in fit::KINDS.iter().zip(kinds) {
        let own = tuning::constants(kind).into_iter();
        // How loud a strum's strings are was set by hand.
        let own = own.filter(|(field, _)| !field.starts_with("level."));
        fields.extend(own.map(|(field, value)| (format!("{name}.{field}"), value)));
    }
    fields.extend(tuning::emphasis());
    fields
}

impl Recipe for GuitarRecipe {
    const NAME: &'static str = "guitar";
    const INSTRUMENT: Option<InstrumentKind> = Some(InstrumentKind::Guitar);
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "tuning/guitar/fitted.tsv";
    type Measured = Measured;
    type Tuned = Tuned;

    fn corpora(&self) -> Vec<&'static str> {
        GUITARS.iter().map(|g| g.2).chain([IOWA]).collect()
    }

    fn measure(&self, file: &Path, row: &Row, corpus: &Corpus<'_>) -> Result<Option<Measured>> {
        if let Some(release) = release::of_row(file, row, corpus, &STRINGS, 0.0)? {
            return Ok(Some(Measured::Release(release)));
        }
        Ok(notes::of_row(file, row)?.map(Measured::Notes))
    }

    fn columns(&self) -> Vec<String> {
        let release = release::columns().into_iter();
        let release = release.map(|c| format!("release_{c}"));
        plucked::columns().into_iter().chain(release).collect()
    }

    fn lines(&self, value: &Measured, _row: &Row) -> Vec<Vec<String>> {
        match value {
            Measured::Release(release) => {
                let mut line = vec![String::new(); plucked::columns().len()];
                line.extend(release::cells(release));
                vec![line]
            }
            Measured::Notes(notes) => plucked::lines(notes),
        }
    }

    fn fit(&self, data: &Selection<'_, Measured>, cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        let of = |corpus: &str| {
            let files = data.items().iter();
            let files = files.filter(|m| m.manifest().corpus == corpus);
            let notes = files.filter_map(|m| match &m.value {
                Measured::Notes(notes) if corpus == IOWA => Some(once_each(notes)),
                Measured::Notes(notes) => Some(notes.clone()),
                Measured::Release(_) => None,
            });
            notes.flatten().collect()
        };
        let fit = fit::fit(of, cx.inputs)?;
        let constants = constants().into_iter().map(|(name, _)| {
            let value = fit.chosen.get(&name);
            let value = value.ok_or_else(|| Error::new(format!("{name}: not fitted")))?;
            Ok((name, *value))
        });
        let constants: Vec<(String, f64)> = constants.collect::<Result<_>>()?;
        let mut instead_of = fit.found;
        instead_of.retain(|name, value| fit.chosen.get(name).is_some_and(|v| v != value));

        let mut fields = Vec::new();
        for (guitar, _, corpus, layer) in GUITARS {
            let items = data.items().iter();
            let notes = items
                .filter(|m| m.manifest().corpus == corpus)
                .filter_map(|m| match &m.value {
                    Measured::Notes(notes) => Some(notes),
                    Measured::Release(_) => None,
                })
                .flatten()
                .filter(|n| n.layer == layer);
            fields.extend(Tuned::of(guitar, notes));
        }
        let releases = data.items().iter().filter_map(|m| match &m.value {
            Measured::Release(release) => Some((m.manifest().corpus.as_str(), release)),
            Measured::Notes(_) => None,
        });
        Ok(data.fitted(Tuned {
            notes: fields,
            release: Released::of(releases, REGIONS, |_| true)?,
            constants,
            instead_of,
        }))
    }

    /// chiff's own notes, rendered and measured as the recordings are, and its
    /// constants.
    fn shipped(&self) -> Tuned {
        let mut fields = Vec::new();
        for (name, attack, ..) in GUITARS {
            let guitar = guitar(&format!("{name}:{attack}"));
            let notes: Vec<Plucked> = (40..=84)
                .map(|key| notes::of_chiff(&guitar, key, 0.0).expect("chiff's own notes measure"))
                .collect();
            fields.extend(Tuned::of(name, notes.iter()));
        }
        let archtop = Instrument::Guitar(guitar("arch_top:pick"));
        Tuned {
            notes: fields,
            release: Released::of_chiff(&archtop, REGIONS, &STRINGS)
                .expect("chiff's own releases measure"),
            constants: constants(),
            instead_of: BTreeMap::new(),
        }
    }

    /// The recordings' medians, and the constants as they have them and as they
    /// are after the inputs' choices, in chiff's `guitar/kinds.rs`.
    fn emit(&self, tuned: &Tuned) -> String {
        tuned.table()
    }

    fn report(&self, fit: &Fitted<Tuned>, validation: &Selection<'_, Measured>) -> Result<String> {
        let held_back = validation.items().len();
        Ok(format!(
            "# The guitar's notes\n\nRecordings ({held_back} files held back):\n\n```\n{}```\n\n\
             chiff:\n\n```\n{}```\n",
            fit.value().table(),
            self.shipped().table()
        ))
    }
}

/// The loudest of those of `notes` on one key that ring for longer than 1.5 s:
/// Iowa's files hold some keys twice.
fn once_each(notes: &[Plucked]) -> Vec<Plucked> {
    let loudest = |n: &Plucked| {
        let levels = n.partials.iter().filter_map(|p| p.levels[AT]);
        levels.fold(f64::MIN, f64::max)
    };
    let mut best: BTreeMap<u8, &Plucked> = BTreeMap::new();
    for note in notes.iter().filter(|n| n.seconds > 1.5) {
        let one = best.entry(note.key).or_insert(note);
        if loudest(note) > loudest(one) {
            *one = note;
        }
    }
    best.into_values().cloned().collect()
}

/// `kind` or `kind:attack`, the flat-top where unknown.
pub fn guitar(name: &str) -> Guitar {
    let (kind, attack) = name.split_once(':').unwrap_or((name, ""));
    let guitar = Guitar::default().kind(match kind {
        "arch_top" => GuitarKind::ArchTop,
        "classical" => GuitarKind::Classical,
        _ => GuitarKind::FlatTop,
    });
    match attack {
        "pick" => guitar.attack(GuitarAttack::Pick),
        "finger" => guitar.attack(GuitarAttack::Finger),
        _ => guitar,
    }
}

/// Runs the tool from the command line: a stage of the recipe, or `play`
/// or `chiff`.
pub fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["play", out, name, ref strokes @ ..] => {
            play(out, &Instrument::Guitar(guitar(name)), strokes)
        }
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
fn own(name: &str, emphasis: &str) -> Result<()> {
    let guitar = guitar(name);
    let emphasis = emphasis
        .parse()
        .map_err(|_| Error::new(format!("emphasis {emphasis:?}")))?;
    println!("path\tsplit\ttake\t{}", plucked::columns().join("\t"));
    for key in 40..=84 {
        for line in plucked::lines(&[notes::of_chiff(&guitar, key, emphasis)?]) {
            println!("chiff\t-\t1\t{}", line.join("\t"));
        }
    }
    Ok(())
}
