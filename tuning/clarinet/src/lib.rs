//! The clarinet's recipe: chiff's bass and B♭ clarinet tuned to
//! recordings: their harmonics by note, how fast they speak and when their
//! partials set in.

use chiff::{
    Clarinet, ClarinetKind, ClarinetSound, Instrument, InstrumentKind, Micros, Note, Renderer,
    Sound,
};
use chiff_tune::inputs::Inputs;
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::held::{self, Held, TOP};
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{Context, Corpus, Fields, Recipe};
use chiff_tune::{Error, Result};
use emphasis::Change;
use serde::{Deserialize, Serialize};
use std::fmt::Write;
use std::path::Path;

pub mod emphasis;
pub mod kinds;

/// The manifest of the recordings, in `tuning/data/`.
pub const CORPUS: &str = "iowa-clarinet";

/// Levels at or below this count as silent, in dB.
const SILENT: f64 = -60.0;

/// Levels are compared down to here, in dB: below, chiff's breath covers
/// its partials.
const COMPARED: f64 = -45.0;

/// A harmonic at an anchor is the median of the notes this near.
const NEAR: u8 = 2;

/// A rise at an anchor is the median of the notes this near.
const NEAR_RISE: u8 = 3;

/// The bands the partials' delays are taken over, in Hz.
const BANDS: [(f64, f64); 4] = [
    (500.0, 1000.0),
    (1000.0, 2200.0),
    (2200.0, 3200.0),
    (3200.0, TOP),
];

/// A kind of clarinet as its rows name it, and the keys it is fitted at. The
/// bass clarinet's keep clear of its change of register, from A3.
struct Kind {
    name: &'static str,
    kind: ClarinetKind,
    anchors: &'static [u8],
}

const KINDS: [Kind; 2] = [
    Kind {
        name: "bass",
        kind: ClarinetKind::Bass,
        anchors: &[38, 44, 49, 54, 59, 64, 69, 74, 79, 82],
    },
    Kind {
        name: "b_flat",
        kind: ClarinetKind::BFlat,
        anchors: &[50, 55, 60, 65, 69, 74, 79, 84, 89, 94],
    },
];

/// A note of a scale.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Played {
    /// Its MIDI key, as it sounds.
    pub key: u8,
    /// What was measured on it.
    pub held: Held,
}

/// One kind of clarinet at one key.
#[derive(Debug, Clone, PartialEq)]
pub struct Anchor {
    kind: &'static str,
    key: u8,
    /// Each harmonic measured in dB against the loudest, -60 where silent.
    levels: Vec<f64>,
    rise_ms: f64,
    /// How long after the fundamental the partials in each of [`BANDS`] set
    /// in, in ms; None where none were measured.
    delays_ms: Vec<Option<f64>>,
    noise_db: f64,
}

/// Every kind at its anchors.
#[derive(Debug, Clone, PartialEq)]
pub struct Tuned {
    anchors: Vec<Anchor>,
    /// The breath chosen by ear, `noise_db` by kind, up to
    /// [`BREATH_CHOSEN`]; none as measured.
    breath: Vec<(&'static str, f64)>,
    /// What an emphasis of 1 and of -1 add to the partials.
    emphasis: Vec<Change>,
    /// What is read off the notes: the recorded ff and pp, and chiff's at the
    /// emphasis that is to sound so.
    heard: Vec<Change>,
}

/// The highest key whose breath is chosen by ear; above, it grows as
/// recorded.
const BREATH_CHOSEN: u8 = 89;

impl Fields for Tuned {
    /// `strong` and `gentle`, each `.<kind>.<key>.<Hz>`, and `heard.` with the
    /// same: what is added at an emphasis of 1 and of -1, and at the one that
    /// is to sound as recorded, in dB. Then
    /// `level_db.<kind>.<key>.<harmonic>` down to -45 dB, `rise_ms`,
    /// `delay_ms` (from 1 to 2.2 kHz) and `noise_db`, each
    /// `.<kind>.<key>`; as chiff is to be, with the breath chosen.
    fn fields(&self) -> Vec<(String, f64)> {
        let mut fields = Vec::new();
        fields.extend(self.emphasis.iter().flat_map(|c| c.fields("")));
        fields.extend(self.heard.iter().flat_map(|c| c.fields("heard.")));
        for a in &self.anchors {
            let chosen = self.breath.iter().find(|(kind, _)| *kind == a.kind);
            let chosen = chosen.filter(|_| a.key <= BREATH_CHOSEN);
            let noise_db = chosen.map_or(a.noise_db, |&(_, db)| db);
            let at = format!("{}.{}", a.kind, a.key);
            for (n, level) in a.levels.iter().enumerate() {
                fields.push((format!("level_db.{at}.{}", n + 1), level.max(COMPARED)));
            }
            fields.push((format!("rise_ms.{at}"), a.rise_ms.round()));
            fields.push((
                format!("delay_ms.{at}"),
                a.delays_ms[1].unwrap_or(0.0).round(),
            ));
            fields.push((format!("noise_db.{at}"), noise_db.round()));
        }
        fields
    }
}

impl Tuned {
    /// All as measured.
    fn table(&self) -> String {
        let mut text = String::from("kind\tkey\trise_ms\tnoise_db");
        for (low, _) in BANDS {
            let _ = write!(text, "\tdelay_ms.{low}");
        }
        text += "\tlevels_db\n";
        for a in &self.anchors {
            let _ = write!(
                text,
                "{}\t{}\t{:.0}\t{:.0}",
                a.kind, a.key, a.rise_ms, a.noise_db
            );
            for delay in &a.delays_ms {
                let _ = match delay {
                    Some(ms) => write!(text, "\t{ms:.0}"),
                    None => write!(text, "\t"),
                };
            }
            let last = a.levels.iter().rposition(|&l| l > -55.0);
            let shown = &a.levels[..last.map_or(0, |l| l + 1)];
            let shown: Vec<String> = shown.iter().map(|l| format!("{l:.0}")).collect();
            let _ = writeln!(text, "\t{}", shown.join(" "));
        }
        text.push('\n');
        text += &emphasis::head();
        for change in &self.emphasis {
            text += &change.lines();
        }
        text
    }
}

fn hz_of(key: u8) -> f64 {
    440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0)
}

/// The median, of an even count the mean of the two middle ones.
fn middle(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let n = values.len();
    (n > 0).then(|| (values[(n - 1) / 2] + values[n / 2]) / 2.0)
}

/// The levels of the first `count` harmonics over `notes`: the median of
/// those that found one, silent where fewer than half of them did, or
/// fewer than two of several; a gap within the row filled from its
/// neighbours.
fn levels(notes: &[&Held], count: usize) -> Vec<f64> {
    let enough = notes.len().div_ceil(2).max(2.min(notes.len()));
    let mut row: Vec<f64> = (0..count)
        .map(|n| {
            let found: Vec<f64> = notes
                .iter()
                .filter_map(|h| h.levels.get(n).copied().flatten())
                .collect();
            let level = (found.len() >= enough).then(|| middle(found)).flatten();
            level.unwrap_or(SILENT).max(SILENT).round()
        })
        .collect();
    let heard: Vec<usize> = (0..count).filter(|&n| row[n] > SILENT).collect();
    for pair in heard.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        for n in from + 1..to {
            let share = (n - from) as f64 / (to - from) as f64;
            row[n] = (row[from] + (row[to] - row[from]) * share).round();
        }
    }
    row
}

/// How long after the fundamental the partials above the second from `low`
/// to `high` Hz set in, those within 40 dB of the loudest.
fn delays(held: &Held, (low, high): (f64, f64)) -> Vec<f64> {
    let Some(Some(first)) = held.onsets_ms.first() else {
        return Vec::new();
    };
    held.onsets_ms
        .iter()
        .zip(&held.levels)
        .enumerate()
        .skip(2)
        .filter(|(n, _)| (low..high).contains(&((n + 1) as f64 * held.hz)))
        .filter(|(_, (_, level))| level.is_some_and(|l| l > -40.0))
        .filter_map(|(_, (onset, _))| onset.map(|ms| ms - first))
        .collect()
}

fn anchor(kind: &Kind, key: u8, notes: &[&Played]) -> Result<Anchor> {
    let near = |reach: u8| -> Vec<&Held> {
        let near = notes.iter().filter(|p| p.key.abs_diff(key) <= reach);
        near.map(|p| &p.held).collect()
    };
    let close = near(NEAR);
    let wide = near(NEAR_RISE);
    let none = || Error::new(format!("{}: nothing measured near {key}", kind.name));
    Ok(Anchor {
        kind: kind.name,
        key,
        levels: levels(&close, held::count(hz_of(key))),
        rise_ms: middle(wide.iter().filter_map(|h| h.rise_ms).collect()).ok_or_else(none)?,
        delays_ms: BANDS
            .iter()
            .map(|&band| middle(wide.iter().flat_map(|h| delays(h, band)).collect()))
            .collect(),
        noise_db: middle(close.iter().map(|h| h.noise_db).collect()).ok_or_else(none)?,
    })
}

/// chiff's note of `sound` at `key`, played at `emphasis`, measured as the recordings are.
fn rendered(sound: ClarinetSound, key: u8, emphasis: f64) -> Result<Played> {
    const RATE: u32 = 48_000;
    let error = |e: chiff::Error| Error::new(format!("key {key}: {e}"));
    let clarinet = Clarinet::default().sound(sound);
    let note = Note::new(
        Instrument::Clarinet(clarinet),
        hz_of(key),
        Micros::from_millis(1500),
    )
    .emphasis(emphasis);
    let mut renderer = Renderer::new(RATE).map_err(error)?;
    let samples = renderer.render(&Sound::Note(note)).map_err(error)?.samples;
    let audio = Audio {
        samples: samples.iter().map(|&s| f64::from(s)).collect(),
        rate: RATE,
    };
    Ok(Played {
        key,
        held: held::measure(&audio, hz_of(key))?,
    })
}

/// The keys of a scale noted `<dynamic> <lowest key>-<highest key>`, with
/// another `,<from>-<to>` where it goes back, as to a key played twice.
fn keys(row: &Row) -> Option<Vec<u8>> {
    let mut keys = Vec::new();
    for part in row.note.split(' ').nth(1)?.split(',') {
        let (low, high) = part.split_once('-')?;
        keys.extend(low.parse::<u8>().ok()?..=high.parse::<u8>().ok()?);
    }
    Some(keys)
}

/// The notes of `row`'s scale at `file`, measured.
fn scale(file: &Path, row: &Row) -> Result<Vec<Played>> {
    let Some(keys) = keys(row) else {
        return Err(Error::new(format!("{}: no keys in its note", row.path)));
    };
    let notes = held::split(&Audio::read_aiff(file)?);
    if notes.len() != keys.len() {
        return Err(Error::new(format!(
            "{}: {} notes, not keys {keys:?}",
            row.path,
            notes.len()
        )));
    }
    keys.iter()
        .zip(&notes)
        .map(|(&key, note)| {
            let held = held::measure(note, hz_of(key))?;
            Ok(Played { key, held })
        })
        .collect::<Result<_>>()
}

/// The clarinet's recipe.
pub struct ClarinetRecipe;

impl Recipe for ClarinetRecipe {
    const NAME: &'static str = "clarinet";
    const INSTRUMENT: Option<InstrumentKind> = Some(InstrumentKind::Clarinet);
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "tuning/clarinet/kinds.tsv";
    type Measured = Vec<Played>;
    type Tuned = Tuned;

    fn corpora(&self) -> Vec<&'static str> {
        vec![CORPUS]
    }

    fn measure(&self, file: &Path, row: &Row, _: &Corpus<'_>) -> Result<Option<Vec<Played>>> {
        scale(file, row).map(Some)
    }

    fn columns(&self) -> Vec<String> {
        ["key", "hz", "rise_ms", "noise_db", "levels_db", "onsets_ms"]
            .map(String::from)
            .to_vec()
    }

    fn lines(&self, notes: &Vec<Played>, _: &Row) -> Vec<Vec<String>> {
        let list = |values: &[Option<f64>]| {
            let cells = values.iter();
            let cells = cells.map(|v| v.map_or("-".to_string(), |v| format!("{v:.0}")));
            cells.collect::<Vec<_>>().join(" ")
        };
        notes
            .iter()
            .map(|Played { key, held }| {
                vec![
                    key.to_string(),
                    format!("{:.1}", held.hz),
                    held.rise_ms.map_or(String::new(), |ms| ms.to_string()),
                    format!("{:.1}", held.noise_db),
                    list(&held.levels),
                    list(&held.onsets_ms),
                ]
            })
            .collect()
    }

    fn fit(&self, data: &Selection<'_, Vec<Played>>, cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        let (mut anchors, mut breath) = (Vec::new(), Vec::new());
        let mut dynamics = emphasis::Dynamics::new();
        for kind in &KINDS {
            let chosen = cx.inputs.fixed(&format!("noise_db.{}", kind.name))?;
            breath.push((kind.name, chosen.number()?));
            let played = ["pp", "mf", "ff"].map(|dynamic| {
                let rows = data.items().iter();
                rows.filter(|m| m.row.singer.as_deref() == Some(kind.name))
                    .filter(|m| m.row.note.split(' ').next() == Some(dynamic))
                    .flat_map(|m| m.value.clone())
                    .collect::<Vec<Played>>()
            });
            let notes: Vec<&Played> = played[1].iter().collect();
            for &key in kind.anchors {
                anchors.push(anchor(kind, key, &notes)?);
            }
            dynamics.push((kind.name, played));
        }
        let changes = emphasis::changes(&dynamics)?;
        let at = emphasis::recorded(cx.inputs)?;
        Ok(data.fitted(Tuned {
            anchors,
            breath,
            emphasis: changes.iter().map(|c| c.at_full(at)).collect(),
            heard: changes,
        }))
    }

    /// chiff's own notes at the anchors, measured as the recordings are.
    fn shipped(&self) -> Tuned {
        let of = |kind: &Kind| -> Result<Vec<Anchor>> {
            let keys = kind.anchors.iter();
            keys.map(|&key| {
                anchor(
                    kind,
                    key,
                    &[&rendered(ClarinetSound::Only(kind.kind), key, 0.0)?],
                )
            })
            .collect()
        };
        let anchors: Result<Vec<_>> = KINDS.iter().map(of).collect();
        Tuned {
            anchors: anchors.expect("chiff's own notes measure").concat(),
            breath: Vec::new(),
            emphasis: emphasis::shipped(),
            heard: Inputs::parse(include_str!("../inputs.toml"))
                .and_then(|inputs| emphasis::own(emphasis::recorded(&inputs)?))
                .and_then(|own| emphasis::changes(&own))
                .expect("chiff's own notes measure"),
        }
    }

    /// The recordings' medians, which the constants in chiff's
    /// `clarinet/mod.rs` are set from by hand.
    fn emit(&self, tuned: &Tuned) -> String {
        tuned.table()
    }

    fn report(&self, fit: &Fitted<Tuned>, _: &Selection<'_, Vec<Played>>) -> Result<String> {
        Ok(format!(
            "# The kinds of clarinet\n\nRecordings:\n\n```\n{}```\n\nchiff:\n\n```\n{}```\n",
            fit.value().table(),
            self.shipped().table()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_breath_is_as_chosen_up_to_f6() {
        let anchor = |key| Anchor {
            kind: "b_flat",
            key,
            levels: Vec::new(),
            rise_ms: 20.0,
            delays_ms: vec![None; BANDS.len()],
            noise_db: -42.0,
        };
        let tuned = Tuned {
            anchors: vec![anchor(BREATH_CHOSEN), anchor(94)],
            breath: vec![("b_flat", -47.0)],
            emphasis: Vec::new(),
            heard: Vec::new(),
        };
        let fields = tuned.fields();
        let noise = |key: u8| {
            let name = format!("noise_db.b_flat.{key}");
            fields.iter().find(|(field, _)| *field == name).unwrap().1
        };
        assert_eq!((noise(89), noise(94)), (-47.0, -42.0));
        assert!(!tuned.table().contains("-47"));
    }
}
