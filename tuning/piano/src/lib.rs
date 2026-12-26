//! The piano's recipe: chiff's piano tuned to recordings: its notes, struck
//! softly to loudly, with the pedal up and down, and its release, how fast
//! the dampers damp the strings and the noise of the action falling back.
//!
//! - [`tables`]: chiff's tables of its partials, fitted;
//! - [`notes`]: the notes by register and band, the recordings' and chiff's;
//! - [`knock`]: what sounds between their partials at first;
//! - [`strikes`]: how soon they are there, and what rings on below them.

use chiff::tuning::piano as tuning;
use chiff::{Instrument, InstrumentKind, Piano, PianoKind, PianoPedal};
use chiff_tune::manifest::Row;
use chiff_tune::measure::plucked;
use chiff_tune::measure::release::{self, Clear, Regions, Release, Strings, Tuned as Released};
use chiff_tune::play::play;
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{self, Context, Corpus, Fields, Recipe};
use chiff_tune::{Error, Result, Workspace};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::ExitCode;

pub mod knock;
pub mod notes;
pub mod strikes;
pub mod tables;

/// The keys of `DAMPED` in chiff's `piano/strings.rs`, and the regions the
/// action's noise is taken over: from C4 up, where the action was fitted.
const REGIONS: Regions<'static> = Regions {
    falls: &[24, 36, 48, 60, 72, 84],
    noise: &[(60, 72), (72, 88)],
};

/// The inharmonicity of a piano string at `hz`, near enough to find its
/// partials: least in the tenor.
pub fn stiffness(hz: f64) -> f64 {
    7e-4 * (hz / 440.0).powf(1.7) + 2e-4 * (27.5 / hz).powi(2)
}

/// Read to 13 dB only, before the strings the damper leaves ringing show.
pub const STRINGS: Strings = Strings {
    stiffness,
    depth: 13.0,
    clear: Clear::OfMedian(12.0),
};

/// The piano's recipe.
pub struct PianoRecipe;

/// What one file holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Measured {
    /// A key let go.
    Release(Release),
    /// A note held.
    Note(notes::Held),
}

/// The notes' fields, see [`notes::fields`], the release and chiff's tables.
pub struct Tuned {
    pub notes: Vec<(String, f64)>,
    pub release: Released,
    /// Those of [`strikes::fields`].
    pub strikes: Vec<(String, f64)>,
    /// How chiff is to differ from `notes`.
    pub ear: Ear,
    /// Those of [`tables::fields`]; none of the upright.
    pub tables: Vec<(String, f64)>,
}

/// What was chosen by ear instead of what the recordings measure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ear {
    /// How many times as far as recorded an emphasis of −1 goes.
    pub gentle: f64,
    /// How much quieter the knock is in the highest region, in dB.
    pub quieter: f64,
    /// How much louder it gets per unit of emphasis, in dB, as far up as it
    /// reaches.
    pub louder: f64,
}

impl Ear {
    /// As recorded.
    pub const NONE: Ear = Ear {
        gentle: 1.0,
        quieter: 0.0,
        louder: 0.0,
    };

    /// What `value`, recorded for `field`, is to be.
    fn of(&self, field: &str, value: f64) -> f64 {
        let (name, place) = field.split_once('.').unwrap_or((field, ""));
        let (band, region) = place.rsplit_once('.').unwrap_or((place, ""));
        let knocks = band.parse().is_ok_and(|hz: f64| hz < knock::HIGHEST);
        let top = region.parse() == Ok(knock::REGIONS[2].0);
        match name {
            "gentle_db" => self.gentle * value,
            "knock_db" if top => value - self.quieter,
            "knock_strong_db" if knocks => value + self.louder,
            "knock_gentle_db" if knocks => value - self.louder,
            _ => value,
        }
    }
}

impl Fields for Tuned {
    /// As chiff is to be: by [`Tuned::ear`].
    fn fields(&self) -> Vec<(String, f64)> {
        let notes = self.notes.iter().map(|(field, value)| {
            let value = self.ear.of(field, *value);
            (field.clone(), (100.0 * value).round() / 100.0)
        });
        let notes = notes.chain(self.release.fields());
        let notes = notes.chain(self.strikes.iter().cloned());
        notes.chain(self.tables.iter().cloned()).collect()
    }
}

impl Tuned {
    /// All fields as measured, one to a line.
    pub fn table(&self) -> String {
        let lines = self.notes.iter().cloned().chain(self.release.fields());
        let lines = lines.chain(self.strikes.iter().cloned());
        let lines = lines.chain(self.tables.iter().cloned());
        let lines = lines.map(|(field, value)| format!("{field}\t{value}\n"));
        std::iter::once("field\tvalue\n".to_string())
            .chain(lines)
            .collect()
    }
}

/// The columns of the table of all measured.
pub fn columns() -> Vec<String> {
    let release = release::columns()
        .into_iter()
        .map(|c| format!("release_{c}"));
    std::iter::once("pedal".to_string())
        .chain(plucked::columns())
        .chain(release)
        .collect()
}

/// The lines of `value` in it.
pub fn lines(value: &Measured) -> Vec<Vec<String>> {
    match value {
        Measured::Release(release) => {
            let mut line = vec![String::new(); 1 + plucked::columns().len()];
            line.extend(release::cells(release));
            vec![line]
        }
        Measured::Note(notes::Held { note, pedal, .. }) => {
            let pedal = u8::from(*pedal).to_string();
            let lines = plucked::lines(std::slice::from_ref(note)).into_iter();
            lines
                .map(|line| [vec![pedal.clone()], line].concat())
                .collect()
        }
    }
}

impl Recipe for PianoRecipe {
    const NAME: &'static str = "piano";
    const INSTRUMENT: InstrumentKind = InstrumentKind::Piano;
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "tuning/piano/piano.tsv";
    type Measured = Measured;
    type Tuned = Tuned;

    fn corpora(&self) -> Vec<&'static str> {
        vec!["vcsl-piano", "iowa-piano", "salamander"]
    }

    fn measure(&self, file: &Path, row: &Row, corpus: &Corpus<'_>) -> Result<Option<Measured>> {
        if let Some(release) = release::of_row(file, row, corpus, &STRINGS, 0.0)? {
            return Ok(Some(Measured::Release(release)));
        }
        if row.singer.as_deref() == Some("knight") {
            return Ok(None);
        }
        Ok(notes::of_row(file, row)?.map(Measured::Note))
    }

    fn columns(&self) -> Vec<String> {
        columns()
    }

    fn lines(&self, value: &Measured, _row: &Row) -> Vec<Vec<String>> {
        lines(value)
    }

    fn fit(&self, data: &Selection<'_, Measured>, cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        let items = data.items().iter();
        let named = items.map(|m| (m.row.singer.as_deref().unwrap_or("-"), &m.value));
        let (mut releases, mut held) = (Vec::new(), Vec::new());
        for (piano, value) in named {
            match value {
                Measured::Release(release) => releases.push((piano, release)),
                Measured::Note(note) => held.push((piano, note)),
            }
        }
        let up = held.iter().filter(|(_, held)| !held.pedal);
        let up: Vec<_> = up.map(|(piano, held)| (*piano, &held.note)).collect();
        Ok(data.fitted(Tuned {
            tables: tables::fields(&tables::fitted(&up)?),
            strikes: strikes::fields(held.iter().copied(), notes::GRANDS, |_| 0.0),
            notes: notes::fields(held.into_iter(), notes::GRANDS),
            // The damping of the grands: the upright is there for the noise.
            release: Released::of(releases, REGIONS, |name| name != "knight")?,
            ear: Ear {
                gentle: cx.inputs.adjust("gentle_db")?.number()?,
                quieter: cx.inputs.adjust("knock_quieter_db")?.number()?,
                louder: cx.inputs.adjust("knock_db_per_emphasis")?.number()?,
            },
        }))
    }

    /// chiff's own notes and releases, measured as the recordings are, and its
    /// tables.
    fn shipped(&self) -> Tuned {
        let instrument = Instrument::Piano(Piano::default());
        let own = notes::all_of_chiff(&Piano::default()).expect("chiff's own notes measure");
        Tuned {
            notes: notes::fields(own.iter().map(|note| ("chiff", note)), notes::CHIFF),
            strikes: strikes::fields(own.iter().map(|note| ("chiff", note)), notes::CHIFF, |_| {
                0.0
            }),
            release: Released::of_chiff(&instrument, REGIONS, &STRINGS)
                .expect("chiff's own releases measure"),
            ear: Ear::NONE,
            tables: tables::fields(&tuning::tables(PianoKind::Grand)),
        }
    }

    /// The recordings' means and the tables fitted; `tables` prints these for
    /// chiff's `piano/tables.rs`. The release's constants were set by hand.
    fn emit(&self, tuned: &Tuned) -> String {
        tuned.table()
    }

    fn report(&self, fit: &Fitted<Tuned>, _validation: &Selection<'_, Measured>) -> Result<String> {
        Ok(format!(
            "# The piano\n\nRecordings:\n\n```\n{}```\n\nchiff:\n\n```\n{}```\n",
            fit.value().table(),
            self.shipped().table()
        ))
    }
}

/// Runs the tool from the command line: a stage of the recipe, `play` or
/// `tables`.
pub fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["play", out, pedal @ ("up" | "down"), ref strokes @ ..] => {
            let pedal = match pedal {
                "down" => PianoPedal::Down,
                _ => PianoPedal::Up,
            };
            let piano = Instrument::Piano(Piano::default().pedal(pedal));
            play(out, &piano, strokes)
        }
        ["tables"] => source(),
        ["play", ..] => Err(Error::new(
            "usage: tune-piano play <out.wav> <up|down> <keys:ms[:emphasis[:seed]]>...",
        )),
        _ => return recipe::main(PianoRecipe),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

/// Prints the tables last written as chiff's source has them.
fn source() -> Result<()> {
    let path = Workspace::here().root.join(PianoRecipe::OUTPUT);
    let text = std::fs::read_to_string(&path)
        .map_err(|e| Error::new(format!("{}: {e}", path.display())))?;
    print!("{}", tables::source(&text)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_fields_are_as_chosen_by_ear() {
        let field = |name: &str, value| (name.to_string(), value);
        let nowhere = Regions {
            falls: &[],
            noise: &[],
        };
        let tuned = Tuned {
            notes: vec![
                field("strong_db.low.700", 2.0),
                field("gentle_db.low.700", -10.0),
                field("knock_db.700.67", -14.0),
                field("knock_db.87.5.79", -9.0),
                field("knock_strong_db.700.55", 1.0),
                field("knock_strong_db.2800.55", 13.0),
                field("knock_gentle_db.87.5.79", 1.0),
            ],
            release: Released::of(Vec::new(), nowhere, |_| true).unwrap(),
            strikes: Vec::new(),
            ear: Ear {
                gentle: 1.6,
                quieter: 14.0,
                louder: 4.0,
            },
            tables: Vec::new(),
        };
        let values: Vec<f64> = tuned.fields().iter().map(|f| f.1).collect();
        assert_eq!(values, [2.0, -16.0, -14.0, -23.0, 5.0, 13.0, -3.0]);
        assert!(tuned.table().contains("gentle_db.low.700\t-10\n"));
    }
}
