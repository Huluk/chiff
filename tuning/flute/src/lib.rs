//! The flute's recipe: what emphasis changes on chiff's bass, alto and
//! concert flute, fitted to recordings at pp, mf and ff, and how near chiff's
//! tone at an emphasis of 0 comes to those at mf.

use chiff::{Flute, FluteKind, FluteSound, Instrument, InstrumentKind, Micros, Note, Renderer};
use chiff::{Sound, tuning};
use chiff_tune::inputs::Inputs;
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::emphasis::{self, Change, Reading, Rising};
use chiff_tune::measure::held::{self, Held};
use chiff_tune::measure::scale::{Played, hz_of, middle, scale};
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{Context, Corpus, Fields, Recipe};
use chiff_tune::{Error, Result};
use std::fmt::Write;
use std::path::Path;

/// The manifest of the recordings, in `tuning/data/`.
pub const CORPUS: &str = "iowa-flute";

/// The dynamics recorded, as a manifest row's note names them.
const DYNAMICS: [&str; 3] = ["pp", "mf", "ff"];

/// A harmonic at an anchor is the median of the notes this near.
const NEAR: u8 = 3;

/// Harmonics are compared up to this many, and down to [`COMPARED`] dB.
const HARMONICS: usize = 8;

/// Levels are compared down to here, in dB against the fundamental: below,
/// chiff's breath covers its partials.
const COMPARED: f64 = -45.0;

/// A flute's change is nearly the same at every Hz.
const READING: Reading = Reading {
    faintest: COMPARED,
    share: 0.5,
    rising: Rising::Pooled,
};

/// From here up a note is high: its attack follows the emphasis, and its tone
/// less (`high_tone` in `inputs.toml`).
const HIGH: u8 = 84;

/// How many times as long high notes take to rise at ff and at pp as at mf, in
/// the median of the notes of one key and take.
fn attacks(takes: &Takes) -> Result<(f64, f64)> {
    let ratio = |dynamic: usize| {
        let mut ratios = Vec::new();
        for take in takes {
            for note in take[dynamic].iter().filter(|p| p.key >= HIGH) {
                let plain = take[1].iter().filter(|p| p.key == note.key);
                let rises = plain.filter_map(|p| Some(note.held.rise_ms? / p.held.rise_ms?));
                ratios.extend(rises);
            }
        }
        middle(ratios).ok_or_else(|| Error::new("no high notes rise".to_string()))
    };
    Ok((ratio(2)?, ratio(0)?))
}

/// A kind of flute as its fields name it, the sets of recordings it was played
/// in (the `singer` of their rows), and the keys its emphasis is fitted at.
struct Kind {
    name: &'static str,
    kind: FluteKind,
    takes: &'static [&'static str],
    anchors: &'static [u8],
}

const KINDS: [Kind; 3] = [
    Kind {
        name: "bass",
        kind: FluteKind::Bass,
        takes: &["bass"],
        anchors: &[48, 53, 58, 63, 68],
    },
    Kind {
        name: "alto",
        kind: FluteKind::Alto,
        takes: &["alto"],
        anchors: &[55, 60, 65, 70],
    },
    Kind {
        name: "concert",
        kind: FluteKind::Concert,
        takes: &["concert-nonvib", "concert-vib"],
        anchors: &[60, 65, 69, 74, 79, 84, 89, 94],
    },
];

/// The notes of one kind at pp, mf and ff, a set for each of its takes.
type Takes = Vec<[Vec<Played>; 3]>;

/// The harmonics from the second of one kind near one key at mf, in dB against
/// the fundamental; None where fewer than half of the notes have one.
#[derive(Debug, Clone, PartialEq)]
struct Tone {
    kind: &'static str,
    key: u8,
    levels: Vec<Option<f64>>,
}

/// How notes at pp, mf or ff start and breathe near one key, in the median.
struct Manner {
    kind: &'static str,
    key: u8,
    dynamic: &'static str,
    rise_ms: Option<f64>,
    noise_db: Option<f64>,
}

/// Every kind at its anchors.
pub struct Tuned {
    /// What an emphasis of 1 and of -1 add to the partials.
    emphasis: Vec<Change>,
    /// What is read off the notes: the recorded ff and pp, and chiff's at the
    /// emphasis that is to sound so.
    heard: Vec<Change>,
    /// How many times its own attack a high note's is at an emphasis of 1 and
    /// of -1.
    attack: (f64, f64),
    /// The breath of high notes, as chosen by ear.
    breath: Vec<(String, f64)>,
    /// The recorded mf, and chiff's at an emphasis of 0.
    tones: Vec<Tone>,
    /// What the recordings change besides, which chiff leaves.
    manners: Vec<Manner>,
}

impl Fields for Tuned {
    /// `strong` and `gentle`, each `.<kind>.<key>.<Hz>`, and `heard.` with the
    /// same: what is added at an emphasis of 1 and of -1, and at the one that
    /// is to sound as recorded, in dB. `attack.strong` and `attack.gentle`, times
    /// a high note's own, and `breath.` with its `air`, `puff` and `high_puff`. Then
    /// `level_db.<kind>.<key>.<harmonic>` at an emphasis of 0, down to -45 dB
    /// against the fundamental.
    fn fields(&self) -> Vec<(String, f64)> {
        let mut fields = Vec::new();
        fields.extend(self.emphasis.iter().flat_map(|c| c.fields("")));
        fields.extend(self.heard.iter().flat_map(|c| c.fields("heard.")));
        fields.push(("attack.strong".into(), self.attack.0));
        fields.push(("attack.gentle".into(), self.attack.1));
        let breath = self.breath.iter();
        fields.extend(breath.map(|(name, value)| (format!("breath.{name}"), *value)));
        for tone in &self.tones {
            for (n, level) in tone.levels.iter().enumerate() {
                let field = format!("level_db.{}.{}.{}", tone.kind, tone.key, n + 2);
                fields.push((field, level.unwrap_or(COMPARED).max(COMPARED)));
            }
        }
        fields
    }
}

/// The levels of `held` from the second harmonic, against its fundamental.
fn above_first(held: &Held) -> Option<Vec<Option<f64>>> {
    let first = (*held.levels.first()?)?;
    let above = held.levels.iter().skip(1).take(HARMONICS - 1);
    Some(above.map(|level| level.map(|db| db - first)).collect())
}

/// The tone of `kind` at each of its anchors, of its notes at mf.
fn tones(kind: &Kind, takes: &Takes) -> Vec<Tone> {
    let tone = |&key: &u8| {
        let notes = takes.iter().flat_map(|[_, mf, _]| mf);
        let near: Vec<_> = notes
            .filter(|p| p.key.abs_diff(key) <= NEAR)
            .filter_map(|p| above_first(&p.held))
            .collect();
        let level = |n: usize| {
            let found: Vec<f64> = near.iter().filter_map(|l| *l.get(n)?).collect();
            let enough = 2 * found.len() >= near.len();
            enough.then(|| middle(found)).flatten().map(f64::round)
        };
        Tone {
            kind: kind.name,
            key,
            levels: (0..HARMONICS - 1).map(level).collect(),
        }
    };
    kind.anchors.iter().map(tone).collect()
}

fn manners(kind: &Kind, takes: &Takes) -> Vec<Manner> {
    let mut manners = Vec::new();
    for &key in kind.anchors {
        for (i, dynamic) in DYNAMICS.into_iter().enumerate() {
            let notes = takes.iter().flat_map(|take| &take[i]);
            let near: Vec<&Held> = notes
                .filter(|p| p.key.abs_diff(key) <= NEAR)
                .map(|p| &p.held)
                .collect();
            manners.push(Manner {
                kind: kind.name,
                key,
                dynamic,
                rise_ms: middle(near.iter().filter_map(|h| h.rise_ms).collect()),
                noise_db: middle(near.iter().map(|h| h.noise_db).collect()),
            });
        }
    }
    manners
}

fn change(kind: &Kind, takes: &Takes) -> Result<Change> {
    Change::measured(kind.name, kind.anchors, takes, READING)
}

/// chiff's note of `kind` at `key` without vibrato, played at `emphasis`,
/// measured as the recordings are.
fn rendered(kind: FluteKind, key: u8, emphasis: f64) -> Result<Played> {
    const RATE: u32 = 48_000;
    let error = |e: chiff::Error| Error::new(format!("key {key}: {e}"));
    let flute = Flute::default().sound(FluteSound::Only(kind)).vibrato(0.0);
    let length = Micros::from_millis(1500);
    let note = Note::new(Instrument::Flute(flute), hz_of(key), length).emphasis(emphasis);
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

/// chiff's own notes of `kind` at an emphasis of -`at`, 0 and `at`, at every
/// key it is recorded at.
fn own(kind: &Kind, at: f64) -> Result<Takes> {
    let notes = |emphasis| {
        let keys = kind.kind.range();
        keys.map(|key| rendered(kind.kind, key, emphasis))
            .collect::<Result<Vec<_>>>()
    };
    Ok(vec![[notes(-at)?, notes(0.0)?, notes(at)?]])
}

/// The flute's recipe.
pub struct FluteRecipe;

impl Recipe for FluteRecipe {
    const NAME: &'static str = "flute";
    const INSTRUMENT: Option<InstrumentKind> = Some(InstrumentKind::Flute);
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "tuning/flute/emphasis.tsv";
    type Measured = Vec<Played>;
    type Tuned = Tuned;

    fn corpora(&self) -> Vec<&'static str> {
        vec![CORPUS]
    }

    fn measure(&self, file: &Path, row: &Row, _: &Corpus<'_>) -> Result<Option<Vec<Played>>> {
        scale(file, row).map(Some)
    }

    fn columns(&self) -> Vec<String> {
        ["key", "hz", "rise_ms", "noise_db", "levels_db"]
            .map(String::from)
            .to_vec()
    }

    fn lines(&self, notes: &Vec<Played>, _: &Row) -> Vec<Vec<String>> {
        let cell = |level: &Option<f64>| level.map_or("-".to_string(), |db| format!("{db:.0}"));
        let line = |Played { key, held }: &Played| {
            vec![
                key.to_string(),
                format!("{:.1}", held.hz),
                held.rise_ms.map_or(String::new(), |ms| ms.to_string()),
                format!("{:.1}", held.noise_db),
                held.levels.iter().map(cell).collect::<Vec<_>>().join(" "),
            ]
        };
        notes.iter().map(line).collect()
    }

    fn fit(&self, data: &Selection<'_, Vec<Played>>, cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        let at = emphasis::recorded(cx.inputs)?;
        let less = cx.inputs.adjust("high_tone")?.number()?;
        let mut tuned = Tuned {
            emphasis: Vec::new(),
            heard: Vec::new(),
            attack: (1.0, 1.0),
            breath: Vec::new(),
            tones: Vec::new(),
            manners: Vec::new(),
        };
        for kind in &KINDS {
            let notes = |take: &str, dynamic: &str| -> Vec<Played> {
                let rows = data.items().iter();
                rows.filter(|m| m.row.singer.as_deref() == Some(take))
                    .filter(|m| m.row.note.split(' ').next() == Some(dynamic))
                    .flat_map(|m| m.value.clone())
                    .collect()
            };
            let takes = kind.takes.iter();
            let takes: Takes = takes.map(|t| DYNAMICS.map(|d| notes(t, d))).collect();
            let heard = change(kind, &takes)?.less_from(HIGH, less);
            if matches!(kind.kind, FluteKind::Concert) {
                let (strong, gentle) = attacks(&takes)?;
                let full = |ratio: f64| (ratio.powf(1.0 / at) * 100.0).round() / 100.0;
                tuned.attack = (full(strong), full(gentle));
            }
            tuned.emphasis.push(heard.at_full(at));
            tuned.heard.push(heard);
            tuned.tones.extend(tones(kind, &takes));
            tuned.manners.extend(manners(kind, &takes));
        }
        for (name, _) in tuning::flute::high_breath() {
            let chosen = cx.inputs.fixed(&format!("breath.{name}"))?.number()?;
            tuned.breath.push((name.to_string(), chosen));
        }
        Ok(data.fitted(tuned))
    }

    /// chiff's tables, and its own notes measured as the recordings are.
    fn shipped(&self) -> Tuned {
        let inputs = Inputs::parse(include_str!("../inputs.toml")).expect("its inputs");
        let at = emphasis::recorded(&inputs).expect("its inputs");
        let (mut heard, mut all) = (Vec::new(), Vec::new());
        for kind in &KINDS {
            let own = own(kind, at).expect("chiff's own notes measure");
            heard.push(change(kind, &own).expect("chiff's own notes measure"));
            all.extend(tones(kind, &own));
        }
        let tables = |kind: &Kind| {
            let tables = tuning::flute::emphasis(kind.kind);
            Change::shipped(kind.name, kind.anchors, tables)
        };
        Tuned {
            emphasis: KINDS.iter().map(tables).collect(),
            heard,
            attack: tuning::flute::attack(),
            breath: tuning::flute::high_breath()
                .map(|(n, v)| (n.to_string(), v))
                .into(),
            tones: all,
            manners: Vec::new(),
        }
    }

    /// The tables of chiff's `flute/emphasis.rs`, which are copied from it.
    fn emit(&self, tuned: &Tuned) -> String {
        let mut text = emphasis::head();
        for change in &tuned.emphasis {
            text += &change.lines();
        }
        let (strong, gentle) = tuned.attack;
        let _ = write!(
            text,
            "\nattack\ttimes\nstrong\t{strong}\ngentle\t{gentle}\n"
        );
        text
    }

    /// What the recordings change besides their partials.
    fn report(&self, fit: &Fitted<Tuned>, _: &Selection<'_, Vec<Played>>) -> Result<String> {
        let mut text = String::from(
            "# How the recorded flutes start and breathe\n\n\
             | kind | key | dynamic | rise, ms | noise against the tone, dB |\n\
             |---|---|---|---|---|\n",
        );
        let cell = |value: Option<f64>| value.map_or("-".to_string(), |v| format!("{v:.0}"));
        for m in &fit.value().manners {
            let (rise, noise) = (cell(m.rise_ms), cell(m.noise_db));
            let (kind, key, dynamic) = (m.kind, m.key, m.dynamic);
            let _ = writeln!(text, "| {kind} | {key} | {dynamic} | {rise} | {noise} |");
        }
        Ok(text)
    }
}
