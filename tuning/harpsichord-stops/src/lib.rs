//! The recipe of the harpsichord's stops: where the quills of each pluck
//! the strings, read from the partials they leave weak, how much sooner the
//! pads of the lute stop let each partial die away, and how each stop sounds
//! as a whole (`sound.rs`).

mod listen;
mod sound;

pub use listen::listen;

use chiff::{
    Harpsichord, HarpsichordRegistration, HarpsichordStop, Instrument, InstrumentKind, Micros,
    Note, Renderer, Sound,
};
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::median;
use chiff_tune::measure::plucked::{self, Fall, Plucked};
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{Context, Corpus, Fields, Recipe};
use chiff_tune::{Error, Result};
use serde::{Deserialize, Serialize};
use sound::Whole;
use std::f64::consts::PI;
use std::path::Path;

/// The rate notes are measured at, about.
const RATE: u32 = 44_100;

/// The inharmonicity the strings are expected near.
const STIFFNESS: f64 = 3e-5;

/// The choirs recorded alone, by the manifest's name of each: the stop of
/// chiff it stands for, and by how many semitones it sounds above the key
/// at A4 = 440 Hz: the 4′ an octave, those tuned to 415 Hz one below.
const CHOIRS: &[(&str, HarpsichordStop, i8)] = &[
    ("flemish", HarpsichordStop::Back8, 0),
    ("english", HarpsichordStop::Back8, 0),
    ("italian", HarpsichordStop::Back8, 0),
    ("barton-left", HarpsichordStop::Back8, -1),
    ("barton-right", HarpsichordStop::Front8, -1),
    ("baillon-upper", HarpsichordStop::Front8, -1),
    ("flemish-4", HarpsichordStop::Choir4, 12),
];

/// The corpora, by manifest name.
const CORPORA: [&str; 3] = ["vcsl-harpsichord", "edinburgh-barton", "edinburgh-baillon"];

/// Both 8′ strings together, of the instrument with each of them alone,
/// tuned as they are.
const BOTH: &str = "barton-both";
const LEFT: &str = "barton-left";
const RIGHT: &str = "barton-right";
const BOTH_ABOVE: i8 = -1;

/// The 8′ and the 4′ recorded in one place, at one distance.
const EIGHT: &str = "flemish";
const FOUR: &str = "flemish-4";

/// The same strings without and with the pads of the lute stop.
const OPEN: &str = "english";
const MUTED: &str = "english-lute";

/// The keys, as they sound, between which a plucking point is read.
const KNOTS: [f64; 5] = [36.0, 48.0, 60.0, 72.0, 84.0];

/// The levels at 0.06, 0.1 and 0.17 s are taken together, so that beats
/// matter less.
const EARLY: core::ops::RangeInclusive<usize> = 1..=3;

/// The partials that tell the plucking point: those the soundboard still
/// radiates well, in Hz.
const TELLING: core::ops::Range<f64> = 150.0..6000.0;

/// The bands the pads' damping is gathered in, by their middle in Hz, an
/// octave wide each.
const BANDS: [f64; 5] = [350.0, 700.0, 1400.0, 2800.0, 5600.0];

/// The recipe.
pub struct StopsRecipe;

/// A note measured: its partials, and as a whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Measured {
    note: Plucked,
    whole: Whole,
}

impl Measured {
    /// This note `louder` dB louder.
    fn louder(mut self, louder: f64) -> Measured {
        self.whole.level += louder;
        for partial in &mut self.note.partials {
            let levels = partial.levels.iter_mut().chain(&mut partial.between);
            levels.flatten().for_each(|level| *level += louder);
        }
        self
    }
}

/// What the recipe tunes, field by field.
pub struct Tuned(Vec<(String, f64)>);

impl Fields for Tuned {
    fn fields(&self) -> Vec<(String, f64)> {
        self.0.clone()
    }
}

impl Tuned {
    /// All fields, one to a line.
    fn table(&self) -> String {
        let lines = self.0.iter().map(|(f, v)| format!("{f}\t{v}\n"));
        std::iter::once("field\tvalue\n".to_string())
            .chain(lines)
            .collect()
    }
}

fn hz_of(key: u8) -> f64 {
    440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0)
}

/// How far the sound of `singer`'s keys lies above them, in semitones.
fn above(singer: &str) -> i8 {
    if singer == BOTH {
        return BOTH_ABOVE;
    }
    CHOIRS
        .iter()
        .find(|(name, _, _)| *name == singer)
        .map_or(0, |(_, _, up)| *up)
}

/// The level of `partial` early in the note, in dB.
fn early(partial: &plucked::Partial) -> Option<f64> {
    let levels: Vec<f64> = EARLY
        .filter_map(|at| partial.level(at))
        .map(|level| 10f64.powf(level / 10.0))
        .collect();
    let mean = levels.iter().sum::<f64>() / levels.len() as f64;
    (!levels.is_empty()).then(|| 10.0 * mean.max(1e-30).log10())
}

/// The partials of `note` that tell where it is plucked: each one's number
/// and its level, with that of a string plucked at its very end taken off.
fn telling(note: &Plucked) -> Vec<(f64, f64)> {
    (1..)
        .map(f64::from)
        .zip(&note.partials)
        .take(24)
        .filter(|(_, p)| TELLING.contains(&p.hz))
        .filter_map(|(n, p)| early(p).map(|level| (n, level + 20.0 * n.log10())))
        .collect()
}

/// How far in dB the partials `heard` lie on average from those of a string
/// plucked at `share` of its length, whatever the level of the whole.
fn miss(heard: &[(f64, f64)], share: f64) -> f64 {
    // A gap is no deeper than 15 dB: a quill is not a point.
    let off: Vec<f64> = heard
        .iter()
        .map(|&(n, level)| level - 10.0 * ((PI * n * share).sin().powi(2) + 0.03).log10())
        .collect();
    let middle = median(&off).unwrap_or(0.0);
    off.iter().map(|v| (v - middle).abs()).sum::<f64>() / off.len().max(1) as f64
}

/// Where the strings of `notes` are plucked at each of [`KNOTS`], as a share
/// of their length, straight between them, that misses them least; NaN
/// where no note lies near.
fn plucked_at(notes: &[&Plucked]) -> [f64; KNOTS.len()] {
    let heard: Vec<(f64, Vec<(f64, f64)>)> = notes
        .iter()
        .map(|note| (f64::from(note.key), telling(note)))
        .collect();
    let at = |shares: &[f64; KNOTS.len()], key: f64| {
        let i = KNOTS.iter().skip(1).take(KNOTS.len() - 2);
        let i = i.filter(|&&k| k < key).count();
        let t = ((key - KNOTS[i]) / (KNOTS[i + 1] - KNOTS[i])).clamp(0.0, 1.0);
        shares[i] * (shares[i + 1] / shares[i]).powf(t)
    };
    let missed = |shares: &[f64; KNOTS.len()]| -> f64 {
        heard.iter().map(|(k, h)| miss(h, at(shares, *k))).sum()
    };
    let grid = || (10..=100).map(|i| f64::from(i) * 0.005);
    let mut best = (f64::INFINITY, [0.0; KNOTS.len()]);
    for start in [0.1, 0.14, 0.2] {
        let mut shares = KNOTS.map(|k| (start * 2f64.powf((k - 48.0) / 24.0)).clamp(0.05, 0.5));
        let mut last = f64::INFINITY;
        loop {
            for i in 0..KNOTS.len() {
                let tried = grid().map(|share| {
                    let mut tried = shares;
                    tried[i] = share;
                    (missed(&tried), share)
                });
                let least = tried.min_by(|a, b| a.0.total_cmp(&b.0));
                shares[i] = least.expect("the grid is not empty").1;
            }
            let now = missed(&shares);
            if now > last - 1e-3 {
                break;
            }
            last = now;
        }
        if last < best.0 {
            best = (last, shares);
        }
    }
    let near = |k: f64| heard.iter().any(|(key, _)| (key - k).abs() <= 6.0);
    core::array::from_fn(|i| if near(KNOTS[i]) { best.1[i] } else { f64::NAN })
}

/// How much sooner per s the partials of `muted` fall than those of `open`
/// on the same keys, the median by band.
fn pads(open: &[&Plucked], muted: &[&Plucked]) -> Vec<(String, f64)> {
    let mut sooner = Vec::new();
    for muted in muted {
        let Some(open) = open.iter().find(|open| open.key == muted.key) else {
            continue;
        };
        for (a, b) in open.partials.iter().zip(&muted.partials) {
            let loss = |p: &plucked::Partial| p.fall.as_ref().map(Fall::loss);
            if let (Some(a_loss), Some(b_loss)) = (loss(a), loss(b)) {
                sooner.push((a.hz, b_loss - a_loss));
            }
        }
    }
    BANDS
        .iter()
        .filter_map(|&middle| {
            let near = sooner
                .iter()
                .filter(|(hz, _)| (hz / middle).log2().abs() <= 0.5);
            let value = median(&near.map(|(_, v)| *v).collect::<Vec<_>>())?;
            Some((format!("pads.{middle}"), (value * 100.0).round() / 100.0))
        })
        .collect()
}

/// The fields of `notes`, each with its name in the manifest.
fn tuned(notes: &[(&str, &Measured)]) -> Tuned {
    let all = |name: &str| -> Vec<&Measured> {
        let own = notes.iter().filter(|(n, _)| *n == name);
        own.map(|(_, note)| *note).collect()
    };
    let of = |name: &str| -> Vec<&Plucked> { all(name).iter().map(|m| &m.note).collect() };
    // By the key played: the 4′ sounds an octave above it.
    let wholes = |name: &str| -> Vec<(u8, &Whole)> {
        let octave = if name == FOUR { 12 } else { 0 };
        let all = all(name).into_iter();
        all.map(|m| (m.note.key - octave, &m.whole)).collect()
    };
    let mut fields = Vec::new();
    for stop in HarpsichordStop::ALL {
        let choirs = CHOIRS.iter().filter(|(_, s, _)| s == stop);
        let choirs: Vec<_> = choirs
            .map(|(name, _, _)| of(name))
            .filter(|notes| !notes.is_empty())
            .map(|notes| plucked_at(&notes))
            .collect();
        for (i, knot) in KNOTS.iter().enumerate() {
            let logs = choirs.iter().map(|shares| shares[i].ln());
            let logs: Vec<f64> = logs.filter(|v| v.is_finite()).collect();
            if !logs.is_empty() {
                let mean = (logs.iter().sum::<f64>() / logs.len() as f64).exp();
                let name = format!("pluck.{stop:?}.{knot}").to_lowercase();
                fields.push((name, (mean * 1000.0).round() / 1000.0));
            }
        }
    }
    fields.extend(pads(&of(OPEN), &of(MUTED)));
    let front = sound::louder(&wholes(RIGHT), &wholes(LEFT));
    fields.extend(sound::levels("front8", front, false));
    let four = sound::louder(&wholes(FOUR), &wholes(EIGHT));
    fields.extend(sound::levels("choir4", four, true));
    fields.extend(sound::together(&of(BOTH), &of(LEFT), &of(RIGHT)));
    for stop in HarpsichordStop::ALL {
        let choirs = CHOIRS.iter().filter(|(_, s, _)| s == stop);
        let muted = (*stop == HarpsichordStop::Lute8).then_some(MUTED);
        let choirs = choirs.map(|(name, _, _)| *name).chain(muted);
        let choirs = choirs.map(wholes).filter(|notes| !notes.is_empty());
        let name = format!("{stop:?}").to_lowercase();
        fields.extend(sound::treble(&name, &choirs.collect::<Vec<_>>()));
    }
    Tuned(fields)
}

/// The key a recording of a held note is listed under; none of another.
fn held_key(row: &Row) -> Result<Option<u8>> {
    let key = row.note.strip_prefix("held ").map(str::parse);
    key.transpose()
        .map_err(|_| Error::new(format!("{}: note {:?}", row.path, row.note)))
}

/// chiff's note of `stops` on `key`, `ms` long, at `rate`.
fn play(stops: &[HarpsichordStop], key: u8, ms: i64, rate: u32) -> Result<Audio> {
    let registration = HarpsichordRegistration::new(stops);
    let harpsichord = Instrument::Harpsichord(Harpsichord::default().registration(registration));
    let note = Note::new(harpsichord, hz_of(key), Micros::from_millis(ms));
    let sound = Renderer::new(rate)
        .and_then(|mut r| r.render(&Sound::Note(note)))
        .map_err(|e| Error::new(e.to_string()))?;
    Ok(Audio {
        samples: sound.samples.iter().map(|&v| f64::from(v)).collect(),
        rate,
    })
}

/// The note of a string sounding at `key` in `channels`.
fn measured(channels: &[Audio], key: u8) -> Result<Measured> {
    let halved: Vec<Audio> = channels.iter().map(|c| c.clone().halved_to(RATE)).collect();
    let mut note = plucked::measure_stiff(&halved, hz_of(key), STIFFNESS)?;
    note.key = key;
    Ok(Measured {
        note,
        whole: Whole::of(channels, hz_of(key)),
    })
}

/// chiff's stops on `key` as the choirs recorded: each alone, as loud as it
/// is in a registration with the back 8′, and the two 8′ together.
fn own_notes(key: u8) -> Result<Vec<(&'static str, Measured)>> {
    use HarpsichordStop::{Back8, Choir4, Front8, Lute8};
    let sound = |stops: &[HarpsichordStop]| play(stops, key, 6_000, 48_000);
    let [back, front, four, lute] = [Back8, Front8, Choir4, Lute8].map(|stop| sound(&[stop]));
    let (back, front, four, lute) = (back?, front?, four?, lute?);
    let both = sound(&[Back8, Front8])?;
    // How much louder `one` is than the back 8′ in `mix`, and that than
    // alone. Two strings drift apart: only their start tells.
    let gains = |mix: &Audio, one: &Audio| {
        let start = |audio: &Audio| audio.samples[..4_800].to_vec();
        let (back, one) = sound::gains(&start(mix), &start(&back), &start(one));
        (20.0 * back.log10(), 20.0 * one.log10())
    };
    let (back_up, front_up) = gains(&both, &front);
    let (back_by_four, four_up) = gains(&sound(&[Back8, Choir4])?, &four);
    let back = measured(&[back], key)?;
    let front = measured(&[front], key)?;
    let four = measured(&[four], key + 12)?;
    Ok(vec![
        (EIGHT, back.clone()),
        (OPEN, back.clone()),
        (LEFT, back.louder(back_up)),
        (RIGHT, front.louder(front_up)),
        (BOTH, measured(&[both], key)?),
        (FOUR, four.louder(four_up - back_by_four)),
        (MUTED, measured(&[lute], key)?),
    ])
}

impl Recipe for StopsRecipe {
    const NAME: &'static str = "harpsichord-stops";
    const INSTRUMENT: Option<InstrumentKind> = Some(InstrumentKind::Harpsichord);
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "tuning/harpsichord-stops/stops.tsv";
    type Measured = Measured;
    type Tuned = Tuned;

    fn corpora(&self) -> Vec<&'static str> {
        CORPORA.into()
    }

    fn measure(&self, file: &Path, row: &Row, _corpus: &Corpus<'_>) -> Result<Option<Measured>> {
        let singer = row.singer.as_deref().unwrap_or("-");
        let used = [MUTED, BOTH].contains(&singer) || CHOIRS.iter().any(|(n, _, _)| *n == singer);
        let Some(key) = held_key(row)?.filter(|_| used) else {
            return Ok(None);
        };
        let channels = Audio::read_channels(file)?;
        measured(&channels, key.saturating_add_signed(above(singer))).map(Some)
    }

    fn columns(&self) -> Vec<String> {
        ["key", "partial", "hz", "early_db", "loss"]
            .map(String::from)
            .into()
    }

    fn lines(&self, measured: &Measured, _row: &Row) -> Vec<Vec<String>> {
        let note = &measured.note;
        let cell = |v: Option<f64>| v.map_or(String::new(), |v| format!("{v:.2}"));
        let partials = (1..).zip(&note.partials);
        partials
            .map(|(n, p)| {
                vec![
                    note.key.to_string(),
                    format!("{n}"),
                    format!("{:.1}", p.hz),
                    cell(early(p)),
                    cell(p.fall.as_ref().map(Fall::loss)),
                ]
            })
            .collect()
    }

    fn fit(&self, data: &Selection<'_, Measured>, _cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        let items = data.items().iter();
        let notes: Vec<_> = items
            .map(|m| (m.row.singer.as_deref().unwrap_or("-"), &m.value))
            .collect();
        Ok(data.fitted(tuned(&notes)))
    }

    /// chiff's own stops, measured as the recordings are.
    fn shipped(&self) -> Tuned {
        const THREADS: u8 = 4;
        let notes: Vec<(&str, Measured)> = std::thread::scope(|scope| {
            let played: Vec<_> = (0..THREADS)
                .map(|t| {
                    scope.spawn(move || {
                        let keys = (30 + 2 * t..=88).step_by(2 * usize::from(THREADS));
                        keys.flat_map(|key| own_notes(key).expect("chiff's own notes measure"))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            let played = played.into_iter().map(|notes| notes.join());
            played.flat_map(|n| n.expect("a thread ends")).collect()
        });
        let notes: Vec<_> = notes.iter().map(|(name, note)| (*name, note)).collect();
        tuned(&notes)
    }

    /// The table which the constants in chiff's `harpsichord/stops.rs` are
    /// set from by hand.
    fn emit(&self, tuned: &Tuned) -> String {
        tuned.table()
    }

    fn report(&self, fit: &Fitted<Tuned>, _validation: &Selection<'_, Measured>) -> Result<String> {
        Ok(format!(
            "# The harpsichord's stops\n\nRecordings:\n\n```\n{}```\n\nchiff:\n\n```\n{}```\n",
            fit.value().table(),
            self.shipped().table()
        ))
    }
}
