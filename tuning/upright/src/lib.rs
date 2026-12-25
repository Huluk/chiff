//! The upright piano's recipe: chiff's upright tuned to recordings of three:
//! its notes, struck softly to loudly, and its release.

use chiff::{Instrument, InstrumentKind, Piano, PianoKind};
use chiff_tune::Result;
use chiff_tune::manifest::Row;
use chiff_tune::measure::release::{self, Regions, Tuned as Released};
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{self, Context, Corpus, Recipe};
use std::path::Path;
use std::process::ExitCode;
use tune_piano::fit::{self, Plan, Source};
use tune_piano::notes::{self, Layers};
use tune_piano::{Measured, STRINGS, Tuned, strikes};

/// Which layers of each upright are taken as chiff's emphasis −1, 0 and 1.
const UPRIGHTS: &Layers = &[
    ("meta", [1, 3, 4]),
    ("knight", [1, 2, 0]),
    ("yamaha-upright", [1, 2, 3]),
];

/// The keys of `DAMPED` in chiff's `piano/strings.rs`, and the regions the
/// action's noise is taken over.
const REGIONS: Regions<'static> = Regions {
    falls: &[24, 36, 48, 60, 72, 84],
    noise: &[(60, 72), (72, 88)],
};

/// The upright's recipe.
pub struct UprightRecipe;

/// chiff's upright.
pub fn upright() -> Piano {
    Piano::default().kind(PianoKind::Upright)
}

impl Recipe for UprightRecipe {
    const NAME: &'static str = "upright";
    const INSTRUMENT: InstrumentKind = InstrumentKind::Piano;
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "tuning/upright/upright.tsv";
    type Measured = Measured;
    type Tuned = Tuned;

    fn corpora(&self) -> Vec<&'static str> {
        vec!["meta-piano", "vcsl-upright"]
    }

    fn measure(&self, file: &Path, row: &Row, corpus: &Corpus<'_>) -> Result<Option<Measured>> {
        if let Some(release) = release::of_row(file, row, corpus, &STRINGS, 0.0)? {
            return Ok(Some(Measured::Release(release)));
        }
        Ok(notes::of_row(file, row)?.map(|(note, strike)| Measured::Note(note, strike)))
    }

    fn columns(&self) -> Vec<String> {
        tune_piano::columns()
    }

    fn lines(&self, value: &Measured, _row: &Row) -> Vec<Vec<String>> {
        tune_piano::lines(value)
    }

    fn fit(&self, data: &Selection<'_, Measured>, _cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        let items = data.items().iter();
        let named = items.map(|m| (m.row.singer.as_deref().unwrap_or("-"), &m.value));
        let (mut releases, mut held) = (Vec::new(), Vec::new());
        for (piano, value) in named {
            match value {
                // The Yamaha's are cut: all of them fall in some 12 ms, to
                // silence.
                Measured::Release(_) if piano == "yamaha-upright" => {}
                Measured::Release(release) => releases.push((piano, release)),
                Measured::Note(note, strike) => held.push((piano, note, strike)),
            }
        }
        Ok(data.fitted(Tuned {
            notes: notes::fields(held.iter().map(|&(piano, note, _)| (piano, note)), UPRIGHTS),
            strikes: strikes::fields(held.iter().copied(), UPRIGHTS, from_hz),
            release: Released::of(releases, REGIONS, |_| true)?,
            gentle: 1.0,
        }))
    }

    /// chiff's own notes and releases, measured as the recordings are.
    fn shipped(&self) -> Tuned {
        let mut own = notes::all_of_chiff(&upright()).expect("chiff's own notes measure");
        // None of the recordings has the pedal down.
        own.retain(|((_, pedal), _)| !pedal);
        let starts = own.iter().map(|(note, strike)| ("chiff", note, strike));
        Tuned {
            notes: notes::fields(own.iter().map(|(note, _)| ("chiff", note)), notes::CHIFF),
            strikes: strikes::fields(starts, notes::CHIFF, |_| 0.0),
            release: Released::of_chiff(&Instrument::Piano(upright()), REGIONS, &STRINGS)
                .expect("chiff's own releases measure"),
            gentle: 1.0,
        }
    }

    fn emit(&self, tuned: &Tuned) -> String {
        tuned.table()
    }

    fn report(&self, fit: &Fitted<Tuned>, _validation: &Selection<'_, Measured>) -> Result<String> {
        Ok(format!(
            "# The upright\n\nRecordings:\n\n```\n{}```\n\nchiff:\n\n```\n{}```\n",
            fit.value().table(),
            self.shipped().table()
        ))
    }
}

/// Below these Hz the recordings of a piano lack what sounds.
fn from_hz(piano: &str) -> f64 {
    let source = PLAN.sources.iter().find(|s| s.name == piano);
    source.map_or(0.0, |s| s.from_hz)
}

/// How they are read. The Yamaha is recorded without its lowest partials.
const PLAN: Plan = Plan {
    kind: PianoKind::Upright,
    sources: &[
        Source {
            name: "meta",
            plain: 3,
            falls_from: 2,
            strong: &[(2, 4)],
            gentle: &[(1, 3)],
            share: 1.0,
            from_hz: 0.0,
        },
        Source {
            name: "knight",
            plain: 2,
            falls_from: 2,
            strong: &[],
            gentle: &[(1, 2)],
            share: 1.0,
            from_hz: 0.0,
        },
        Source {
            name: "yamaha-upright",
            plain: 2,
            falls_from: 2,
            strong: &[(2, 3)],
            gentle: &[(1, 2)],
            share: 1.0,
            from_hz: 170.0,
        },
    ],
    start: Some(PianoKind::Grand),
    scaled: true,
    most: [22.0, 24.0],
};

/// Runs a stage of the recipe from the command line, or `tables`.
pub fn main() -> ExitCode {
    if std::env::args().skip(1).eq(["tables"]) {
        return match fit::run(&UprightRecipe, &PLAN, tune_piano::note_of) {
            Ok(text) => {
                println!("{text}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::from(2)
            }
        };
    }
    recipe::main(UprightRecipe)
}
