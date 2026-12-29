//! The recipe of the organ's reeds: the harmonics of their pipes and how these
//! speak, from recordings of an organ pipe by pipe. The Krummhorn is fitted;
//! the Trumpet and the Oboe are measured to compare their tables with.

mod pipe;

use chiff::tuning::reeds as tuning;
use chiff::{
    Instrument, InstrumentKind, Micros, Note, Organ, OrganStop, Registration, Renderer, Sound,
};
use chiff_tune::inputs::Inputs;
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::play::write_wav;
use chiff_tune::provenance::{Fitted, Measured, Selection};
use chiff_tune::recipe::{Context, Corpus, Fields, Recipe};
use chiff_tune::{Error, Result, Workspace, cache};
use pipe::{GROUPS, PARTIALS, Reed};
use std::fmt::Write;
use std::path::Path;

/// The rate chiff's notes are rendered at.
const RATE: u32 = 44_100;

/// The corpora: the reeds, and the flue stops for the Principal among them.
const REEDS: &str = "pitea-reeds";
const FLUES: &str = "pitea";

/// The stop the others' levels are taken against.
const PRINCIPAL: &str = "HVPrincipal8";

/// The recorded stop the Krummhorn is.
const KRUMMHORN: &str = "POSCromorne8";

/// The recorded reeds, and the stops chiff has of them.
const STOPS: [(&str, &str, OrganStop); 3] = [
    ("Krummhorn", KRUMMHORN, OrganStop::Krummhorn8),
    ("Trumpet", "HVTrumpet8", OrganStop::Trumpet8),
    ("Oboe", "SVOboe8", OrganStop::Oboe8),
];

/// The lowest key of the levels, and how many there are.
const LOWEST: i32 = 36;
const KEYS: usize = 61;

/// The recipe of the reeds.
pub struct ReedsRecipe;

/// How a reed speaks at a MIDI note, by the groups of [`GROUPS`].
#[derive(Debug, Clone, PartialEq)]
pub struct Onset {
    note: i32,
    /// Start, rise and peak in ms, swell in dB.
    groups: [Vec<f64>; 4],
    /// The settling time in ms, the level between the harmonics in dB and the
    /// ms it falls over.
    rest: [f64; 3],
}

/// A reed as chiff has it: rows by the MIDI note its pipes sound.
#[derive(Debug, Clone, PartialEq)]
pub struct Voice {
    /// The partials in dB against the whole tone.
    harmonics: Vec<(i32, Vec<f64>)>,
    /// How loud each key is, in dB, from [`LOWEST`].
    levels: Vec<f64>,
    onset: Vec<Onset>,
    /// How much the partials flicker, in dB, by groups.
    flicker: Vec<(i32, Vec<f64>)>,
    /// The share of the partials that is noise, by bands.
    noise: Vec<(i32, Vec<f64>)>,
    /// The median of what the levels were before that was taken off them: how
    /// loud the stop is against the Principal, as recorded.
    against: f64,
    /// The recorded pipes of each of [`STOPS`], by key, for the report.
    recorded: Vec<Vec<(i32, Reed)>>,
}

impl Fields for Voice {
    fn fields(&self) -> Vec<(String, f64)> {
        let mut fields = Vec::new();
        for (kind, rows) in [
            ("harmonics", &self.harmonics),
            ("flicker", &self.flicker),
            ("noise", &self.noise),
        ] {
            for (note, values) in rows {
                for (i, &value) in values.iter().enumerate() {
                    fields.push((format!("krummhorn.{kind}.{note}.{i}"), value));
                }
            }
        }
        for (i, &level) in self.levels.iter().enumerate() {
            fields.push((format!("krummhorn.levels.{}", LOWEST + i as i32), level));
        }
        for onset in &self.onset {
            let of = |kind: &str| format!("krummhorn.{kind}.{}", onset.note);
            for (kind, values) in ["start", "rise", "peak", "swell"].iter().zip(&onset.groups) {
                for (g, &value) in values.iter().enumerate() {
                    fields.push((format!("{}.{g}", of(kind)), value));
                }
            }
            for (kind, value) in ["settle", "between", "fall"].iter().zip(onset.rest) {
                fields.push((of(kind), value));
            }
        }
        fields
    }
}

/// The key of a file, the MIDI number its name begins with.
fn key_of(path: &str) -> Result<i32> {
    let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
    let key = name.get(..3).and_then(|key| key.parse().ok());
    key.ok_or_else(|| Error::new(format!("{path}: no key in its name")))
}

fn hz_of(note: f64) -> f64 {
    440.0 * 2f64.powf((note - 69.0) / 12.0)
}

/// The pipes of the recorded stop `folder` from [`LOWEST`] on, by key.
fn pipes<'a>(data: &[&'a Measured<Reed>], folder: &str) -> Result<Vec<(i32, &'a Reed)>> {
    let mut found = Vec::new();
    for item in data {
        if item.row.path.starts_with(&format!("{folder}/")) {
            let key = key_of(&item.row.path)?;
            if (LOWEST..LOWEST + KEYS as i32).contains(&key) {
                found.push((key, &item.value));
            }
        }
    }
    if found.is_empty() {
        return Err(Error::new(format!("{folder}: no pipes")));
    }
    found.sort_by_key(|p| p.0);
    Ok(found)
}

/// What the inputs choose.
struct Choices {
    step: usize,
    reach: i32,
    rows: Vec<i32>,
    /// The gain in dB of the Principal's recordings.
    principal: f64,
    /// Partials softer than this in dB are left out.
    level: f64,
    /// How far each pipe is moved to its neighbours, as a share, and how many
    /// semitones off a pipe is none any more.
    evened: f64,
    neighbours: f64,
}

impl Choices {
    fn of(inputs: &Inputs) -> Result<Choices> {
        let rows = inputs.data("rows")?.numbers()?;
        Ok(Choices {
            step: inputs.data("step")?.number()? as usize,
            reach: inputs.data("reach")?.number()? as i32,
            rows: rows.iter().map(|&r| r as i32).collect(),
            principal: 20.0 * inputs.data("principal")?.number()?.log10(),
            level: inputs.limit("level")?.number()?,
            evened: inputs.limit("evened")?.number()?,
            neighbours: inputs.limit("neighbours")?.number()?,
        })
    }
}

/// `value` to `digits` after the point.
fn rounded(value: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    // Not -0.
    (value * scale).round() / scale + 0.0
}

/// The middle of `values`, of an even count the mean of the middle two.
fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let (low, high) = (values.len().checked_sub(1)? / 2, values.len() / 2);
    Some((values[low] + values[high]) / 2.0)
}

/// `values` by key at `key`: the median of those within reach, the key's own
/// standing out from its neighbours, the nearest counting most, by less than it did.
fn evened(values: &[(i32, f64)], key: i32, choices: &Choices) -> Option<f64> {
    let near = values
        .iter()
        .filter(|v| (v.0 - key).abs() <= choices.reach)
        .map(|v| v.1);
    let smooth = median(near.collect())?;
    let Some(own) = values.iter().find(|v| v.0 == key) else {
        return Some(smooth);
    };
    let (mut sum, mut count) = (0.0, 0.0);
    for &(other, value) in values.iter().filter(|v| v.0 != key) {
        let weight = (1.0 - f64::from((other - key).abs()) / choices.neighbours).max(0.0);
        sum += weight * value;
        count += weight;
    }
    if count == 0.0 {
        return Some(smooth);
    }
    Some(smooth + (1.0 - choices.evened) * (own.1 - sum / count))
}

/// `values` by key at `key`: the mean of the medians within reach of the keys
/// around it, the nearest counting most.
fn smoothed(values: &[(i32, f64)], key: i32, choices: &Choices) -> Option<f64> {
    let (mut sum, mut count) = (0.0, 0.0);
    for &(other, _) in values {
        let weight = (1.0 - f64::from((other - key).abs()) / choices.neighbours).max(0.0);
        let near = values
            .iter()
            .filter(|v| (v.0 - other).abs() <= choices.reach);
        sum += weight * median(near.map(|v| v.1).collect())?;
        count += weight;
    }
    (count > 0.0).then(|| sum / count)
}

/// The voice of the recorded reed `on`, its levels against those of `principal`.
fn voice(on: &[(i32, &Reed)], principal: &[(i32, &Reed)], choices: &Choices) -> Result<Voice> {
    let nothing = |what: &str, key: i32| Error::new(format!("no {what} near {key}"));
    let keys = LOWEST..LOWEST + KEYS as i32;
    let mut harmonics = Vec::new();
    for key in keys.clone() {
        let level = |n: usize| {
            // A partial over the top of what is measured there is none.
            let all = on.iter().filter(|p| (n + 1) as f64 * p.1.hz < 15_000.0);
            let all: Vec<_> = all
                .map(|p| {
                    (
                        p.0,
                        p.1.levels[n].unwrap_or(choices.level).max(choices.level),
                    )
                })
                .collect();
            let level = evened(&all, key, choices).unwrap_or(choices.level);
            rounded(level.max(choices.level), 1)
        };
        harmonics.push((key, (0..PARTIALS).map(level).collect()));
    }
    // The Principal's partials are in dB against its first, which plays at 0.
    let loud: Vec<(i32, f64)> = on
        .iter()
        .filter_map(|(key, reed)| {
            let other = principal.iter().find(|p| p.0 == *key)?.1;
            let first = other.levels[0]?;
            Some((
                *key,
                reed.level_db - (other.level_db + choices.principal) - first,
            ))
        })
        .collect();
    let levels: Vec<f64> = keys
        .clone()
        .map(|key| smoothed(&loud, key, choices).ok_or_else(|| nothing("level", key)))
        .collect::<Result<_>>()?;
    let against = median(levels.clone()).unwrap_or_default();

    // The median of the pipes near a key, of those that have it.
    let middle = |key: i32, reach: i32, of: &dyn Fn(&Reed) -> Option<f64>| {
        let near = on.iter().filter(|p| (p.0 - key).abs() <= reach);
        median(near.filter_map(|p| of(p.1)).collect())
    };
    let mut onset = Vec::new();
    for key in keys.step_by(choices.step) {
        type Of = fn(&Reed) -> &Vec<Option<f64>>;
        let of: [(Of, i32); 4] = [
            (|r| &r.start_ms, 0),
            (|r| &r.rise_ms, 0),
            (|r| &r.peak_ms, 0),
            (|r| &r.swell_db, 1),
        ];
        let groups = of.map(|(of, digits)| {
            let mut row: Vec<f64> = Vec::new();
            for g in 0..GROUPS.len() {
                // A group never heard speaks as the one below it.
                let value = middle(key, choices.reach, &|r| of(r)[g]);
                let value = value.or(row.last().copied()).unwrap_or_default();
                row.push(rounded(value, digits));
            }
            row
        });
        let one = |of: &dyn Fn(&Reed) -> f64, digits| {
            let value = middle(key, choices.reach, &|r| Some(of(r)));
            Ok::<f64, Error>(rounded(value.ok_or_else(|| nothing("onset", key))?, digits))
        };
        onset.push(Onset {
            note: key,
            groups,
            rest: [
                one(&|r| r.settle_ms, 0)?,
                one(&|r| r.between_db, 1)?,
                one(&|r| r.fall_ms, 0)?,
            ],
        });
    }
    let rows = |of: fn(&Reed) -> &Vec<Option<f64>>, digits: i32| {
        let row = |&key: &i32| {
            let mut row: Vec<f64> = Vec::new();
            for i in 0..of(on[0].1).len() {
                let value = middle(key, 2 * choices.reach, &|r| of(r)[i]);
                let value = value.or(row.last().copied()).unwrap_or_default();
                row.push(rounded(value, digits));
            }
            (key, row)
        };
        choices.rows.iter().map(row).collect::<Vec<_>>()
    };
    Ok(Voice {
        harmonics,
        levels: levels.iter().map(|l| rounded(l - against, 1)).collect(),
        onset,
        flicker: rows(|r| &r.flicker_db, 2),
        noise: rows(|r| &r.noise, 4),
        against,
        recorded: Vec::new(),
    })
}

fn shipped(stop: OrganStop) -> Voice {
    let rows = tuning::reed(&chiff_organ::STOPS, stop).expect("a reed");
    // The partials left out in chiff.
    let whole = |(note, mut row): (i32, Vec<f64>)| {
        row.resize(PARTIALS, -60.0);
        (note, row)
    };
    let onset = |(note, groups, rest)| Onset { note, groups, rest };
    Voice {
        harmonics: rows.harmonics.into_iter().map(whole).collect(),
        levels: rows.levels,
        onset: rows.onset.into_iter().map(onset).collect(),
        flicker: rows.flicker,
        noise: rows.noise,
        against: 0.0,
        recorded: Vec::new(),
    }
}

/// What the report compares, the median over the pipes of how far apart two are,
/// or of how large it is.
type Compared = (&'static str, fn(&Reed) -> Vec<Option<f64>>);

const COMPARED: [Compared; 10] = [
    ("partials 1 to 8, dB", |r| r.levels[..8].to_vec()),
    ("partials 9 to 24, dB", |r| r.levels[8..24].to_vec()),
    ("start of partials 2, 3–4, 5–8, 9 on, ms", |r| {
        r.start_ms[1..].to_vec()
    }),
    ("rise, ms", |r| r.rise_ms.clone()),
    ("peak, ms", |r| r.peak_ms.clone()),
    ("swell, dB", |r| r.swell_db.clone()),
    ("settled, ms", |r| vec![Some(r.settle_ms)]),
    ("between the harmonics, dB", |r| vec![Some(r.between_db)]),
    ("its fall, ms", |r| vec![Some(r.fall_ms)]),
    ("flicker, dB", |r| r.flicker_db.clone()),
];

/// chiff's note of `stop` alone on `key`, 2.5 s long.
fn played(renderer: &mut Renderer, stop: OrganStop, key: i32, length: Micros) -> Result<Vec<f32>> {
    let organ = Organ::default().registration(Registration::new(&[stop]));
    let note = Note::new(Instrument::Organ(organ), hz_of(f64::from(key)), length);
    let sound = renderer.render(&Sound::Note(note));
    Ok(sound.map_err(|e| Error::new(e.to_string()))?.samples)
}

fn renderer() -> Result<Renderer> {
    let renderer = Renderer::new(RATE).map_err(|e| Error::new(e.to_string()))?;
    Ok(renderer.with_data(chiff_organ::data()))
}

impl Recipe for ReedsRecipe {
    const NAME: &'static str = "reeds";
    const INSTRUMENT: Option<InstrumentKind> = Some(InstrumentKind::Organ);
    const CREDITS: &'static str = "crates/chiff-organ/CREDITS.md";
    const OUTPUT: &'static str = "crates/chiff-organ/data/reeds.rs";
    type Measured = Reed;
    type Tuned = Voice;

    fn corpora(&self) -> Vec<&'static str> {
        vec![REEDS, FLUES]
    }

    fn needs(&self, corpus: &str, row: &Row) -> bool {
        corpus == REEDS || row.path.starts_with(PRINCIPAL)
    }

    fn measure(&self, file: &Path, row: &Row, _: &Corpus<'_>) -> Result<Option<Reed>> {
        let key = key_of(&row.path)?;
        let channels = Audio::read_channels(file)?;
        let reed = pipe::measure(&channels, hz_of(f64::from(key)));
        let named = |e| Error::new(format!("{}: {e}", row.path));
        reed.map(Some).map_err(named)
    }

    fn fit(&self, data: &Selection<'_, Reed>, cx: &Context<'_>) -> Result<Fitted<Voice>> {
        let choices = Choices::of(cx.inputs)?;
        let on = pipes(data.items(), KRUMMHORN)?;
        let principal = pipes(data.items(), PRINCIPAL)?;
        let mut voice = voice(&on, &principal, &choices)?;
        for (_, folder, _) in STOPS {
            let pipes = pipes(data.items(), folder)?;
            let every = pipes.iter().step_by(choices.step);
            voice
                .recorded
                .push(every.map(|p| (p.0, p.1.clone())).collect());
        }
        Ok(data.fitted(voice))
    }

    fn shipped(&self) -> Voice {
        shipped(OrganStop::Krummhorn8)
    }

    fn emit(&self, voice: &Voice) -> String {
        let list = |values: &[f64]| {
            let values: Vec<String> = values.iter().map(|v| format!("{v:?}")).collect();
            values.join(", ")
        };
        let rows = |rows: &[(i32, Vec<f64>)]| -> String {
            let row = |(note, values): &(i32, Vec<f64>)| {
                format!("        ({note}, &[{}]),\n", list(values))
            };
            rows.iter().map(row).collect()
        };
        // Without the silent partials at a row's end.
        let last = |row: &[f64]| row.iter().rposition(|&db| db > -60.0).unwrap_or(0);
        let harmonics: Vec<_> = voice
            .harmonics
            .iter()
            .map(|(note, row)| (*note, row[..=last(row)].to_vec()))
            .collect();
        let onset: String = voice
            .onset
            .iter()
            .map(|onset| {
                let groups: Vec<String> = onset
                    .groups
                    .iter()
                    .map(|g| format!("&[{}]", list(g)))
                    .collect();
                format!(
                    "        ReedOnsetRow::new({}, {}, {}),\n",
                    onset.note,
                    groups.join(", "),
                    list(&onset.rest)
                )
            })
            .collect();
        format!(
            "// Licence of these values: CC BY-SA 4.0 (LICENSE-CC-BY-SA-4.0).
//
// By the MIDI note its pipes sound: its partials in dB against the whole tone,
// those left out silent; its level in dB on each key from {LOWEST}; how it
// speaks, by the groups of partials 1, 2, 3 to 4, 5 to 8 and 9 on: start, rise and
// peak in ms, swell in dB, then the ms until it settles, the dB between its
// harmonics and the ms these fall over; its flicker in dB; its share of noise.

use chiff::organ_data::{{ReedOnsetRow, ReedVoice}};

/// The Krummhorn 8′.
#[rustfmt::skip]
pub(crate) const KRUMMHORN: ReedVoice = ReedVoice::new(
    &[
{}    ],
    &[{}],
    &[
{onset}    ],
    &[
{}    ],
    &[
{}    ],
);
",
            rows(&harmonics),
            list(&voice.levels),
            rows(&voice.flicker),
            rows(&voice.noise),
        )
    }

    fn report(&self, fit: &Fitted<Voice>, _: &Selection<'_, Reed>) -> Result<String> {
        let mut text = format!(
            "The Krummhorn is recorded {:+.1} dB against the Principal's first partial, by the median of the keys.\n\n\
             # chiff's notes and the recorded pipes, measured alike\n\n\
             The median recorded / of chiff / of how far apart they are on a key.\n",
            fit.value().against
        );
        let mut renderer = renderer()?;
        let mut columns = Vec::new();
        for ((name, _, stop), pipes) in STOPS.iter().zip(&fit.value().recorded) {
            let mut pairs = Vec::new();
            for (key, recorded) in pipes {
                let samples = played(&mut renderer, *stop, *key, Micros(2_500_000))?;
                // As the recordings do, it begins after some silence.
                let mut late = vec![0.0; RATE as usize / 5];
                late.extend(samples.iter().map(|&s| f64::from(s)));
                let audio = Audio {
                    samples: late,
                    rate: RATE,
                };
                pairs.push((recorded, pipe::measure(&[audio], hz_of(f64::from(*key)))?));
            }
            columns.push((name, pairs));
        }
        let _ = write!(text, "\n|");
        for (name, _) in &columns {
            let _ = write!(text, " | {name}");
        }
        let _ = writeln!(text, " |\n|---|---|---|---|");
        for (what, of) in COMPARED {
            let _ = write!(text, "| {what}");
            for (_, pairs) in &columns {
                let (mut recorded, mut own, mut off) = (vec![], vec![], vec![]);
                for (a, b) in pairs {
                    for (a, b) in of(a).into_iter().zip(of(b)) {
                        if let Some((a, b)) = a.zip(b) {
                            recorded.push(a);
                            own.push(b);
                            off.push((a - b).abs());
                        }
                    }
                }
                let middle = |all: Vec<f64>| median(all).unwrap_or(f64::NAN);
                let _ = write!(
                    text,
                    " | {:.1} / {:.1} / {:.1}",
                    middle(recorded),
                    middle(own),
                    middle(off)
                );
            }
            let _ = writeln!(text, " |");
        }
        Ok(text)
    }
}

/// Writes into `to` `krummhorn-recorded.wav`, pipes of Piteå's as recorded, and
/// `krummhorn-chiff.wav`, chiff's on the same keys, for `chiff-tune compare`.
pub fn listen(ws: &Workspace, to: &Path) -> Result<String> {
    std::fs::create_dir_all(to).map_err(|e| Error::new(format!("{}: {e}", to.display())))?;
    let manifest = ws.manifest(REEDS)?;
    let mut renderer = renderer()?;
    let second = RATE as usize;
    let (mut recorded, mut own) = (Vec::new(), Vec::new());
    for key in [36, 48, 60, 72, 84] {
        let start = format!("{KRUMMHORN}/{key:03}");
        let row = manifest.rows.iter().find(|r| r.path.starts_with(&start));
        let row = row.ok_or_else(|| Error::new(format!("{KRUMMHORN}: no key {key}")))?;
        cache::verify(&ws.cache, &manifest, [row])?;
        let channels = Audio::read_channels(&ws.cache.file(REEDS, row))?;
        let note = played(&mut renderer, OrganStop::Krummhorn8, key, Micros(1_500_000))?;
        let count = channels.len() as f64;
        let mixed = |i: usize| {
            let sum: f64 = channels.iter().filter_map(|c| c.samples.get(i)).sum();
            (sum / count) as f32
        };
        let mut take: Vec<f32> = (0..3 * second / 2).map(mixed).collect();
        // As loud as chiff's, and let go as shortly.
        let rms = |x: &[f32]| {
            let part = &x[second / 2..5 * second / 4];
            part.iter()
                .map(|v| f64::from(*v).powi(2))
                .sum::<f64>()
                .sqrt()
        };
        let gain = (rms(&note) / rms(&take)) as f32;
        let (length, fade) = (take.len(), second / 20);
        for (i, value) in take.iter_mut().enumerate() {
            *value *= gain * ((length - i) as f32 / fade as f32).min(1.0);
        }
        for (samples, sound) in [(&mut recorded, take), (&mut own, note)] {
            samples.extend(&sound);
            samples.resize(samples.len().next_multiple_of(2 * second), 0.0);
        }
    }
    let mut written = Vec::new();
    for (what, samples) in [("recorded", recorded), ("chiff", own)] {
        let path = to.join(format!("krummhorn-{what}.wav"));
        write_wav(&path, RATE, &samples)?;
        written.push(path.display().to_string());
    }
    Ok(written.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_pipes_key() {
        assert_eq!(key_of("POSCromorne8/067-G.wav").unwrap(), 67);
        assert!(key_of("POSCromorne8/G.wav").is_err());
    }

    /// The level chosen in the inputs is the one the organ has.
    #[test]
    fn has_the_level_of_its_rank() {
        let inputs = Inputs::parse(include_str!("../inputs.toml")).unwrap();
        let ranks = include_str!("../../../crates/chiff-organ/data/ranks.tsv");
        let chosen = inputs.data("rank_level_krummhorn").unwrap();
        let row = ranks.lines().find_map(|l| l.strip_prefix("krummhorn_8"));
        let level: f64 = row.unwrap().trim().parse().unwrap();
        assert_eq!(chosen.number().unwrap(), level);
    }
}
