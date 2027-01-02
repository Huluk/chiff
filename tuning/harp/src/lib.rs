//! The harp's recipe: chiff's harps tuned to recordings.
//!
//! - [`partials`]: a recorded note taken apart into the swings of its string;
//! - [`strings`]: what the plucks say together: a string on the whole, how it
//!   stands to its neighbours, how much plucks differ;
//! - [`stops`]: how fast a string falls that a hand stops;
//! - [`notes`]: the notes measured, the recordings' and chiff's own.
//!
//! `emit --refit` writes every string of both harps into chiff, how much
//! plucks differ and what an emphasis changes.

use chiff::tuning::harp as tuning;
use chiff::{Harp, HarpKind, Instrument, InstrumentKind};
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::{db, median};
use chiff_tune::play::play;
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{self, Context, Corpus, Fields, Recipe};
use chiff_tune::verify::note::Listening;
use chiff_tune::{Error, Result};
use partials::Swing;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;
use std::process::ExitCode;
use stops::Stop;
use strings::{Change, Pluck, Spread};

pub mod notes;
pub mod partials;
pub mod stops;
pub mod strings;

/// The corpora: the notes of a concert harp and of a folk harp, and pieces with
/// their scores.
const CONCERT: &str = "vcsl-concert-harp";
const FOLK: &str = "etherealwinds-harp";
const STOPS: &str = "harpset";

/// Swings this many dB below the note's loudest at their start are left out.
const SOFTEST: f64 = 60.0;

/// How loud each string is, in LUFS: near a full-scale sine, for sizes about 1.
const EACH: f64 = -3.0;

/// The highest peak in dB against its loudness of a note that chiff sets to
/// -16 LUFS and a peak of 0.89, and 1.2 dB to spare: a pluck may peak that much
/// higher than its string on the whole.
const MOST_PEAK: f64 = 13.8;

/// Swings that lose more per s are quick: half of their size is gone within
/// some 50 ms.
const QUICK: f64 = 14.0;

/// The partials compared by [`Recipe::check`], and when, in s after the onset.
const PARTIALS: u32 = 6;
const AT: [f64; 2] = [0.06, 0.4];

/// The notes at which [`Emphasis`] is given: semitones above a string's pitch, and
/// from B3 to B7.
const ABOVE: [i32; 3] = [0, 12, 24];
const NOTES: [i32; 5] = [59, 71, 83, 95, 107];

/// The layers taken for medium and for strong plucks.
const MEDIUM: u8 = 2;
const STRONG: u8 = 3;

/// From how many Hz up a strong pluck may brighten, compared by `report`.
const FROM: [f64; 5] = [150.0, 250.0, 400.0, 500.0, 700.0];

/// See [`changes`].
type Changes = BTreeMap<(bool, u8), Vec<Change>>;

/// The harp's recipe.
pub struct HarpRecipe;

/// What is measured on one recording.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Heard {
    /// A note of the concert harp or, if `folk`, of the folk harp.
    Note {
        /// Which harp.
        folk: bool,
        /// Its MIDI key.
        key: u8,
        /// How strongly it is plucked, from 1 up.
        layer: u8,
        /// Which take of that, from 1 up.
        take: u8,
        /// The swings of its string.
        swings: Vec<Swing>,
        /// How it starts, see [`notes::start`].
        start: Vec<f64>,
    },
    /// The strings stopped in a piece.
    Stops(Vec<Stop>),
}

/// Strings by key, the lowest first.
type Strings = Vec<(u8, Vec<Swing>)>;

/// Distances in dB of each of [`RANGES`], by the slip they are for.
type BySlip = Vec<[f64; SLIPS.len()]>;

/// The recorded notes of a string: how fit their layer is, the swings of each
/// take and how the first starts.
type Best<'a> = (Option<usize>, BTreeMap<u8, &'a [Swing]>, &'a [f64]);

/// What is chosen by hand of how strings are made of the recordings.
struct Limits {
    /// How weak a fundamental may be, in dB.
    fundamental: f64,
    /// How far each string is moved to its neighbours, as a share.
    evened: f64,
    /// How many semitones off a string is no neighbour any more.
    neighbours: f64,
}

/// What an emphasis of 1 adds to a partial, `(note, value)`: to its level in dB, by
/// semitones above its string's pitch, and to the logarithm of its loss, by note.
pub struct Emphasis {
    pub brighter: Vec<(i32, f64)>,
    pub sooner: Vec<(i32, f64)>,
}

/// The strings of the harps, the lowest first, and how long one that is
/// stopped takes to fall to 1/e, in s.
pub struct Tuned {
    concert: Strings,
    folk: Strings,
    stopped: f64,
    /// How much plucks of one string differ.
    spread: Spread,
    emphasis: Emphasis,
    /// What was chosen by hand or by ear (`[fixed]` in the inputs).
    chosen: Vec<(String, f64)>,
    /// How far the starts of chiff's notes lie from the recordings', of the
    /// concert and the folk harp, see [`slips`]; none of the shipped values.
    slips: [BySlip; 2],
    /// What `emphasis` is taken from; none of the shipped values.
    changes: Changes,
}

/// The level in dB of partial `n` of a string `at` s after its onset, its
/// swings together as they are on average.
pub fn level(swings: &[Swing], n: u32, at: f64) -> f64 {
    let swings = swings.iter().filter(|s| s.partial == n);
    let powers = swings.map(|s| (s.size * (-s.loss * at).exp()).powi(2));
    db(powers.sum())
}

impl Fields for Tuned {
    /// The levels of the first partials against the fundamental's start.
    fn fields(&self) -> Vec<(String, f64)> {
        let mut fields = vec![
            ("stopped".to_string(), self.stopped),
            ("fades".to_string(), self.spread.losses),
        ];
        let levels = self.spread.levels.iter().zip(1..);
        fields.extend(levels.map(|(level, n)| (format!("varies.{n}"), *level)));
        let Emphasis { brighter, sooner } = &self.emphasis;
        for (name, curve) in [("brighter", brighter), ("sooner", sooner)] {
            fields.extend(curve.iter().map(|(at, v)| (format!("{name}.{at}"), *v)));
        }
        fields.extend(self.chosen.iter().cloned());
        for (name, strings) in [("concert", &self.concert), ("folk", &self.folk)] {
            for (key, swings) in strings {
                let whole = db(swings.iter().map(|s| s.size * s.size).sum());
                for n in 1..=PARTIALS {
                    for at in AT {
                        let ms = at * 1000.0;
                        let level = (level(swings, n, at) - whole).max(-60.0);
                        fields.push((format!("{name}.{key}.{n}.{ms}"), level));
                    }
                }
            }
        }
        fields
    }
}

/// A swing in whole numbers, as chiff keeps it.
pub type Whole = (u32, u16, i16, u16);

/// The first 0.8 s of the note at some Hz that chiff makes of the string on a key,
/// slipping off the finger within so many ms, if given; its loudness in LUFS and its
/// peak.
pub type Plays<'a> = &'a dyn Fn((u8, &[Whole]), f64, Option<f64>) -> (Vec<f64>, f64, f64);

/// `s` in whole numbers.
pub fn whole(s: &Swing) -> Whole {
    (
        (s.ratio * 1e5).round() as u32,
        (s.loss * 10.0).round() as u16,
        (100.0 * db(s.size * s.size)).round() as i16,
        (s.phase * 1000.0).round().rem_euclid(1000.0) as u16,
    )
}

/// The loudness in LUFS of the note on `key` that chiff makes of `swings`; and by
/// how many dB the peak of one of those up to a whole tone off keeps it below the
/// loudness of every note.
fn heard(plays: Plays, key: u8, swings: &[Swing], most_peak: f64) -> (f64, f64) {
    let swings: Vec<Whole> = swings.iter().map(whole).collect();
    let on = |key: u8, hz: f64| plays((key, &swings), hz, None);
    let over = |played: u8| {
        let (_, loudness, peak) = on(key, notes::hz_of(played));
        20.0 * peak.log10() - loudness - most_peak
    };
    let over = (key - 2..=key + 2).map(over).fold(f64::MIN, f64::max);
    (on(key, notes::hz_of(key)).1, over)
}

/// `swings` of the string on `key`, tuned until a pitch detector hears chiff's
/// note at its pitch: stiff strings sound sharp of their fundamentals.
fn tuned(plays: Plays, key: u8, swings: &mut [Swing], listening: &Listening) {
    for _ in 0..3 {
        let whole: Vec<Whole> = swings.iter().map(whole).collect();
        let (sound, _, _) = plays((key, &whole), notes::hz_of(key), None);
        let sound: Vec<f32> = sound.iter().map(|&v| v as f32).collect();
        let heard = listening.hears(&sound, 48_000, notes::hz_of(key));
        // Above F6 it hears nothing of a harp.
        if heard.gross < 0.5 {
            let off = 2f64.powf(-heard.cents / 1200.0);
            swings.iter_mut().for_each(|s| s.ratio *= off);
        }
    }
}

/// `swings` of the string on `key` as chiff takes them: tuned, the softest left
/// out, the fundamental at least `fundamental` dB against all of the note, the
/// quick ones, and if need be all but the fundamental's stronger swing, turned
/// down as far as their peak lies over `most_peak`, in dB against the loudness, and all
/// together as loud as the other strings, as chiff `plays` them. `listening` says when
/// its pitch is heard.
pub fn levelled(
    plays: Plays,
    key: u8,
    swings: &[Swing],
    fundamental: f64,
    most_peak: f64,
    listening: &Listening,
) -> Vec<Swing> {
    let most = swings.iter().map(|s| s.size).fold(0.0, f64::max);
    let least = most * 10f64.powf(-SOFTEST / 20.0);
    let mut swings: Vec<Swing> = swings.iter().filter(|s| s.size >= least).copied().collect();
    let at = |s: &Swing| (s.size * (-s.loss * AT[0]).exp()).powi(2);
    let missing = fundamental - (level(&swings, 1, AT[0]) - db(swings.iter().map(at).sum()));
    if missing > 0.0 {
        let own = swings.iter_mut().filter(|s| s.partial == 1);
        own.for_each(|s| s.size *= 10f64.powf(missing / 20.0));
    }
    let own = swings.iter().map(|s| s.size * s.size).sum::<f64>().sqrt();
    swings.iter_mut().for_each(|s| s.size /= own);
    for round in 0..100 {
        if heard(plays, key, &swings, most_peak).1 <= 0.0 {
            break;
        }
        // Where 13 dB less of the quick ones is not enough, all but the
        // fundamental's stronger swing: high strings fall quickly altogether,
        // and quicker where the fundamental's two soon cancel.
        let all = round >= 50;
        let first = swings.iter().filter(|s| s.partial == 1);
        let most = first.map(|s| s.size).fold(0.0, f64::max);
        let down = swings.iter_mut();
        let down = down.filter(|s| s.loss > QUICK || all && (s.partial > 1 || s.size < most));
        down.for_each(|s| s.size *= 0.97);
    }
    tuned(plays, key, &mut swings, listening);
    let gain = 10f64.powf((EACH - heard(plays, key, &swings, most_peak).0) / 20.0);
    swings.iter_mut().for_each(|s| s.size *= gain);
    swings
}

/// The slips compared, in ms, and the lowest keys of the ranges compared.
const SLIPS: [f64; 6] = [3.0, 6.0, 10.0, 12.0, 15.0, 25.0];
const RANGES: [u8; 6] = [28, 45, 53, 59, 65, 71];

/// How far the starts of chiff's notes on `strings` lie from those `recorded`,
/// by key: the RMS over the bands in dB, the median of each of [`RANGES`], for
/// each of [`SLIPS`].
fn slips(strings: &[(u8, Vec<Swing>)], recorded: &BTreeMap<u8, &[f64]>) -> BySlip {
    let off = |key: u8, swings: &[Swing], slip: f64| {
        let swings: Vec<Whole> = swings.iter().map(whole).collect();
        let (samples, _, _) = tuning::heard((key, &swings), notes::hz_of(key), Some(slip));
        let start = notes::start(&Audio {
            samples,
            rate: 48_000,
        });
        let off = start
            .iter()
            .zip(recorded[&key])
            .map(|(a, b)| (a - b).powi(2));
        (off.sum::<f64>() / start.len() as f64).sqrt()
    };
    let range = |r: usize| {
        let to = RANGES.get(r + 1).copied().unwrap_or(u8::MAX);
        let within = strings
            .iter()
            .filter(move |s| (RANGES[r]..to).contains(&s.0));
        SLIPS.map(|slip| {
            let off = within.clone().map(|(key, swings)| off(*key, swings, slip));
            median(&off.collect::<Vec<f64>>()).unwrap_or(f64::NAN)
        })
    };
    (0..RANGES.len()).map(range).collect()
}

impl Tuned {
    /// The strings of one harp, and how far chiff's notes on them start from the
    /// recorded ones by slip: of each key the takes plucked medium strong, else
    /// the softer or else the stronger ones, together, each string drawn to its
    /// neighbours.
    fn strings(heard: &[&Heard], of_folk: bool, limits: &Limits) -> (Strings, BySlip) {
        let mut found: BTreeMap<u8, Best> = BTreeMap::new();
        for heard in heard {
            if let Heard::Note {
                folk,
                key,
                layer,
                take,
                swings,
                start,
            } = heard
                && *folk == of_folk
            {
                let rank = [2, 1, 3].iter().position(|l| l == layer);
                let new = || (rank, BTreeMap::new(), &start[..]);
                let best = found.entry(*key).or_insert_with(new);
                if rank < best.0 {
                    *best = new();
                }
                if rank == best.0 {
                    if *take == 1 {
                        best.2 = start;
                    }
                    best.1.insert(*take, swings);
                }
            }
        }
        let own = found.iter().map(|(&key, (_, takes, _))| {
            let takes: Vec<&[Swing]> = takes.values().copied().collect();
            (key, strings::between(&takes))
        });
        let own: Vec<Pluck> = own.collect();
        let even = strings::evened(&own, limits.evened, limits.neighbours).into_iter();
        let strings = even.map(|(key, swings)| {
            (
                key,
                levelled(
                    &tuning::heard,
                    key,
                    &swings,
                    limits.fundamental,
                    MOST_PEAK,
                    &Listening::default(),
                ),
            )
        });
        let strings: Vec<_> = strings.collect();
        let starts = found.iter().map(|(&key, (_, _, start))| (key, *start));
        let slips = slips(&strings, &starts.collect());
        (strings, slips)
    }
}

/// How much the takes of each string of the folk harp differ, of equal strength:
/// the concert harp has one of each.
fn spread(heard: &[&Heard]) -> Spread {
    let mut takes: BTreeMap<(u8, u8), BTreeMap<u8, &[Swing]>> = BTreeMap::new();
    for heard in heard {
        if let Heard::Note {
            folk: true,
            key,
            layer,
            take,
            swings,
            ..
        } = heard
        {
            let of = takes.entry((*key, *layer)).or_default();
            of.insert(*take, swings);
        }
    }
    let pairs = takes.values().filter_map(|takes| {
        let mut takes = takes.values();
        Some((*takes.next()?, *takes.next()?))
    });
    strings::spread(&pairs.collect::<Vec<_>>())
}

/// How the partials of each string recorded at both strengths change from medium to
/// strong plucks, by harp, `true` the folk one, and key.
fn changes(heard: &[&Heard]) -> Changes {
    let mut found: BTreeMap<(bool, u8), [Vec<&[Swing]>; 2]> = BTreeMap::new();
    for heard in heard {
        if let Heard::Note {
            folk,
            key,
            layer,
            swings,
            ..
        } = heard
            && let Some(of) = [MEDIUM, STRONG].iter().position(|l| l == layer)
        {
            found.entry((*folk, *key)).or_default()[of].push(swings);
        }
    }
    let both = found
        .into_iter()
        .filter(|(_, of)| of.iter().all(|p| !p.is_empty()));
    let change = |((folk, key), [medium, strong]): ((bool, u8), [Vec<&[Swing]>; 2])| {
        (
            (folk, key),
            strings::changes(notes::hz_of(key), &medium, &strong),
        )
    };
    both.map(change).collect()
}

/// The semitones by which the partial of `c` lies above its string's pitch, or above
/// `from` Hz where that is higher.
fn above(c: &Change, from: f64) -> f64 {
    12.0 * (c.hz / c.own.max(from)).log2()
}

/// What strong plucks change against medium ones: the levels `times` as far as
/// recorded, above `from` Hz, the losses as recorded.
pub fn emphasis<'a>(of: impl Iterator<Item = &'a Change>, from: f64, times: f64) -> Emphasis {
    let points = of.map(|c| ((above(c, from), c.level), (note_at(c.hz), c.loss)));
    let (levels, losses): (Vec<_>, Vec<_>) = points.unzip();
    let levels = strings::medians(&levels, &ABOVE);
    let losses = strings::medians(&losses, &NOTES);
    // Against the lowest, as a note is as loud whatever its emphasis.
    let levels = levels.iter().map(|level| times * (level - levels[0]));
    Emphasis {
        brighter: ABOVE.into_iter().zip(levels).collect(),
        sooner: NOTES.into_iter().zip(losses).collect(),
    }
}

fn note_at(hz: f64) -> f64 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

/// How far strings held back, an eighth of the keys at a time, lie from what the
/// others say of them on the mean, in dB and in the logarithm of the loss: brightened
/// from each of [`FROM`] on, and, last, not changed at all.
fn held_back(changes: &Changes) -> Vec<[f64; 2]> {
    let mean = |off: Vec<[f64; 2]>| {
        let count = off.len() as f64;
        [0, 1].map(|i| off.iter().map(|o| o[i]).sum::<f64>() / count)
    };
    let mut errors = Vec::new();
    for from in FROM {
        let mut off = Vec::new();
        for part in 0..8 {
            let of = |held: bool| {
                let of = changes
                    .iter()
                    .filter(move |((_, key), _)| (key % 8 == part) == held);
                of.flat_map(|(_, changes)| changes)
            };
            let levels: Vec<_> = of(false).map(|c| (above(c, from), c.level)).collect();
            let levels = ABOVE.into_iter().zip(strings::medians(&levels, &ABOVE));
            let levels: Vec<_> = levels.collect();
            let losses = emphasis(of(false), from, 1.0).sooner;
            off.extend(of(true).map(|c| {
                [
                    (c.level - strings::at(&levels, above(c, from))).abs(),
                    (c.loss - strings::at(&losses, note_at(c.hz))).abs(),
                ]
            }));
        }
        errors.push(mean(off));
    }
    let all = changes.values().flatten();
    errors.push(mean(all.map(|c| [c.level.abs(), c.loss.abs()]).collect()));
    errors
}

impl Recipe for HarpRecipe {
    const NAME: &'static str = "harp";
    const INSTRUMENT: Option<InstrumentKind> = Some(InstrumentKind::Harp);
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "crates/chiff/src/instrument/harp/strings.rs";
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
                let Some((key, layer, take)) = notes::played(row)? else {
                    return Ok(None);
                };
                let recorded = notes::recorded(file)?;
                Ok(Some(Heard::Note {
                    folk: corpus == FOLK,
                    key,
                    layer,
                    take,
                    swings: partials::measure(&recorded, key),
                    start: notes::start(&recorded),
                }))
            }
        }
    }

    fn columns(&self) -> Vec<String> {
        [
            "key", "layer", "take", "partial", "ratio", "loss", "size_db", "phase",
        ]
        .map(String::from)
        .to_vec()
    }

    fn lines(&self, value: &Heard, _row: &Row) -> Vec<Vec<String>> {
        let Heard::Note {
            key,
            layer,
            take,
            swings,
            ..
        } = value
        else {
            return Vec::new();
        };
        let line = |s: &Swing| {
            vec![
                key.to_string(),
                layer.to_string(),
                take.to_string(),
                s.partial.to_string(),
                format!("{:.5}", s.ratio),
                format!("{:.1}", s.loss),
                format!("{:.1}", db(s.size * s.size)),
                format!("{:.3}", s.phase),
            ]
        };
        swings.iter().map(line).collect()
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

    fn fit(&self, data: &Selection<'_, Heard>, cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        let limits = Limits {
            fundamental: cx.inputs.limit("fundamental_db")?.number()?,
            evened: cx.inputs.limit("evened")?.number()?,
            neighbours: cx.inputs.limit("neighbours")?.number()?,
        };
        let heard: Vec<&Heard> = data.items().iter().map(|m| &m.value).collect();
        let stops = heard.iter().filter_map(|h| match h {
            Heard::Stops(stops) => Some(stops.iter().map(|s| s.falls / 1000.0)),
            _ => None,
        });
        let stopped = median(&stops.flatten().collect::<Vec<f64>>());
        let chosen = tuning::chosen().into_iter();
        let chosen = chosen.map(|(name, _)| {
            let value = cx.inputs.fixed(&name)?.number()?;
            Ok((name, value))
        });
        let (concert, of_concert) = Tuned::strings(&heard, false, &limits);
        let (folk, of_folk) = Tuned::strings(&heard, true, &limits);
        let changes = changes(&heard);
        let tuned = Tuned {
            concert,
            folk,
            spread: spread(&heard),
            emphasis: emphasis(
                changes.values().flatten(),
                cx.inputs.fixed("brighter_from_hz")?.number()?,
                cx.inputs.limit("strong_times")?.number()?,
            ),
            slips: [of_concert, of_folk],
            changes,
            stopped: stopped.ok_or_else(|| Error::new("no string is stopped"))?,
            chosen: chosen.collect::<Result<_>>()?,
        };
        Ok(data.fitted(tuned))
    }

    fn shipped(&self) -> Tuned {
        let strings = |kind| {
            let strings = tuning::strings(kind).into_iter();
            let string = |(key, swings): (u8, Vec<[f64; 4]>)| {
                let swing = |[ratio, loss, size, phase]: [f64; 4]| Swing {
                    partial: tuning::partial_of(ratio) as u32,
                    ratio,
                    loss,
                    size,
                    phase,
                };
                (key, swings.into_iter().map(swing).collect())
            };
            strings.map(string).collect()
        };
        Tuned {
            concert: strings(HarpKind::Concert),
            folk: strings(HarpKind::Folk),
            stopped: tuning::stopped(),
            spread: Spread {
                levels: tuning::varies().0.to_vec(),
                losses: tuning::varies().1,
            },
            emphasis: {
                let [brighter, sooner] = tuning::emphasis().map(<[_]>::to_vec);
                Emphasis { brighter, sooner }
            },
            chosen: tuning::chosen(),
            slips: Default::default(),
            changes: Default::default(),
        }
    }

    /// Each swing in whole numbers, as `synth/plucked.rs` in chiff reads them.
    fn emit(&self, tuned: &Tuned) -> String {
        let mut text = "use crate::synth::plucked::PluckedString;\n".to_string();
        let Spread { levels, losses } = &tuned.spread;
        let levels: Vec<String> = levels.iter().map(|level| format!("{level:.1}")).collect();
        let _ = writeln!(
            text,
            "\n/// How much one pluck of a string differs from another, as a standard\n\
             /// deviation: the level of each partial in dB, the last also for those above.\n\
             #[rustfmt::skip]\npub(super) const VARIES: &[f64] = &[{}];",
            levels.join(", ")
        );
        let _ = writeln!(
            text,
            "\n/// The same of the logarithm of a partial's loss.\n\
             pub(super) const FADES: f64 = {losses:.2};"
        );
        let curve = |of: &[(i32, f64)], digits: usize| {
            let points = of.iter().map(|(at, v)| format!("({at}, {v:.digits$})"));
            points.collect::<Vec<_>>().join(", ")
        };
        let Emphasis { brighter, sooner } = &tuned.emphasis;
        let _ = writeln!(
            text,
            "\n/// What an emphasis of 1 adds to a partial's level, in dB, by the semitones it lies\n\
             /// above its string's pitch, or above `BRIGHTER_FROM` where that is higher.\n\
             pub(super) const BRIGHTER: &[(i32, f64)] = &[{}];",
            curve(brighter, 1)
        );
        let _ = writeln!(
            text,
            "\n/// What it adds to the logarithm of a partial's loss, by note.\n\
             #[rustfmt::skip]\n\
             pub(super) const SOONER: &[(i32, f64)] = &[{}];",
            curve(sooner, 2)
        );
        for (name, strings) in [("CONCERT", &tuned.concert), ("FOLK", &tuned.folk)] {
            let _ = writeln!(
                text,
                "\n#[rustfmt::skip]\npub(super) const {name}: &[PluckedString] = &["
            );
            for (key, swings) in strings {
                let _ = writeln!(text, "    ({key}, &[");
                for some in swings.chunks(5) {
                    let cells = some.iter().map(|s| format!("{:?}", whole(s)));
                    let _ = writeln!(text, "        {},", cells.collect::<Vec<_>>().join(", "));
                }
                text += "    ]),\n";
            }
            text += "];\n";
        }
        text
    }

    fn report(&self, fit: &Fitted<Tuned>, _validation: &Selection<'_, Heard>) -> Result<String> {
        let mut text = "# The harps\n\n| harp | key | swings |\n|---|---|---|\n".to_string();
        let tuned = fit.value();
        for (name, strings) in [("concert", &tuned.concert), ("folk", &tuned.folk)] {
            for (key, swings) in strings {
                let _ = writeln!(text, "| {name} | {key} | {} |", swings.len());
            }
        }
        text += "\nHow far chiff's notes start from the recorded ones, in dB, by how long the\n\
                 string takes to slip off the finger:\n\n| harp | keys from |";
        SLIPS.iter().for_each(|ms| text += &format!(" {ms} ms |"));
        text += &format!("\n|---|---{}|\n", "|---".repeat(SLIPS.len()));
        for (name, slips) in ["concert", "folk"].iter().zip(&tuned.slips) {
            for (from, off) in RANGES.iter().zip(slips) {
                let _ = write!(text, "| {name} | {from} |");
                off.iter().for_each(|off| text += &format!(" {off:.1} |"));
                text.push('\n');
            }
        }
        text += &strong(tuned);
        let _ = writeln!(text, "\nStopped, to 1/e: {:.1} ms.", 1000.0 * tuned.stopped);
        Ok(text)
    }
}

/// What strong plucks change, harp by harp, and how much of it holds for strings held
/// back, as Markdown.
fn strong(tuned: &Tuned) -> String {
    let mut text = "\nWhat strong plucks change against medium ones, as recorded: dB by \
                    semitones above the string, the logarithm of the loss by note\n\n"
        .to_string();
    let from = tuned
        .chosen
        .iter()
        .find(|(name, _)| name == "brighter_from_hz");
    let from = from.map_or(FROM[0], |(_, hz)| *hz);
    for (name, folk) in [("concert", false), ("folk", true)] {
        let strings = || tuned.changes.iter().filter(move |((of, _), _)| *of == folk);
        let Emphasis { brighter, sooner } =
            emphasis(strings().flat_map(|(_, changes)| changes), from, 1.0);
        let firsts = strings().filter_map(|(_, changes)| changes.first());
        let faster = firsts.filter(|c| c.loss > 0.0).count();
        let _ = writeln!(
            text,
            "- {name}: {brighter:.1?}, {sooner:.2?}; the fundamentals of {faster} of {} \
             strings fall faster",
            strings().count()
        );
    }
    text +=
        "\nMean error on strings held back:\n\n| brighter from, Hz | dB | loss |\n|---|---|---|\n";
    let names = FROM.map(|hz| hz.to_string()).into_iter();
    let names = names.chain(["not at all".to_string()]);
    for (name, [level, loss]) in names.zip(held_back(&tuned.changes)) {
        let _ = writeln!(text, "| {name} | {level:.2} | {loss:.3} |");
    }
    text
}

/// Runs the tool from the command line: a stage of the recipe or
/// `play`.
pub fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["play", out, name, ref strokes @ ..] => {
            harp(name).and_then(|harp| play(out, &Instrument::Harp(harp), strokes))
        }
        ["play", ..] => Err(Error::new(
            "usage: tune-harp play <out.wav> <concert|folk> <keys:ms[:emphasis[:seed]]>...",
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
        "folk" => Ok(Harp::default().kind(HarpKind::Folk)),
        _ => Err(Error::new(format!("no harp {name:?}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A string whose fundamental is hardly heard and that starts with a peak is
    /// raised, softened, tuned and set as loud as the others.
    #[test]
    fn levels_a_string() {
        let swing = |partial: u32, ratio: f64, loss: f64, size: f64| Swing {
            partial,
            ratio,
            loss,
            size,
            phase: 0.0,
        };
        let recorded = [
            swing(1, 1.0, 1.0, 0.003),
            swing(2, 2.02, 2.0, 0.1),
            swing(3, 3.03, 50.0, 0.5),
            swing(4, 4.04, 2.0, 1e-5),
        ];
        let string = levelled(
            &tuning::heard,
            60,
            &recorded,
            -12.0,
            MOST_PEAK,
            &Listening::default(),
        );
        assert_eq!(string.len(), 3);
        let powers = (1..=3).map(|n| 10f64.powf(level(&string, n, AT[0]) / 10.0));
        let below = level(&string, 1, AT[0]) - db(powers.sum());
        // The others were turned down after.
        assert!((-12.5..0.0).contains(&below), "{below}");
        assert!(string[2].size / string[1].size < 10.0);
        let (loudness, over) = heard(&tuning::heard, 60, &string, MOST_PEAK);
        assert!((loudness - EACH).abs() < 0.1, "{loudness}");
        assert!(over <= 0.1, "{over}");
        let sharp = string[1].ratio / 2.0;
        assert!((0.99..1.005).contains(&sharp), "{sharp}");
    }
}
