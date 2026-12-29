//! The harpsichord's recipe: chiff's harpsichord tuned to recordings. Its
//! release: how fast the jacks' cloths damp the strings, and the noise of
//! the jacks falling back; and how fast the thud at a note's start fades
//! (`thud.rs`).

mod thud;

use chiff::{Harpsichord, Instrument, InstrumentKind};
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::release::{self, Clear, Regions, Release, Strings};
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{Context, Corpus, Fields, Recipe};
use chiff_tune::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use thud::Thud;

/// The manifest of the recordings, in `tuning/data/`.
pub const CORPUS: &str = "vcsl-harpsichord";

/// The keys of `DAMPED` in chiff's `harpsichord/release.rs`, and the regions
/// the jacks' noise is taken over.
const REGIONS: Regions<'static> = Regions {
    falls: &[36, 48, 60, 72, 84],
    noise: &[(36, 54), (54, 66), (66, 78), (78, 92)],
};

/// The Italian one's recordings of releases start with 50 ms of the note
/// still held.
const ITALIAN_HELD: f64 = 0.05;

/// The strings are thin, their partials taken as harmonic; the jacks are
/// loud between them.
const STRINGS: Strings = Strings {
    stiffness: |_| 0.0,
    depth: 18.0,
    clear: Clear::OfLoudest(10.0),
};

/// What is measured on a recording.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Measured {
    /// Of a key let go.
    Release(Release),
    /// Of a high note held.
    Thud(Thud),
}

/// What the recipe tunes.
pub struct Tuned {
    release: release::Tuned,
    /// Milliseconds in which the thud falls by 1/e: in the
    /// recordings that of the instrument `thud_of` in the inputs.
    thud_ms: f64,
}

impl Fields for Tuned {
    /// Those of the release, and `thud_ms`, to 0.1.
    fn fields(&self) -> Vec<(String, f64)> {
        let thud = (self.thud_ms * 10.0).round() / 10.0;
        let mut fields = self.release.fields();
        fields.push(("thud_ms".to_string(), thud));
        fields
    }
}

impl Tuned {
    /// As tab-separated lines, `field value`.
    fn table(&self) -> String {
        let lines = self.fields().into_iter();
        let lines = lines.map(|(field, value)| format!("{field}\t{value}\n"));
        std::iter::once("field\tvalue\n".to_string())
            .chain(lines)
            .collect()
    }
}

/// The instrument of `row`.
fn singer(row: &Row) -> &str {
    row.singer.as_deref().unwrap_or("-")
}

/// The harpsichord's recipe.
pub struct HarpsichordRecipe;

impl Recipe for HarpsichordRecipe {
    const NAME: &'static str = "harpsichord";
    const INSTRUMENT: Option<InstrumentKind> = Some(InstrumentKind::Harpsichord);
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "tuning/harpsichord/release.tsv";
    type Measured = Measured;
    type Tuned = Tuned;

    fn corpora(&self) -> Vec<&'static str> {
        vec![CORPUS]
    }

    fn measure(&self, file: &Path, row: &Row, corpus: &Corpus<'_>) -> Result<Option<Measured>> {
        if let Some(key) = row.note.strip_prefix("held ") {
            // The lute stop and the 4′ are of the stops' recipe.
            if row.singer.as_deref().is_some_and(|s| s.contains('-')) {
                return Ok(None);
            }
            let Ok(key) = key.parse() else {
                return Ok(None);
            };
            let thud = Thud::of(&Audio::read_wav(file)?, key);
            return Ok(thud.map(Measured::Thud));
        }
        let skipped = match row.singer.as_deref() {
            Some("italian") => ITALIAN_HELD,
            _ => 0.0,
        };
        let release = release::of_row(file, row, corpus, &STRINGS, skipped)?;
        Ok(release.map(Measured::Release))
    }

    fn columns(&self) -> Vec<String> {
        let mut columns = release::columns();
        columns.push("thud_ms".to_string());
        columns
    }

    fn lines(&self, value: &Measured, _row: &Row) -> Vec<Vec<String>> {
        vec![match value {
            Measured::Release(release) => release::cells(release),
            Measured::Thud(thud) => {
                let mut cells = vec![String::new(); release::columns().len()];
                cells[0] = thud.key.to_string();
                cells.push(format!("{:.1}", 1000.0 * thud.fade));
                cells
            }
        }]
    }

    fn fit(&self, data: &Selection<'_, Measured>, cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        let releases = data.items().iter().filter_map(|item| match &item.value {
            Measured::Release(release) => Some((singer(&item.row), release)),
            Measured::Thud(_) => None,
        });
        let thud_of = &cx.inputs.data("thud_of")?.value;
        let thuds = data.items().iter().filter_map(|item| match &item.value {
            Measured::Thud(thud) if thud_of.as_str() == Some(singer(&item.row)) => Some(thud),
            _ => None,
        });
        Ok(data.fitted(Tuned {
            release: release::Tuned::of(releases, REGIONS, |_| true)?,
            thud_ms: thud::median_ms(thuds)
                .ok_or_else(|| Error::new(format!("no thud measured of {thud_of}")))?,
        }))
    }

    /// chiff's own releases and thuds, rendered and measured as the recordings are.
    fn shipped(&self) -> Tuned {
        let instrument = Instrument::Harpsichord(Harpsichord::default());
        Tuned {
            release: release::Tuned::of_chiff(&instrument, REGIONS, &STRINGS)
                .expect("chiff's own releases measure"),
            thud_ms: thud::median_ms(&thud::of_chiff()).expect("chiff's own thuds measure"),
        }
    }

    /// The recordings' medians, which the constants in chiff's
    /// `harpsichord/release.rs` and the fade of `THUD` in its `body.rs` are
    /// set from by hand.
    fn emit(&self, tuned: &Tuned) -> String {
        tuned.table()
    }

    fn report(&self, fit: &Fitted<Tuned>, _validation: &Selection<'_, Measured>) -> Result<String> {
        Ok(format!(
            "# The harpsichord's release and thud\n\nRecordings:\n\n```\n{}```\n\nchiff:\n\n```\n{}```\n",
            fit.value().table(),
            self.shipped().table()
        ))
    }
}
