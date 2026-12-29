//! The harpsichord's recipe: chiff's harpsichord tuned to recordings. Its
//! release so far: how fast the jacks' cloths damp the strings, and the
//! noise of the jacks falling back.

use chiff::{Harpsichord, Instrument, InstrumentKind};
use chiff_tune::Result;
use chiff_tune::manifest::Row;
use chiff_tune::measure::release::{self, Clear, Regions, Release, Strings, Tuned};
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{Context, Corpus, Recipe};
use std::path::Path;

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

/// The harpsichord's recipe.
pub struct HarpsichordRecipe;

impl Recipe for HarpsichordRecipe {
    const NAME: &'static str = "harpsichord";
    const INSTRUMENT: Option<InstrumentKind> = Some(InstrumentKind::Harpsichord);
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "tuning/harpsichord/release.tsv";
    type Measured = Release;
    type Tuned = Tuned;

    fn corpora(&self) -> Vec<&'static str> {
        vec![CORPUS]
    }

    fn measure(&self, file: &Path, row: &Row, corpus: &Corpus<'_>) -> Result<Option<Release>> {
        let skipped = match row.singer.as_deref() {
            Some("italian") => ITALIAN_HELD,
            _ => 0.0,
        };
        release::of_row(file, row, corpus, &STRINGS, skipped)
    }

    fn columns(&self) -> Vec<String> {
        release::columns()
    }

    fn lines(&self, value: &Release, _row: &Row) -> Vec<Vec<String>> {
        vec![release::cells(value)]
    }

    fn fit(&self, data: &Selection<'_, Release>, _cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        Ok(data.fitted(Tuned::of_selection(data, REGIONS, |_| true)?))
    }

    /// chiff's own releases, rendered and measured as the recordings are.
    fn shipped(&self) -> Tuned {
        let instrument = Instrument::Harpsichord(Harpsichord::default());
        Tuned::of_chiff(&instrument, REGIONS, &STRINGS).expect("chiff's own releases measure")
    }

    /// The recordings' medians, which the constants in chiff's
    /// `harpsichord/release.rs` are set from by hand.
    fn emit(&self, tuned: &Tuned) -> String {
        tuned.table()
    }

    fn report(&self, fit: &Fitted<Tuned>, _validation: &Selection<'_, Release>) -> Result<String> {
        Ok(format!(
            "# The harpsichord's release\n\nRecordings:\n\n```\n{}```\n\nchiff:\n\n```\n{}```\n",
            fit.value().table(),
            self.shipped().table()
        ))
    }
}
