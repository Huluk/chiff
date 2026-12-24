//! The recipe of the harpsichord's stops: where the quills of each pluck
//! the strings, read from the partials they leave weak, and how much sooner
//! the pads of the lute stop let each partial die away.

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
fn tuned(notes: &[(&str, &Plucked)]) -> Tuned {
    let of = |name: &str| -> Vec<&Plucked> {
        let own = notes.iter().filter(|(n, _)| *n == name);
        own.map(|(_, note)| *note).collect()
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
    Tuned(fields)
}

/// chiff's note of `stop` alone on `key`, measured as a recording.
fn of_chiff(stop: HarpsichordStop, key: u8, up: i8) -> Result<Plucked> {
    let registration = HarpsichordRegistration::new(&[stop]);
    let harpsichord = Instrument::Harpsichord(Harpsichord::default().registration(registration));
    let note = Note::new(harpsichord, hz_of(key), Micros(6_000_000));
    let sound = Renderer::new(48_000)
        .and_then(|mut r| r.render(&Sound::Note(note)))
        .map_err(|e| Error::new(e.to_string()))?;
    let audio = Audio {
        samples: sound.samples.iter().map(|&v| f64::from(v)).collect(),
        rate: sound.sample_rate,
    };
    let audio = audio.halved_to(RATE);
    let mut note =
        plucked::measure_stiff(&[audio], hz_of(key.saturating_add_signed(up)), STIFFNESS)?;
    note.key = key.saturating_add_signed(up);
    Ok(note)
}

impl Recipe for StopsRecipe {
    const NAME: &'static str = "harpsichord-stops";
    const INSTRUMENT: InstrumentKind = InstrumentKind::Harpsichord;
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "tuning/harpsichord-stops/stops.tsv";
    type Measured = Plucked;
    type Tuned = Tuned;

    fn corpora(&self) -> Vec<&'static str> {
        vec!["vcsl-harpsichord", "edinburgh-barton", "edinburgh-baillon"]
    }

    fn measure(&self, file: &Path, row: &Row, _corpus: &Corpus<'_>) -> Result<Option<Plucked>> {
        let singer = row.singer.as_deref().unwrap_or("-");
        let used = singer == MUTED || CHOIRS.iter().any(|(name, _, _)| *name == singer);
        let Some(key) = row.note.strip_prefix("held ").filter(|_| used) else {
            return Ok(None);
        };
        let key: u8 = key
            .parse()
            .map_err(|_| Error::new(format!("{}: note {:?}", row.path, row.note)))?;
        let key = key.saturating_add_signed(above(singer));
        let channels: Vec<Audio> = Audio::read_channels(file)?
            .into_iter()
            .map(|c| c.halved_to(RATE))
            .collect();
        let mut note = plucked::measure_stiff(&channels, hz_of(key), STIFFNESS)?;
        note.key = key;
        Ok(Some(note))
    }

    fn columns(&self) -> Vec<String> {
        ["key", "partial", "hz", "early_db", "loss"]
            .map(String::from)
            .into()
    }

    fn lines(&self, note: &Plucked, _row: &Row) -> Vec<Vec<String>> {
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

    fn fit(&self, data: &Selection<'_, Plucked>, _cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        let items = data.items().iter();
        let notes: Vec<_> = items
            .map(|m| (m.row.singer.as_deref().unwrap_or("-"), &m.value))
            .collect();
        Ok(data.fitted(tuned(&notes)))
    }

    /// chiff's own stops, each alone, measured as the recordings are.
    fn shipped(&self) -> Tuned {
        // The lute stop's strings are the back choir's.
        let named = [
            ("flemish", HarpsichordStop::Back8, 0),
            ("barton-right", HarpsichordStop::Front8, 0),
            ("flemish-4", HarpsichordStop::Choir4, 12),
            (OPEN, HarpsichordStop::Back8, 0),
            (MUTED, HarpsichordStop::Lute8, 0),
        ];
        let notes: Vec<(&str, Plucked)> = std::thread::scope(|scope| {
            let played = named.map(|(name, stop, up)| {
                scope.spawn(move || -> Vec<(&str, Plucked)> {
                    let keys = (30..=88).step_by(2);
                    keys.map(|key| (name, of_chiff(stop, key, up).expect("it measures")))
                        .collect()
                })
            });
            let played = played.map(|notes| notes.join().expect("chiff's own notes measure"));
            played.into_iter().flatten().collect()
        });
        let notes: Vec<_> = notes.iter().map(|(name, note)| (*name, note)).collect();
        tuned(&notes)
    }

    /// The table which the constants in chiff's `harpsichord/stops.rs` are
    /// set from by hand.
    fn emit(&self, tuned: &Tuned) -> String {
        tuned.table()
    }

    fn report(&self, fit: &Fitted<Tuned>, _validation: &Selection<'_, Plucked>) -> Result<String> {
        Ok(format!(
            "# The harpsichord's stops\n\nRecordings:\n\n```\n{}```\n\nchiff:\n\n```\n{}```\n",
            fit.value().table(),
            self.shipped().table()
        ))
    }
}
