//! The harp's recipe: chiff's harps tuned to recordings.
//!
//! - [`strings`]: the folk harp's strings and body;
//! - [`knock`]: the folk harp's body as it knocks;
//! - [`first_fall`]: how the fundamentals of both harps fall at first;
//! - [`stops`]: how fast a string falls that a hand stops;
//! - [`notes`]: the notes measured, the recordings' and chiff's own.

use chiff::tuning::harp as tuning;
use chiff::{Harp, HarpKind, Instrument, InstrumentKind};
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::median;
use chiff_tune::measure::plucked::{self, Fall, Plucked};
use chiff_tune::play::play;
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{self, Context, Corpus, Fields, Recipe};
use chiff_tune::{Error, Result};
use first_fall::{Fundamental, Side};
use knock::Between;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;
use stops::Stop;

pub mod first_fall;
pub mod knock;
pub mod notes;
pub mod stops;
pub mod strings;

/// The corpora: the notes of a folk harp and of a concert harp, and pieces with
/// their scores.
const FOLK: &str = "vcsl-folk-harp";
const CONCERT: &str = "vcsl-concert-harp";
const STOPS: &str = "harpset";

/// The keys of the folk harp recorded, a whole tone apart.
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

/// What is measured on one recording.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Heard {
    /// A note of the folk harp.
    Folk {
        /// Its partials.
        note: Plucked,
        /// Its fundamental at first.
        first: Fundamental,
        /// What sounds between the partials.
        between: Option<Between>,
    },
    /// The fundamental of a note of the concert harp, at first.
    Concert(Fundamental),
    /// The strings stopped in a piece.
    Stops(Vec<Stop>),
}

/// Medians over the folk harp's notes: each partial's level against all of its
/// note, in dB, and its loss over the first 15 dB, per second. Then chiff's
/// constants, `folk.` and `concert.` for the harp they are of.
pub struct Tuned {
    fields: Vec<(String, f64)>,
    /// What the recordings gave where `fields` have a value chosen by hand.
    instead_of: BTreeMap<String, f64>,
    /// Within how many dB half of the partials heard lie of the folk harp's
    /// constants from the recordings, and of chiff's; none for chiff's own
    /// notes.
    off: Option<(f64, f64)>,
}

impl Fields for Tuned {
    fn fields(&self) -> Vec<(String, f64)> {
        self.fields.clone()
    }
}

impl Tuned {
    fn medians(notes: &[&Plucked]) -> Vec<(String, f64)> {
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
        fields
    }

    fn table(&self) -> String {
        let mut table = "field	recordings	by hand
"
        .to_string();
        for (field, value) in &self.fields {
            let line = match self.instead_of.get(field) {
                Some(found) => format!(
                    "{field}	{found}	{value}
"
                ),
                None => format!(
                    "{field}	{value}	
"
                ),
            };
            table += &line;
        }
        table
    }
}

/// chiff's folk harp.
pub fn folk() -> Harp {
    Harp::default().kind(HarpKind::Folk)
}

/// The constants chiff ships that the recipe fits, or that were chosen instead.
fn constants() -> Vec<(String, f64)> {
    let (first_fall, stopped) = tuning::times();
    let concert = tuning::constants(HarpKind::Concert).into_iter();
    let mut fields: Vec<(String, f64)> = tuning::constants(HarpKind::Folk)
        .into_iter()
        // Not fitted: `string` in chiff's `harp/mod.rs` says where from.
        .filter(|(name, _)| !name.starts_with("release."))
        .map(|(name, value)| (format!("folk.{name}"), value))
        .collect();
    let drops = concert.filter(|(name, _)| name.starts_with("drop."));
    fields.extend(drops.map(|(name, value)| (format!("concert.{name}"), value)));
    fields.push(("first_fall".to_string(), first_fall));
    fields.push(("stopped".to_string(), stopped));
    fields
}

/// Those of `fields` named `<start>.<number>`: each number and value.
fn numbered(fields: &[(String, f64)], start: &str) -> Vec<(f64, f64)> {
    let number = |name: &str| name.strip_prefix(start)?.strip_prefix('.')?.parse().ok();
    let of = fields
        .iter()
        .filter_map(|(name, v)| Some((number(name)?, *v)));
    of.collect()
}

/// [`constants`] as `heard` has them, before anything is chosen by hand.
fn fitted(heard: &[&Heard]) -> Result<Vec<(String, f64)>> {
    let shipped = constants();
    let (mut notes, mut folk, mut concert) = (Vec::new(), Vec::new(), Vec::new());
    let (mut between, mut stopped) = (Vec::new(), Vec::new());
    for heard in heard {
        match heard {
            Heard::Folk {
                note,
                first,
                between: own,
            } => {
                notes.push(note);
                folk.push(first);
                between.extend(own);
            }
            Heard::Concert(first) => concert.push(first),
            Heard::Stops(stops) => stopped.extend(stops.iter().map(|s| s.falls / 1000.0)),
        }
    }
    let mut found: BTreeMap<String, f64> = BTreeMap::new();

    let own = tuning::constants(HarpKind::Folk);
    for (name, value) in strings::fitted(&notes, &own) {
        found.insert(format!("folk.{name}"), value);
    }

    let modes = knock::modes(&between);
    let loudest = modes.iter().map(|m| m.level).fold(f64::MIN, f64::max);
    let mut falls = Vec::new();
    for (hz, _) in numbered(&shipped, "folk.knock.mode") {
        let near = modes.iter().filter(|m| (m.hz - hz).abs() <= 5.0);
        let mode = near
            .min_by(|a, b| (a.hz - hz).abs().total_cmp(&(b.hz - hz).abs()))
            .ok_or_else(|| Error::new(format!("no resonance near {hz} Hz")))?;
        falls.push(mode.falls);
        found.insert(format!("folk.knock.mode.{hz}"), mode.level - loudest);
    }
    found.extend(median(&falls).map(|v| ("folk.knock.decay".to_string(), v)));
    let own = own_between()?;
    let louder = knock::level(&own.iter().collect::<Vec<_>>()) - knock::level(&between);
    let level = shipped.iter().find(|(name, _)| name == "folk.knock.level");
    found.extend(level.map(|(name, v)| (name.clone(), v + louder)));

    let side = |kind, name: &str, notes| Side {
        kind,
        notes,
        keys: numbered(&shipped, name).iter().map(|k| k.0).collect(),
    };
    let sides = [
        side(HarpKind::Folk, "folk.drop", folk),
        side(HarpKind::Concert, "concert.drop", concert),
    ];
    let (drops, lasts) = first_fall::fitted(&sides);
    for ((name, side), drops) in ["folk", "concert"].iter().zip(&sides).zip(drops) {
        for (key, drop) in side.keys.iter().zip(drops) {
            found.insert(format!("{name}.drop.{key}"), drop);
        }
    }
    found.insert("first_fall".to_string(), lasts);
    found.extend(median(&stopped).map(|v| ("stopped".to_string(), v)));

    shipped
        .into_iter()
        .map(|(name, _)| match found.get(&name) {
            Some(&value) => Ok((name, value)),
            None => Err(Error::new(format!("{name}: nothing measured"))),
        })
        .collect()
}

/// What sounds between the partials of chiff's own notes.
fn own_between() -> Result<Vec<Between>> {
    let mut found = Vec::new();
    for key in KEYS.step_by(2) {
        let audio = notes::chiff(&folk(), key)?;
        found.extend(knock::measure(&[audio], key));
    }
    Ok(found)
}

/// Three digits of `value`.
fn rounded(value: f64) -> f64 {
    format!("{value:.2e}").parse().unwrap_or(value)
}

impl Recipe for HarpRecipe {
    const NAME: &'static str = "harp";
    const INSTRUMENT: InstrumentKind = InstrumentKind::Harp;
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "tuning/harp/fitted.tsv";
    type Measured = Heard;
    type Tuned = Tuned;

    fn corpora(&self) -> Vec<&'static str> {
        vec![FOLK, CONCERT, STOPS]
    }

    fn measure(&self, file: &Path, row: &Row, corpus: &Corpus<'_>) -> Result<Option<Heard>> {
        match corpus.manifest.corpus.as_str() {
            STOPS => {
                let Some(score) = stops::score_of(&row.path) else {
                    return Ok(None);
                };
                let score = corpus.file(&score)?;
                let score = std::fs::read_to_string(&score)
                    .map_err(|e| Error::new(format!("{}: {e}", score.display())))?;
                let channels = Audio::read_channels(file)?;
                Ok(Some(Heard::Stops(stops::measure(
                    &channels,
                    &stops::keys(&score)?,
                ))))
            }
            corpus => {
                let Some((key, layer)) = notes::played(row)? else {
                    return Ok(None);
                };
                let channels = notes::channels(file)?;
                let first = first_fall::measure(&channels, key);
                if corpus == CONCERT {
                    return Ok(Some(Heard::Concert(first)));
                }
                Ok(Some(Heard::Folk {
                    note: notes::partials(&channels, key, layer)?,
                    first,
                    between: knock::measure(&channels, key),
                }))
            }
        }
    }

    fn columns(&self) -> Vec<String> {
        plucked::columns()
    }

    /// The folk harp's partials.
    fn lines(&self, value: &Heard, _row: &Row) -> Vec<Vec<String>> {
        match value {
            Heard::Folk { note, .. } => plucked::lines(std::slice::from_ref(note)),
            _ => Vec::new(),
        }
    }

    fn summary(&self, measured: &[&Heard]) -> String {
        let count = |h: &&Heard| match h {
            Heard::Stops(stops) => stops.len(),
            _ => 0,
        };
        match measured.iter().map(count).sum() {
            0 => String::new(),
            stops => format!("{stops} partials stopped"),
        }
    }

    /// The medians and the constants, those chosen by hand (`[fixed]` in the
    /// inputs) as they were chosen.
    fn fit(&self, data: &Selection<'_, Heard>, cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        let heard: Vec<&Heard> = data.items().iter().map(|m| &m.value).collect();
        let notes = notes_in(&heard);
        let mut fields = Tuned::medians(&notes);
        fields.extend(fitted(&heard)?.into_iter().map(|(n, v)| (n, rounded(v))));
        let off = |constants: &[(String, f64)]| {
            let own = constants.iter();
            let own = own.filter_map(|(n, v)| Some((n.strip_prefix("folk.")?.to_string(), *v)));
            strings::error(&notes, &own.collect())
        };
        let off = Some((off(&fields)?, off(&constants())?));
        let mut instead_of = BTreeMap::new();
        for (name, entry) in cx.inputs.all_fixed() {
            let field = fields.iter_mut().find(|(n, _)| n == name);
            let (_, value) = field.ok_or_else(|| Error::new(format!("fixed {name}: no field")))?;
            instead_of.insert(name.clone(), std::mem::replace(value, entry.number()?));
        }
        Ok(data.fitted(Tuned {
            fields,
            instead_of,
            off,
        }))
    }

    /// chiff's own notes, rendered and measured as the recordings are, and its
    /// constants.
    fn shipped(&self) -> Tuned {
        let notes: Vec<Plucked> = KEYS
            .step_by(2)
            .map(|key| notes::of_chiff(&folk(), key).expect("chiff's own notes measure"))
            .collect();
        let mut fields = Tuned::medians(&notes.iter().collect::<Vec<_>>());
        fields.extend(constants());
        Tuned {
            fields,
            instead_of: BTreeMap::new(),
            off: None,
        }
    }

    /// The recordings' medians and the constants fitted; those in chiff are
    /// smoothed and rounded from them by hand.
    fn emit(&self, tuned: &Tuned) -> String {
        tuned.table()
    }

    fn report(&self, fit: &Fitted<Tuned>, _validation: &Selection<'_, Heard>) -> Result<String> {
        let (fitted, own) = fit.value().off.unwrap_or((f64::NAN, f64::NAN));
        Ok(format!(
            "# The harps\n\nHalf of the folk harp's partials lie within {fitted:.1} dB of the \
             constants from the recordings, within {own:.1} dB of chiff's, on the notes they \
             were fitted to.\n\nRecordings:\n\n```\n{}```\n\nchiff:\n\n```\n{}```\n",
            fit.value().table(),
            self.shipped().table()
        ))
    }
}

/// The folk harp's notes in `heard`.
fn notes_in<'a>(heard: &[&'a Heard]) -> Vec<&'a Plucked> {
    let note = |h: &&'a Heard| match h {
        Heard::Folk { note, .. } => Some(note),
        _ => None,
    };
    heard.iter().filter_map(note).collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    fn own(key: u8) -> Audio {
        notes::chiff(&folk(), key).unwrap()
    }

    fn folk_constants() -> BTreeMap<String, f64> {
        tuning::constants(HarpKind::Folk).into_iter().collect()
    }

    /// The model that is fitted gives what chiff renders.
    #[test]
    fn the_model_is_chiffs() {
        let notes: Vec<Plucked> = [44, 56, 68, 80]
            .map(|key| notes::of_chiff(&folk(), key).unwrap())
            .into();
        let notes: Vec<&Plucked> = notes.iter().collect();
        let mut constants = folk_constants();
        let off = strings::error(&notes, &constants).unwrap();
        assert!(off < 1.5, "{off} dB");
        constants.insert("strike.36".to_string(), 0.2);
        constants.insert("strike.68".to_string(), 0.2);
        let other = strings::error(&notes, &constants).unwrap();
        assert!(other > 2.0 * off, "{other} dB");
        constants.remove("softening");
        assert!(strings::error(&notes, &constants).is_err());
    }

    /// The resonances of the body are found again in chiff's notes, and how
    /// fast they fall.
    #[test]
    fn finds_chiffs_knock() {
        let between: Vec<Between> = (72..=92)
            .step_by(4)
            .map(|key| knock::measure(&[own(key)], key).unwrap())
            .collect();
        let modes = knock::modes(&between.iter().collect::<Vec<_>>());
        for hz in [170.0, 400.0, 670.0] {
            let mode = modes.iter().find(|m| (m.hz - hz).abs() < 3.0).unwrap();
            let decay = folk_constants()["knock.decay"];
            assert!((mode.falls / decay - 1.0).abs() < 0.1, "{mode:?}");
        }
        assert_eq!(knock::measure(&[own(60)], 60), None);
    }

    /// The first fall is found again in chiff's notes.
    #[test]
    fn finds_chiffs_first_fall() {
        let sides = [HarpKind::Folk, HarpKind::Concert].map(|kind| {
            let harp = Harp::default().kind(kind);
            let measure = |key| first_fall::measure(&[notes::chiff(&harp, key).unwrap()], key);
            (kind, [48, 55, 62, 69].map(measure))
        });
        let sides: Vec<Side<'_>> = sides
            .iter()
            .map(|(kind, notes)| Side {
                kind: *kind,
                notes: notes.iter().collect(),
                keys: vec![43.0, 55.0],
            })
            .collect();
        let (drops, lasts) = first_fall::fitted(&sides);
        assert!((drops[0][1] - 2.5).abs() < 0.4, "{drops:?}");
        assert!((drops[1][1] - 4.5).abs() < 0.4, "{drops:?}");
        assert!((lasts / tuning::times().0 - 1.0).abs() < 0.15, "{lasts}");
    }
}
