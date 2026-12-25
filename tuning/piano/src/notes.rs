//! Notes held, with the pedal up and down, softly to loudly: how loud and
//! how fast to fall their partials are, by register and band.

use chiff::{Instrument, Micros, Note, Piano, PianoPedal, Renderer, Sound};
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::median;
use chiff_tune::measure::plucked::{self, Fall, Plucked};
use chiff_tune::measure::strike::{self, Strike};
use chiff_tune::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::knock::{self, REGIONS};

/// The rate notes are measured at, about.
const RATE: u32 = 44_100;

/// chiff's own notes: how long they are held, and their rate.
pub const LENGTH: Micros = Micros(8_000_000);
pub const OWN_RATE: u32 = 48_000;

/// The keys of the notes counted as low, middle and high.
pub(crate) const REGISTERS: [(&str, u8, u8); 3] =
    [("low", 21, 44), ("mid", 45, 68), ("high", 69, 96)];

/// The bands partials are gathered in, by their middle in Hz, an octave
/// wide each.
pub(crate) const BANDS: [f64; 7] = [87.5, 175.0, 350.0, 700.0, 1400.0, 2800.0, 5600.0];

/// The time of the levels compared, 0.1 s after the strike, and of the
/// strings ringing along, 0.5 s.
pub const AT: usize = 2;
const LATER: usize = 5;

/// Pianos and which of the layers of each are taken as chiff's emphasis −1,
/// 0 and 1.
pub type Layers = [(&'static str, [u8; 3])];

/// Those of the grands.
pub(crate) const GRANDS: &Layers = &[
    ("iowa", [1, 2, 3]),
    ("steinway", [2, 3, 4]),
    ("kawai", [1, 2, 3]),
    ("yamaha", [1, 8, 16]),
];

/// Those of chiff's own notes.
pub const CHIFF: &Layers = &[("chiff", [1, 2, 3])];

/// A note held.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Held {
    pub note: Plucked,
    /// Whether the pedal was down.
    pub pedal: bool,
    /// See [`knock::measure`]; none with the pedal down.
    pub knock: Option<Vec<Option<f64>>>,
    pub strike: Strike,
}

impl Held {
    fn of(channels: &[Audio], note: Plucked, pedal: bool, strike: Strike) -> Held {
        let knock = (!pedal).then(|| knock::measure(channels, &note)).flatten();
        Held {
            note,
            pedal,
            knock,
            strike,
        }
    }
}

pub(crate) fn hz_of(key: u8) -> f64 {
    440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0)
}

/// The note in `file`, noted `note` or `held` with the pedal up, `pedal`
/// with it down, and `<key> v<layer>`; None of other files.
pub fn of_row(file: &Path, row: &Row) -> Result<Option<Held>> {
    let pedal = match row.note.split(' ').next() {
        Some("note" | "held") => false,
        Some("pedal") => true,
        _ => return Ok(None),
    };
    let wrong = || Error::new(format!("{}: note {:?}", row.path, row.note));
    let mut words = row.note.split(' ').skip(1);
    let key: u8 = words
        .next()
        .and_then(|k| k.parse().ok())
        .ok_or_else(wrong)?;
    let Some(layer) = words.next().and_then(|v| v.strip_prefix('v')) else {
        return Ok(None);
    };
    let layer = layer.parse().map_err(|_| wrong())?;
    let hz = hz_of(key);
    let channels = Audio::read_channels(file)?;
    let strike = strike::measure(&channels, hz);
    let channels: Vec<Audio> = channels.into_iter().map(|c| c.halved_to(RATE)).collect();
    let mut note = plucked::measure_stiff(&channels, hz, crate::stiffness(hz))?;
    (note.key, note.layer) = (key, layer);
    Ok(Some(Held::of(&channels, note, pedal, strike)))
}

/// The note of chiff's `piano` on `key`, measured as a recording.
fn of_chiff(piano: &Piano, key: u8, emphasis: i8, pedal: bool) -> Result<Held> {
    let piano = piano.clone().pedal(match pedal {
        true => PianoPedal::Down,
        false => PianoPedal::Up,
    });
    let note = Note::new(Instrument::Piano(piano), hz_of(key), LENGTH);
    let note = note.emphasis(f64::from(emphasis));
    let sound = Renderer::new(OWN_RATE)
        .and_then(|mut r| r.render(&Sound::Note(note)))
        .map_err(|e| Error::new(e.to_string()))?;
    let samples = sound.samples.iter().map(|&v| f64::from(v)).collect();
    let audio = Audio {
        samples,
        rate: sound.sample_rate,
    };
    let strike = strike::measure(std::slice::from_ref(&audio), hz_of(key));
    let audio = audio.halved_to(RATE);
    let mut note = measured(&audio, key)?;
    note.layer = (emphasis + 2) as u8;
    Ok(Held::of(&[audio], note, pedal, strike))
}

/// What chiff rendered as `samples`.
pub fn own_audio(samples: &[f32], rate: u32) -> Audio {
    let samples = samples.iter().map(|&v| f64::from(v)).collect();
    Audio { samples, rate }.halved_to(RATE)
}

/// chiff's note on `key` in `audio`.
pub fn measured(audio: &Audio, key: u8) -> Result<Plucked> {
    let hz = hz_of(key);
    let mut note = plucked::measure_stiff(std::slice::from_ref(audio), hz, crate::stiffness(hz))?;
    note.key = key;
    Ok(note)
}

/// The notes of chiff's `piano` every 3 semitones, at the emphases and with
/// the pedal.
pub fn all_of_chiff(piano: &Piano) -> Result<Vec<Held>> {
    let ways = [(-1, false), (0, false), (1, false), (0, true)];
    std::thread::scope(|scope| {
        let of = |(emphasis, pedal)| {
            let keys = (21..=96).step_by(3);
            scope.spawn(move || -> Result<Vec<Held>> {
                keys.map(|key| of_chiff(piano, key, emphasis, pedal))
                    .collect()
            })
        };
        let mut notes = Vec::new();
        for played in ways.map(of) {
            notes.extend(played.join().expect("measuring does not panic")?);
        }
        Ok(notes)
    })
}

pub(crate) fn power(db: f64) -> f64 {
    10f64.powf(db / 10.0)
}

pub(crate) fn decibels(power: f64) -> f64 {
    10.0 * power.max(1e-30).log10()
}

/// The level of all partials of `note` together at [`AT`], in dB.
pub fn whole(note: &Plucked) -> f64 {
    decibels(
        note.partials
            .iter()
            .filter_map(|p| p.levels[AT])
            .map(power)
            .sum(),
    )
}

/// The fields of one piano's `notes`: the levels of its partials against the
/// whole note's and their losses, how the levels change from emphasis 0 to
/// 1 and to −1, how the pedal changes the first two partials' losses, what
/// sounds between the partials with it down, and the knock and how it changes;
/// NaN where not recorded.
fn of_piano(notes: &[&Held], [gentle, plain, strong]: [u8; 3]) -> Vec<(String, f64)> {
    let mut fields = Vec::new();
    let value = |values: &[f64]| median(values).unwrap_or(f64::NAN);
    for (register, low, high) in REGISTERS {
        let of = |layer: u8, down: bool| {
            notes.iter().filter(move |Held { note, pedal, .. }| {
                note.layer == layer && *pedal == down && (low..=high).contains(&note.key)
            })
        };
        let within = |hz: f64, middle: f64| (hz / middle).log2().abs() <= 0.5;
        let levels = |layer: u8, middle: f64| {
            let levels = of(layer, false).flat_map(|Held { note, .. }| {
                let whole = whole(note);
                let near = note.partials.iter().filter(move |p| within(p.hz, middle));
                near.filter_map(move |p| p.level(AT).map(|level| level - whole))
            });
            value(&levels.collect::<Vec<_>>())
        };
        for middle in BANDS {
            let mut add = |name: &str, value: f64| {
                fields.push((format!("{name}.{register}.{middle}"), value));
            };
            let level = levels(plain, middle);
            add("level_db", level);
            add("strong_db", levels(strong, middle) - level);
            add("gentle_db", levels(gentle, middle) - level);
            let partials = of(plain, false).flat_map(|held| &held.note.partials);
            let near = partials.filter(|p| within(p.hz, middle));
            let losses = near.filter_map(|p| p.fall.as_ref().map(Fall::loss));
            add("loss", value(&losses.collect::<Vec<_>>()));
        }
        let first = |down: bool| {
            let partials = of(plain, down).flat_map(|held| held.note.partials.iter().take(2));
            let losses = partials.filter_map(|p| p.fall.as_ref().map(Fall::loss));
            value(&losses.collect::<Vec<_>>())
        };
        fields.push((format!("pedal_loss.{register}"), first(true) / first(false)));
        let between = of(plain, true).map(|Held { note, .. }| {
            let between = note.partials.iter().filter_map(|p| p.between[LATER]);
            decibels(between.map(power).sum()) - whole(note)
        });
        let between = value(&between.collect::<Vec<_>>());
        fields.push((format!("pedal_between_db.{register}"), between));
    }
    for (low, high) in REGIONS {
        for (band, middle) in BANDS.iter().enumerate() {
            let level = |layer: u8| {
                let of = notes.iter().filter(|Held { note, .. }| {
                    note.layer == layer && (low..=high).contains(&note.key)
                });
                let levels = of.filter_map(|held| held.knock.as_ref()?[band]);
                value(&levels.collect::<Vec<_>>())
            };
            let level = [gentle, plain, strong].map(level);
            for (name, value) in [
                ("knock_db", level[1]),
                ("knock_strong_db", level[2] - level[1]),
                ("knock_gentle_db", level[0] - level[1]),
            ] {
                fields.push((format!("{name}.{middle}.{low}"), value));
            }
        }
    }
    fields
}

/// The means over the pianos of each one's medians, `notes` each with its
/// piano's name; of the pianos in `layers`.
pub fn fields<'a>(
    notes: impl Iterator<Item = (&'a str, &'a Held)>,
    layers: &Layers,
) -> Vec<(String, f64)> {
    let notes: Vec<_> = notes.collect();
    let mut pianos = Vec::new();
    for (name, layers) in layers {
        let own = notes.iter().filter(|(piano, _)| piano == name);
        let own: Vec<&Held> = own.map(|(_, note)| *note).collect();
        if !own.is_empty() {
            pianos.push(of_piano(&own, *layers));
        }
    }
    let count = pianos.first().map_or(0, Vec::len);
    (0..count)
        .filter_map(|i| {
            let values = pianos.iter().map(|fields| fields[i].1);
            let values: Vec<f64> = values.filter(|v| v.is_finite()).collect();
            let mean = values.iter().sum::<f64>() / values.len() as f64;
            mean.is_finite()
                .then(|| (pianos[0][i].0.clone(), (100.0 * mean).round() / 100.0))
        })
        .collect()
}
