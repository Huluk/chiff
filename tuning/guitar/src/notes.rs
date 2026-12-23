//! The notes of the corpora: read from their files, cut apart where one
//! file holds several, and measured.

use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::plucked::{self, Plucked, TIMES};
use chiff_tune::{Error, Result};
use std::path::Path;

/// The rate notes are measured at, about.
const RATE: u32 = 44_100;

/// The pitch of `key` in Hz, at A4 = 440 Hz.
pub fn hz_of(key: u8) -> f64 {
    440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0)
}

/// chiff's note on `key`, measured as a recording.
pub fn of_chiff(guitar: &chiff::Guitar, key: u8, emphasis: f64) -> Result<Plucked> {
    use chiff::{Instrument, Micros, Note, Renderer, Sound};
    let note = Note::new(
        Instrument::Guitar(guitar.clone()),
        hz_of(key),
        Micros(8_000_000),
    )
    .emphasis(emphasis);
    let failed = |e: chiff::Error| Error::new(e.to_string());
    let sound = Renderer::new(48_000)
        .and_then(|mut r| r.render(&Sound::Note(note)))
        .map_err(failed)?;
    let audio = Audio {
        samples: sound.samples.iter().map(|&v| f64::from(v)).collect(),
        rate: sound.sample_rate,
    };
    let mut found = plucked::measure(&[audio.halved_to(RATE)], hz_of(key))?;
    let open = [64, 59, 55, 50, 45, 40];
    found.string = open
        .iter()
        .position(|&o| o <= key)
        .map_or(6, |i| i as u8 + 1);
    found.key = key;
    found.layer = 2;
    Ok(found)
}

/// The notes in `file`, noted `note <string> <key> <layer> <take>` or, several
/// after one another a semitone apart, `notes <string> <low>-<high> <layer>`;
/// none of other files.
pub fn of_row(file: &Path, row: &Row) -> Result<Option<Vec<Plucked>>> {
    let words: Vec<&str> = row.note.split(' ').collect();
    let number = |text: &str| -> Result<u8> {
        text.parse()
            .map_err(|_| Error::new(format!("{}: note {:?}", row.path, row.note)))
    };
    let (string, keys, layer) = match words[..] {
        ["note", string, key, layer, _] => {
            let key = number(key)?;
            (number(string)?, key..=key, number(layer)?)
        }
        ["notes", string, keys, layer] => {
            let (low, high) = keys.split_once('-').unwrap_or((keys, keys));
            (
                number(string)?,
                number(low)?..=number(high)?,
                number(layer)?,
            )
        }
        _ => return Ok(None),
    };
    let channels: Vec<Audio> = if row.path.ends_with(".aif") {
        vec![Audio::read_aiff(file)?.halved_to(RATE)]
    } else {
        Audio::read_wav_channels(file)?
            .into_iter()
            .map(|c| c.halved_to(RATE))
            .collect()
    };
    let named = |mut note: Plucked, key: u8| {
        note.string = string;
        note.key = key;
        note.layer = layer;
        note
    };
    if words[0] == "note" {
        let key = *keys.start();
        return Ok(Some(vec![named(
            plucked::measure(&channels, hz_of(key))?,
            key,
        )]));
    }
    let mut notes = Vec::new();
    for part in cut(&channels[0]) {
        let Some(key) = nearest(&part, *keys.start(), *keys.end()) else {
            continue;
        };
        if let Ok(note) = plucked::measure(&[part], hz_of(key)) {
            let cents = 1200.0 * (note.hz / hz_of(key)).log2();
            if cents.abs() < 45.0 {
                notes.push(named(note, key));
            }
        }
    }
    Ok(Some(notes))
}

/// `audio` cut where its level over 20 ms rises to three times what it was
/// over the 0.2 s before, at least 0.7 s apart, each note to 30 ms before the next.
fn cut(audio: &Audio) -> Vec<Audio> {
    let window = audio.rate as usize / 50;
    let level: Vec<f64> = audio
        .samples
        .chunks_exact(window)
        .map(|x| (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt())
        .collect();
    let loudest = level.iter().copied().fold(0.0, f64::max);
    let mut starts: Vec<usize> = Vec::new();
    for k in 0..level.len() {
        let before = level[k.saturating_sub(12)..k.saturating_sub(1).max(k.min(1))]
            .iter()
            .copied()
            .fold(0.0, f64::max);
        let loud = level[k] > 0.08 * loudest && level[k] > 3.0 * before;
        if loud && starts.last().is_none_or(|&s| k > s + 35) {
            starts.push(k);
        }
    }
    let ends = starts
        .iter()
        .skip(1)
        .map(|s| s * window)
        .chain([audio.samples.len()]);
    let lead = audio.rate as usize * 3 / 100;
    starts
        .iter()
        .zip(ends)
        .map(|(s, end)| Audio {
            samples: audio.samples[(s * window).saturating_sub(lead)..end.saturating_sub(lead)]
                .to_vec(),
            rate: audio.rate,
        })
        .collect()
}

/// The key from `low` to `high` whose harmonics hold most of `note`.
fn nearest(note: &Audio, low: u8, high: u8) -> Option<u8> {
    use chiff_tune::measure::spectrum::power_spectrum;
    let rate = f64::from(note.rate);
    let start = plucked::onset(&note.samples) as isize + note.rate as isize / 25;
    let size = (note.rate / 2) as usize;
    let padded = (2 * size).next_power_of_two();
    let power = power_spectrum(&note.samples, start, size, padded);
    let score = |key: u8| -> f64 {
        let hz = hz_of(key);
        (1..=5)
            .map(|n| {
                let at = f64::from(n) * hz * padded as f64 / rate;
                let reach = at * 0.02;
                power[(at - reach) as usize..=(at + reach) as usize]
                    .iter()
                    .copied()
                    .fold(0.0, f64::max)
                    .sqrt()
            })
            .sum()
    };
    (low..=high).max_by(|&a, &b| score(a).total_cmp(&score(b)))
}

/// The columns of a table of partials.
pub fn columns() -> Vec<String> {
    let mut columns: Vec<String> = "string key layer hz stiffness seconds n partial_hz fall_from \
         fall_fast fall_slow fall_rest beats"
        .split_whitespace()
        .map(String::from)
        .collect();
    for kind in ["level", "between"] {
        columns.extend(TIMES.iter().map(|t| format!("{kind}_{t}")));
    }
    columns
}

/// The table's lines of `notes`, one per partial.
pub fn lines(notes: &[Plucked]) -> Vec<Vec<String>> {
    let cell = |v: &Option<f64>| v.map_or(String::new(), |v| format!("{v:.2}"));
    notes
        .iter()
        .flat_map(|note| {
            note.partials.iter().enumerate().map(move |(i, p)| {
                let mut line = vec![
                    note.string.to_string(),
                    note.key.to_string(),
                    note.layer.to_string(),
                    format!("{:.3}", note.hz),
                    format!("{:.3e}", note.stiffness),
                    format!("{:.2}", note.seconds),
                    (i + 1).to_string(),
                    format!("{:.1}", p.hz),
                ];
                line.extend(match &p.fall {
                    Some(f) => [f.from, f.fast, f.slow, f.rest, f.beats].map(|v| format!("{v:.3}")),
                    None => [const { String::new() }; 5],
                });
                line.extend(p.levels.iter().map(cell));
                line.extend(p.between.iter().map(cell));
                line
            })
        })
        .collect()
}
