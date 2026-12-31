//! The recipe of the guitar's palm mutes: how much faster a string's partials
//! fall under the palm, and how much duller they start, against the same
//! notes plucked open.

mod listen;
mod measure;

pub use listen::listen;

use chiff::{GuitarKind, InstrumentKind};
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::median;
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{Context, Corpus, Fields, Recipe};
use chiff_tune::{Error, Result};
use measure::{Note, Partial};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Steel-string guitars, each string plucked at every fret, muted and open.
const CORPUS: &str = "ag-pt-mutes";
/// When which note of them starts.
const LABELS: &str = "labels.csv";

/// The keys of the open strings, the first to the sixth.
const OPEN: [u8; 6] = [64, 59, 55, 50, 45, 40];

/// The rate notes are measured at, about.
const RATE: u32 = 24_000;

/// How long a note is listened to in s, and how much sooner than its label it
/// may start and than the next note's it ends.
const HEARD: f64 = 1.2;
const SOONER: f64 = 0.003;
const APART: f64 = 0.03;

/// The Hz the fit is given at, each the middle of the octave around it.
const KNOTS: [f64; 7] = [100.0, 200.0, 400.0, 800.0, 1600.0, 3200.0, 6400.0];

/// Below this many Hz a string starts as strongly under the palm: beside the
/// bridge its low partials hardly swing. How strongly each recording was
/// taken is told by them.
const UNTOUCHED: f64 = 500.0;

/// The fewest partials of a player that tell anything about an octave.
const FEWEST: usize = 10;

/// How many of the players who mute the most are the firm ones.
const FIRMEST: usize = 2;

/// The recipe.
pub struct PalmRecipe;

/// The notes of one recording.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Measured {
    /// Player and guitar.
    player: String,
    /// From 1, the highest.
    string: usize,
    muted: bool,
    notes: Vec<Note>,
}

/// What a palm does to partials around each of [`KNOTS`]: how much faster
/// they fall, per s, and how it changes their start, in dB.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Palm {
    loss: [f64; KNOTS.len()],
    tone: [f64; KNOTS.len()],
}

/// What the recipe tunes, field by field.
pub struct Tuned(Vec<(String, f64)>);

impl Fields for Tuned {
    fn fields(&self) -> Vec<(String, f64)> {
        self.0.clone()
    }
}

/// Whether a row's note is muted, and its string.
fn played(row: &Row) -> Result<Option<(bool, usize)>> {
    let fields: Vec<&str> = row.note.split(' ').collect();
    let muted = match fields[0] {
        "labels" => return Ok(None),
        "mute" => Some(true),
        "open" => Some(false),
        _ => None,
    };
    match (muted, fields.get(1).map(|s| s.parse())) {
        (Some(muted), Some(Ok(string @ 1..=6))) => Ok(Some((muted, string))),
        _ => Err(Error::new(format!("{}: note {:?}", row.path, row.note))),
    }
}

/// When the notes of recording `path` start, in s, and their keys, as the
/// dataset's table `labels` has them.
fn labelled(labels: &str, path: &str) -> Result<Vec<(f64, u8)>> {
    let mut notes: Vec<(f64, u8)> = Vec::new();
    for line in labels.lines() {
        let fields: Vec<&str> = line.split(',').collect();
        if fields.get(1) != Some(&path) {
            continue;
        }
        let key = fields.get(4).and_then(|key| key.parse().ok());
        match (fields[0].parse(), key) {
            (Ok(start), Some(key)) => notes.push((start, key)),
            _ => return Err(Error::new(format!("{LABELS}: {line}"))),
        }
    }
    notes.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(notes)
}

/// The inharmonicity of `string` stopped at `key`, as chiff's flat-top has it.
fn stiffness(string: usize, key: u8) -> f64 {
    let name = format!("stiffness.{string}");
    let constants = chiff::tuning::guitar::constants(GuitarKind::FlatTop);
    let open = constants.iter().find(|(field, _)| *field == name);
    let fret = f64::from(key.saturating_sub(OPEN[string - 1]));
    open.map_or(5e-5, |(_, v)| *v) * 2f64.powf(fret / 6.0)
}

/// Which of [`KNOTS`] `hz` lies within half an octave of.
fn knot(hz: f64) -> Option<usize> {
    KNOTS.iter().position(|k| (hz / k).log2().abs() <= 0.5)
}

/// The middle of each knot's `values`; none where they are too few.
fn middles(values: &[Vec<f64>; KNOTS.len()]) -> [Option<f64>; KNOTS.len()] {
    core::array::from_fn(|i| median(&values[i]).filter(|_| values[i].len() >= FEWEST))
}

/// The middle over the takes of each partial of a key.
fn typical(notes: &[&Note]) -> Vec<Partial> {
    let count = notes.iter().map(|n| n.partials.len()).min().unwrap_or(0);
    (0..count)
        .map(|n| {
            let takes = || notes.iter().map(|note| note.partials[n]);
            let losses: Vec<f64> = takes().filter_map(|p| p.loss).collect();
            Partial {
                hz: notes[0].partials[n].hz,
                start: median(&takes().map(|p| p.start).collect::<Vec<_>>()).unwrap_or(0.0),
                loss: median(&losses).filter(|_| 2 * losses.len() > notes.len()),
            }
        })
        .collect()
}

/// What the palm of one player does, from `takes` of both kinds: each partial
/// muted against the same one open.
fn palm_of(takes: &[&Measured]) -> ([Option<f64>; KNOTS.len()], [Option<f64>; KNOTS.len()]) {
    let mut keys: BTreeMap<(usize, u8), [Vec<&Note>; 2]> = BTreeMap::new();
    for take in takes {
        for note in &take.notes {
            let own = keys.entry((take.string, note.key)).or_default();
            own[usize::from(take.muted)].push(note);
        }
    }
    let mut losses: [Vec<f64>; KNOTS.len()] = Default::default();
    let mut tones: [Vec<f64>; KNOTS.len()] = Default::default();
    for string in 1..=OPEN.len() {
        // Hz and how much softer it starts, of partials clear where open.
        let mut starts = Vec::new();
        for (_, [open, muted]) in keys.iter().filter(|((on, _), _)| *on == string) {
            if open.is_empty() || muted.is_empty() {
                continue;
            }
            for (open, muted) in typical(open).iter().zip(typical(muted)) {
                let Some(loss) = open.loss else { continue };
                starts.push((open.hz, muted.start - open.start));
                if let (Some(muted), Some(at)) = (muted.loss, knot(open.hz)) {
                    losses[at].push(muted - loss);
                }
            }
        }
        let low = starts.iter().filter(|(hz, _)| *hz < UNTOUCHED);
        let Some(gain) = median(&low.map(|s| s.1).collect::<Vec<_>>()) else {
            continue;
        };
        for (hz, softer) in starts {
            if let Some(at) = knot(hz) {
                tones[at].push(softer - gain);
            }
        }
    }
    (middles(&losses), middles(&tones))
}

/// What each player's palm does, those who mute the least first.
fn palms(takes: &[&Measured]) -> Vec<(String, Palm)> {
    let mut players: BTreeMap<&str, Vec<&Measured>> = BTreeMap::new();
    for take in takes {
        players.entry(&take.player).or_default().push(take);
    }
    let mut palms: Vec<(String, Palm)> = players
        .into_iter()
        .map(|(player, takes)| {
            let (loss, tone) = palm_of(&takes);
            let known = |values: [Option<f64>; KNOTS.len()]| values.map(|v| v.unwrap_or(f64::NAN));
            let palm = Palm {
                loss: known(loss),
                tone: known(tone),
            };
            (player.to_string(), palm)
        })
        .collect();
    palms.sort_by(|a, b| a.1.firmness().total_cmp(&b.1.firmness()));
    palms
}

impl Palm {
    /// How much faster partials fall, over all knots by their ratios but the
    /// lowest, which some players' recordings do not tell.
    fn firmness(&self) -> f64 {
        self.loss[1..].iter().map(|v| v.max(0.1).ln()).sum()
    }

    /// The middle of `palms` at each knot; of an even count between the two
    /// middle ones.
    fn middle(palms: &[(String, Palm)]) -> Palm {
        let of = |values: fn(&Palm) -> &[f64; KNOTS.len()]| {
            core::array::from_fn(|i| {
                let known = palms.iter().map(|(_, palm)| values(palm)[i]);
                let mut known: Vec<f64> = known.filter(|v| v.is_finite()).collect();
                known.sort_by(f64::total_cmp);
                let last = known.len().saturating_sub(1);
                let at = |i: usize| known.get(i).copied().unwrap_or(f64::NAN);
                (at(last / 2) + at(last.div_ceil(2))) / 2.0
            })
        };
        Palm {
            loss: of(|p| &p.loss),
            tone: of(|p| &p.tone),
        }
    }

    fn fields(&self, name: &str) -> Vec<(String, f64)> {
        let tenth = |v: f64| (v * 10.0).round() / 10.0 + 0.0;
        let named = |what: &str, values: &[f64]| -> Vec<(String, f64)> {
            let knots = KNOTS.iter().zip(values);
            knots
                .map(|(hz, v)| (format!("{name}.{what}.{hz}"), tenth(*v)))
                .collect()
        };
        let mut fields = named("loss", &self.loss);
        // It makes nothing brighter, and leaves the low partials alone.
        fields.extend(named("tone", &self.tone.map(|v| v.min(0.0))));
        fields
    }
}

/// `palms`, a line each for losses and starts.
fn table(palms: &[(String, Palm)]) -> String {
    let mut table = "who\twhat".to_string();
    KNOTS.iter().for_each(|hz| table += &format!("\t{hz}"));
    for (who, palm) in palms {
        for (what, values) in [("loss", palm.loss), ("tone", palm.tone)] {
            table += &format!("\n{who}\t{what}");
            values.iter().for_each(|v| table += &format!("\t{v:.1}"));
        }
    }
    table + "\n"
}

impl Recipe for PalmRecipe {
    const NAME: &'static str = "guitar-palm";
    const INSTRUMENT: Option<InstrumentKind> = Some(InstrumentKind::Guitar);
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "tuning/guitar-palm/palm.tsv";
    type Measured = Measured;
    type Tuned = Tuned;

    fn corpora(&self) -> Vec<&'static str> {
        vec![CORPUS]
    }

    fn measure(&self, file: &Path, row: &Row, corpus: &Corpus<'_>) -> Result<Option<Measured>> {
        let Some((muted, string)) = played(row)? else {
            return Ok(None);
        };
        let labels = corpus.file(LABELS)?;
        let labels = std::fs::read_to_string(&labels)
            .map_err(|e| Error::new(format!("{}: {e}", labels.display())))?;
        let labels = labelled(&labels, &row.path)?;
        let audio = Audio::read_wav(file)?.halved_to(RATE);
        let second = f64::from(audio.rate);
        let ends = labels.iter().skip(1).map(|(next, _)| next - APART);
        let notes = labels.iter().zip(ends.chain([f64::INFINITY]));
        let notes = notes.filter_map(|(&(start, key), end)| {
            let from = ((start - SOONER).max(0.0) * second) as usize;
            let to = (end.min(start + HEARD) * second) as usize;
            let x = audio.samples.get(from..to.min(audio.samples.len()))?;
            measure::note(x, audio.rate, key, stiffness(string, key))
        });
        Ok(Some(Measured {
            player: row.singer.clone().unwrap_or_default(),
            string,
            muted,
            notes: notes.collect(),
        }))
    }

    fn columns(&self) -> Vec<String> {
        ["string", "muted", "key", "partial", "hz", "start", "loss"]
            .map(String::from)
            .into()
    }

    fn lines(&self, measured: &Measured, _row: &Row) -> Vec<Vec<String>> {
        let notes = measured.notes.iter().flat_map(|note| {
            (1..).zip(&note.partials).map(|(n, partial)| {
                vec![
                    measured.string.to_string(),
                    measured.muted.to_string(),
                    note.key.to_string(),
                    format!("{n}"),
                    format!("{:.1}", partial.hz),
                    format!("{:.1}", partial.start),
                    partial.loss.map_or(String::new(), |v| format!("{v:.1}")),
                ]
            })
        });
        notes.collect()
    }

    fn summary(&self, measured: &[&Measured]) -> String {
        let notes: usize = measured.iter().map(|m| m.notes.len()).sum();
        format!("{notes} notes\n{}", table(&palms(measured)))
    }

    fn fit(&self, data: &Selection<'_, Measured>, _cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        let takes: Vec<&Measured> = data.items().iter().map(|item| &item.value).collect();
        let palms = palms(&takes);
        if palms.len() <= FIRMEST {
            return Err(Error::new(format!("only {} players", palms.len())));
        }
        let mut fields = Palm::middle(&palms).fields("usual");
        fields.extend(Palm::middle(&palms[palms.len() - FIRMEST..]).fields("firm"));
        Ok(data.fitted(Tuned(fields)))
    }

    fn shipped(&self) -> Tuned {
        Tuned(chiff::tuning::guitar::palms())
    }

    fn emit(&self, tuned: &Tuned) -> String {
        let lines = tuned.0.iter().map(|(f, v)| format!("{f}\t{v}\n"));
        std::iter::once("field\tvalue\n".to_string())
            .chain(lines)
            .collect()
    }

    fn report(&self, fit: &Fitted<Tuned>, _validation: &Selection<'_, Measured>) -> Result<String> {
        let own = palms(&listen::own()?.iter().collect::<Vec<_>>());
        Ok(format!(
            "# The guitar's palm mutes\n\n```\n{}```\n\nchiff's own notes under a palm \
             at so many per cent, measured against its open ones as the recordings \
             are:\n\n```\n{}```\n",
            self.emit(fit.value()),
            table(&own)
        ))
    }
}
