//! The piano's recipe: chiff's piano tuned to recordings. Its release so
//! far: how fast the dampers damp the strings, and the noise of the action
//! falling back.

use chiff::{Instrument, InstrumentKind, Piano};
use chiff_tune::Result;
use chiff_tune::manifest::Row;
use chiff_tune::measure::release::{self, Clear, Regions, Release, Strings, Tuned};
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{Context, Corpus, Recipe};
use std::path::Path;

/// The manifest of the recordings, in `tuning/data/`.
pub const CORPUS: &str = "vcsl-piano";

/// The keys of `DAMPED` in chiff's `piano/release.rs`, and the regions the
/// action's noise is taken over: from C4 up, where the action was fitted.
const REGIONS: Regions<'static> = Regions {
    falls: &[24, 36, 48, 60, 72, 84],
    noise: &[(60, 72), (72, 88)],
};

/// The inharmonicity of a piano string at `hz`, near enough to find its
/// partials: least in the tenor.
fn stiffness(hz: f64) -> f64 {
    7e-4 * (hz / 440.0).powf(1.7) + 2e-4 * (27.5 / hz).powi(2)
}

/// Read to 13 dB only, before the strings the damper leaves ringing show.
const STRINGS: Strings = Strings {
    stiffness,
    depth: 13.0,
    clear: Clear::OfMedian(12.0),
};

/// The piano's recipe.
pub struct PianoRecipe;

impl Recipe for PianoRecipe {
    const NAME: &'static str = "piano";
    const INSTRUMENT: InstrumentKind = InstrumentKind::Piano;
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "tuning/piano/release.tsv";
    type Measured = Release;
    type Tuned = Tuned;

    fn corpora(&self) -> Vec<&'static str> {
        vec![CORPUS]
    }

    fn measure(&self, file: &Path, row: &Row, corpus: &Corpus<'_>) -> Result<Option<Release>> {
        release::of_row(file, row, corpus, &STRINGS, 0.0)
    }

    fn columns(&self) -> Vec<String> {
        release::columns()
    }

    fn lines(&self, value: &Release, _row: &Row) -> Vec<Vec<String>> {
        vec![release::cells(value)]
    }

    fn fit(&self, data: &Selection<'_, Release>, _cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        // The damping of the grands: the upright is there for the noise.
        Ok(data.fitted(Tuned::of_selection(data, REGIONS, |name| name != "knight")?))
    }

    /// chiff's own releases, rendered and measured as the recordings are.
    fn shipped(&self) -> Tuned {
        let instrument = Instrument::Piano(Piano::default());
        Tuned::of_chiff(&instrument, REGIONS, &STRINGS).expect("chiff's own releases measure")
    }

    /// The recordings' medians, which the constants in chiff's
    /// `piano/release.rs` are set from by hand.
    fn emit(&self, tuned: &Tuned) -> String {
        tuned.table()
    }

    fn report(&self, fit: &Fitted<Tuned>, _validation: &Selection<'_, Release>) -> Result<String> {
        Ok(format!(
            "# The piano's release\n\nRecordings:\n\n```\n{}```\n\nchiff:\n\n```\n{}```\n",
            fit.value().table(),
            self.shipped().table()
        ))
    }
}
