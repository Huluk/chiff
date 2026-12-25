//! The piano's recipe: chiff's piano tuned to recordings: its notes, struck
//! softly to loudly, with the pedal up and down, and its release, how fast
//! the dampers damp the strings and the noise of the action falling back.

use chiff::{Instrument, InstrumentKind, Piano, PianoKind, PianoPedal};
use chiff_tune::manifest::Row;
use chiff_tune::measure::plucked;
use chiff_tune::measure::release::{self, Clear, Regions, Release, Strings, Tuned as Released};
use chiff_tune::measure::strike::Strike;
use chiff_tune::play::play;
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{self, Context, Corpus, Fields, Recipe};
use chiff_tune::{Error, Result};
use fit::Source;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::ExitCode;

pub mod fit;
pub mod notes;
pub mod strikes;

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
    /// A note held, and its start.
    Note(notes::Held, Strike),
}

/// The notes' fields, see [`notes::fields`], and the release.
pub struct Tuned {
    pub notes: Vec<(String, f64)>,
    pub release: Released,
    /// See [`strikes::fields`].
    pub strikes: Vec<(String, f64)>,
    /// How many times as far as in `notes` an emphasis of −1 is to go.
    pub gentle: f64,
}

impl Fields for Tuned {
    /// As chiff is to be: `gentle_db` taken [`Tuned::gentle`] times.
    fn fields(&self) -> Vec<(String, f64)> {
        let notes = self.notes.iter().map(|(field, value)| {
            let gentle = field.starts_with("gentle_db.");
            let times = if gentle { self.gentle } else { 1.0 };
            (field.clone(), (100.0 * times * value).round() / 100.0)
        });
        let strikes = self.strikes.iter().cloned();
        notes.chain(self.release.fields()).chain(strikes).collect()
    }
}

impl Tuned {
    /// All fields as measured, one to a line.
    pub fn table(&self) -> String {
        let lines = self.notes.iter().cloned().chain(self.release.fields());
        let lines = lines.chain(self.strikes.iter().cloned());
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
        Measured::Note((note, pedal), _) => {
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
        Ok(notes::of_row(file, row)?.map(|(note, strike)| Measured::Note(note, strike)))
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
                Measured::Note(note, strike) => held.push((piano, note, strike)),
            }
        }
        Ok(data.fitted(Tuned {
            notes: notes::fields(
                held.iter().map(|&(piano, note, _)| (piano, note)),
                notes::GRANDS,
            ),
            strikes: strikes::fields(held.iter().copied(), notes::GRANDS, |_| 0.0),
            // The damping of the grands: the upright is there for the noise.
            release: Released::of(releases, REGIONS, |name| name != "knight")?,
            gentle: cx.inputs.adjust("gentle_db")?.number()?,
        }))
    }

    /// chiff's own notes and releases, measured as the recordings are.
    fn shipped(&self) -> Tuned {
        let instrument = Instrument::Piano(Piano::default());
        let own = notes::all_of_chiff(&Piano::default()).expect("chiff's own notes measure");
        let starts = own.iter().map(|(note, strike)| ("chiff", note, strike));
        Tuned {
            notes: notes::fields(own.iter().map(|(note, _)| ("chiff", note)), notes::CHIFF),
            strikes: strikes::fields(starts, notes::CHIFF, |_| 0.0),
            release: Released::of_chiff(&instrument, REGIONS, &STRINGS)
                .expect("chiff's own releases measure"),
            gentle: 1.0,
        }
    }

    /// The recordings' means. The tables in chiff's `piano/tables.rs` were
    /// fitted partial by partial, the release's constants set by hand.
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

/// How the four grands are read: the two Steinways B count twice in the
/// levels.
const GRANDS: fit::Plan = fit::Plan {
    kind: PianoKind::Grand,
    sources: &[
        Source {
            name: "iowa",
            plain: 2,
            falls_from: 2,
            strong: &[(2, 3)],
            gentle: &[(1, 2)],
            share: 2.0,
            from_hz: 0.0,
        },
        Source {
            name: "steinway",
            plain: 3,
            falls_from: 3,
            strong: &[(3, 4)],
            gentle: &[(2, 3)],
            share: 2.0,
            from_hz: 0.0,
        },
        Source {
            name: "kawai",
            plain: 2,
            falls_from: 2,
            strong: &[(2, 3)],
            gentle: &[(1, 2)],
            share: 1.0,
            from_hz: 0.0,
        },
        Source {
            name: "yamaha",
            plain: 8,
            falls_from: 8,
            strong: &[(8, 16)],
            gentle: &[(1, 8)],
            share: 1.0,
            from_hz: 0.0,
        },
    ],
    start: None,
    // The Steinway of VCSL is levelled: its strokes are 0.5 dB apart.
    scaled: false,
    most: [f64::INFINITY; 2],
};

/// The note a file holds, if any.
pub fn note_of(value: &Measured) -> Option<&notes::Held> {
    match value {
        Measured::Note(note, _) => Some(note),
        Measured::Release(_) => None,
    }
}

/// Runs the tool from the command line: a stage of the recipe, `tables` or
/// `play`.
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
        ["tables"] => fit::run(&PianoRecipe, &GRANDS, note_of).map(|text| println!("{text}")),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_fields_go_farther_than_recorded() {
        let field = |name: &str, value| (name.to_string(), value);
        let nowhere = Regions {
            falls: &[],
            noise: &[],
        };
        let tuned = Tuned {
            notes: vec![
                field("strong_db.low.700", 2.0),
                field("gentle_db.low.700", -10.0),
            ],
            release: Released::of(Vec::new(), nowhere, |_| true).unwrap(),
            strikes: Vec::new(),
            gentle: 1.6,
        };
        let fields = tuned.fields();
        assert_eq!(fields[0].1, 2.0);
        assert_eq!(fields[1].1, -16.0);
        assert!(tuned.table().contains("gentle_db.low.700\t-10\n"));
    }
}
