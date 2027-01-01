//! The recipe of the piano's half pedal: how the strings fall once their key is up,
//! their dampers only brushing them.

mod listen;
mod measure;

pub use listen::listen;

use chiff::{InstrumentKind, Micros};
use chiff_midi::MidiFile;
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::median;
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{Context, Corpus, Fields, Recipe};
use chiff_tune::{Error, Result};
use measure::{Fall, Strike, TIMES, falls};
use std::path::Path;

/// A Yamaha Disklavier playing single notes with its pedal at three depths.
const CORPUS: &str = "liang-pedal";
const SCORE: &str = "isolated-note_pedal.mid";

/// The keys fitted at, each the middle of the keys within four semitones.
const KNOTS: [u8; 5] = [32, 44, 56, 68, 80];
const REACH: u8 = 4;

/// The slow part falls at least at this share of the fast one's rate: in the bass the
/// second recorded after the key does not tell them apart, and without it the fit would
/// leave a rest that rings for ever. A choice.
const SLOWEST: f64 = 0.25;

/// The finest step the fit takes, in octaves of a value.
const FINEST: f64 = 1e-4;

/// The recipe.
pub struct PedalRecipe;

/// How the strings around a key fall: most of their swing by `fast` per s, the share
/// `rest` of it by `slow`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Brushed {
    fast: f64,
    slow: f64,
    rest: f64,
}

/// What the recipe tunes, field by field.
pub struct Tuned(Vec<(String, f64)>);

impl Fields for Tuned {
    fn fields(&self) -> Vec<(String, f64)> {
        self.0.clone()
    }
}

/// One strike of the score.
struct Played {
    key: u8,
    velocity: u8,
    start: f64,
    end: f64,
    /// How far down the pedal is as the key comes up, in per cent.
    depth: u8,
    /// How long before the key the pedal went there, in ms.
    ahead: i64,
}

fn seconds(time: Micros) -> f64 {
    time.0 as f64 / 1e6
}

fn score(path: &Path) -> Result<Vec<Played>> {
    let wrong = |e: String| Error::new(format!("{}: {e}", path.display()));
    let bytes = std::fs::read(path).map_err(|e| wrong(e.to_string()))?;
    let file: MidiFile = chiff_midi::read(&bytes).map_err(|e| wrong(e.to_string()))?;
    let part = (file.parts.first()).ok_or_else(|| wrong("no notes".into()))?;
    let played = part.notes.iter().filter_map(|note| {
        let end = Micros(note.start.0 + note.length.0);
        let (since, pedal) = part.pedal.iter().take_while(|mark| mark.0 < end).last()?;
        Some(Played {
            key: note.key,
            velocity: note.velocity,
            start: seconds(note.start),
            end: seconds(end),
            depth: pedal.depth(),
            ahead: (note.start.0 - since.0) / 1000,
        })
    });
    Ok(played.collect())
}

/// How many s later than in the score the recording has its notes: where it grows
/// louder the most at their starts.
fn late(audio: &Audio, score: &[Played]) -> f64 {
    let count = audio.rate as usize / 100;
    let step = count as f64 / f64::from(audio.rate);
    let peaks = audio.samples.chunks(count).map(|samples| {
        let peak = samples.iter().fold(1e-4, |m: f64, v| m.max(v.abs()));
        peak.ln()
    });
    let peaks: Vec<f64> = peaks.collect();
    let rises = |late: i32| -> f64 {
        let at = |note: &Played| (note.start / step).round() as i32 + late;
        let rise = |i: i32| {
            let i = usize::try_from(i).ok()?;
            Some(peaks.get(i + 1)? - peaks.get(i.checked_sub(1)?)?)
        };
        score.iter().filter_map(|note| rise(at(note))).sum()
    };
    let best = (-300..800).max_by(|&a, &b| rises(a).total_cmp(&rises(b)));
    f64::from(best.unwrap_or(0)) * step
}

/// The strike `note`, as `audio` has it `late` s after the score.
fn strike<'a>(audio: &'a Audio, late: f64, note: &Played) -> Strike<'a> {
    let rate = f64::from(audio.rate);
    let sample = |time: f64| ((time * rate) as usize).min(audio.samples.len());
    let (from, to) = (note.start + late, note.end + late + 1.0);
    Strike {
        samples: &audio.samples[sample(from)..sample(to)],
        rate,
        let_go: note.end - note.start,
    }
}

/// How much more strings `seconds` after their key is let go have fallen, in dB.
fn fallen(brushed: Brushed, seconds: f64) -> f64 {
    let Brushed { fast, slow, rest } = brushed;
    let left = (1.0 - rest) * (-fast * seconds).exp() + rest * (-slow * seconds).exp();
    20.0 * left.log10()
}

/// The middle fall at `depth` around `key`, in dB at [`TIMES`].
fn typical(all: &[&Fall], key: u8, depth: u8) -> Option<Vec<f64>> {
    let near = |fall: &&&Fall| fall.depth == depth && fall.key.abs_diff(key) <= REACH;
    let near: Vec<&Fall> = all.iter().filter(near).copied().collect();
    (0..TIMES.len())
        .map(|i| median(&near.iter().map(|fall| fall.db[i]).collect::<Vec<_>>()))
        .collect()
}

/// What falls the nearest to `db` at [`TIMES`].
fn brushed(db: &[f64]) -> Brushed {
    let off = |[fast, slow, rest]: [f64; 3]| -> f64 {
        let brushed = Brushed { fast, slow, rest };
        // A window of 60 ms from each time on, heard at its middle.
        let off = TIMES.iter().zip(db).map(|(time, db)| {
            let off = fallen(brushed, time + 0.03) - db;
            off * off
        });
        off.sum()
    };
    let mut best = [8.0, 4.0, 0.3];
    let mut octaves: f64 = 1.0;
    // Ever finer steps, each until it no longer helps.
    while octaves > FINEST {
        let step = octaves.exp2();
        let around = best;
        for a in -2..=2 {
            for b in -2..=2 {
                for c in -2..=2 {
                    let mut tried = around;
                    for (value, by) in tried.iter_mut().zip([a, b, c]) {
                        *value *= step.powi(by);
                    }
                    tried[2] = tried[2].min(0.95);
                    tried[1] = tried[1].clamp(SLOWEST * tried[0], tried[0]);
                    if off(tried) < off(best) {
                        best = tried;
                    }
                }
            }
        }
        if best == around {
            octaves *= 0.5;
        }
    }
    let [fast, slow, rest] = best;
    Brushed { fast, slow, rest }
}

/// The middle falls around each knot at each depth there is.
fn table(all: &[&Fall]) -> String {
    let mut table = "pedal\tkey".to_string();
    TIMES.iter().for_each(|time| table += &format!("\t{time}"));
    let mut depths: Vec<u8> = all.iter().map(|fall| fall.depth).collect();
    depths.sort();
    depths.dedup();
    for depth in depths {
        for key in KNOTS {
            let Some(db) = typical(all, key, depth) else {
                continue;
            };
            table += &format!("\n{depth} %\t{key}");
            db.iter()
                .for_each(|db| table += &format!("\t{:.0}", db + 0.0));
        }
    }
    table + "\n"
}

fn together(measured: &[&Vec<Fall>]) -> String {
    table(&measured.iter().copied().flatten().collect::<Vec<_>>())
}

impl Recipe for PedalRecipe {
    const NAME: &'static str = "piano-pedal";
    const INSTRUMENT: Option<InstrumentKind> = Some(InstrumentKind::Piano);
    const CREDITS: &'static str = "CREDITS.md";
    const OUTPUT: &'static str = "tuning/piano-pedal/halfway.tsv";
    type Measured = Vec<Fall>;
    type Tuned = Tuned;

    fn corpora(&self) -> Vec<&'static str> {
        vec![CORPUS]
    }

    fn measure(&self, file: &Path, row: &Row, corpus: &Corpus<'_>) -> Result<Option<Vec<Fall>>> {
        if row.path == SCORE {
            return Ok(None);
        }
        let score = score(&corpus.file(SCORE)?)?;
        let audio = Audio::read_aiff(file)?.halved_to(22_050);
        let late = late(&audio, &score);
        let mut all = Vec::new();
        for note in score.iter().filter(|note| !matches!(note.depth, 0 | 100)) {
            let alike = |other: &&Played| {
                let Played {
                    key,
                    velocity,
                    ahead,
                    ..
                } = other;
                other.depth == 100
                    && (*key, *velocity, *ahead) == (note.key, note.velocity, note.ahead)
            };
            let Some(down) = score.iter().find(alike) else {
                continue;
            };
            let [partly, down] = [note, down].map(|note| strike(&audio, late, note));
            all.extend(falls(note.key, note.depth, &partly, &down));
        }
        Ok(Some(all))
    }

    fn columns(&self) -> Vec<String> {
        let times = TIMES.iter().map(|time| format!("db_{time}"));
        let of = ["key", "depth", "partial"].map(String::from);
        of.into_iter().chain(times).collect()
    }

    fn lines(&self, measured: &Vec<Fall>, _row: &Row) -> Vec<Vec<String>> {
        let line = |fall: &Fall| {
            let of = [
                fall.key.to_string(),
                fall.depth.to_string(),
                fall.partial.to_string(),
            ];
            let db = fall.db.iter().map(|db| format!("{db:.1}"));
            of.into_iter().chain(db).collect()
        };
        measured.iter().map(line).collect()
    }

    fn summary(&self, measured: &[&Vec<Fall>]) -> String {
        let partials: usize = measured.iter().map(|falls| falls.len()).sum();
        format!("{partials} partials\n{}", together(measured))
    }

    fn fit(&self, data: &Selection<'_, Vec<Fall>>, _cx: &Context<'_>) -> Result<Fitted<Tuned>> {
        let all: Vec<&Fall> = data.items().iter().flat_map(|item| &item.value).collect();
        let (mut fast, mut slow, mut rest) = (Vec::new(), Vec::new(), Vec::new());
        for key in KNOTS {
            let db = typical(&all, key, 50);
            let fit = brushed(&db.ok_or_else(|| Error::new(format!("no notes around {key}")))?);
            let rounded = |v: f64, to: f64| (v * to).round() / to;
            fast.push((format!("fast.{key}"), rounded(fit.fast, 10.0)));
            slow.push((format!("slow.{key}"), rounded(fit.slow, 100.0)));
            rest.push((format!("rest.{key}"), rounded(fit.rest, 100.0)));
        }
        Ok(data.fitted(Tuned([fast, slow, rest].concat())))
    }

    fn shipped(&self) -> Tuned {
        Tuned(chiff::tuning::piano::halfway())
    }

    fn emit(&self, tuned: &Tuned) -> String {
        let lines = tuned.0.iter().map(|(f, v)| format!("{f}\t{v}\n"));
        std::iter::once("field\tvalue\n".to_string())
            .chain(lines)
            .collect()
    }

    fn report(
        &self,
        fit: &Fitted<Tuned>,
        _validation: &Selection<'_, Vec<Fall>>,
    ) -> Result<String> {
        Ok(format!(
            "# The piano's half pedal\n\n```\n{}```\n\nchiff's own notes, measured as the \
             recordings are:\n\n```\n{}```\n",
            self.emit(fit.value()),
            together(&[&listen::own()?])
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_falls_in_two_parts() {
        let made = Brushed {
            fast: 12.0,
            slow: 4.0,
            rest: 0.2,
        };
        let db: Vec<f64> = TIMES.iter().map(|t| fallen(made, t + 0.03)).collect();
        let found = brushed(&db);
        for (got, want) in [
            (found.fast, made.fast),
            (found.slow, made.slow),
            (found.rest, made.rest),
        ] {
            assert!((got / want - 1.0).abs() < 0.05, "{found:?}");
        }
    }
}
