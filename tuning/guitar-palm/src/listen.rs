//! Recorded palm mutes and chiff's, one after another, for listening and to
//! be measured alike.

use crate::measure::{self, hz_of};
use crate::{CORPUS, LABELS, Measured, OPEN, RATE, labelled, played, stiffness};
use chiff::{Guitar, Instrument, Micros, Note, PalmMute, Renderer, Sound};
use chiff_tune::cache;
use chiff_tune::measure::audio::Audio;
use chiff_tune::play::write_wav;
use chiff_tune::{Error, Result, Workspace};
use std::path::Path;

/// The rate chiff's notes are rendered and recordings are heard at.
const PLAYED: u32 = 48_000;

/// The firmnesses chiff's own notes are measured at.
const FIRMNESSES: [u8; 4] = [25, 50, 75, 100];

/// The frets of each string that are heard, and the player.
const FRETS: [u8; 3] = [0, 5, 10];
const PLAYER: &str = "LucTur";

/// How long a note is heard in s, its fade, and the level of its first 0.3 s.
const HELD: f64 = 0.55;
const FADE: f64 = 0.03;
const LEVEL: f64 = 0.05;

fn play(key: u8, palm: PalmMute) -> Result<Vec<f64>> {
    let guitar = Guitar::default()
        .attack(chiff::GuitarAttack::Pick)
        .palm_mute(palm);
    let note = Note::new(Instrument::Guitar(guitar), hz_of(key), Micros(1_200_000));
    let sound = Renderer::new(PLAYED)
        .and_then(|mut r| r.render(&Sound::Note(note)))
        .map_err(|e| Error::new(e.to_string()))?;
    Ok(sound.samples.iter().map(|&v| f64::from(v)).collect())
}

/// chiff's notes on every string, muted at each of [`FIRMNESSES`] and open,
/// measured as the recordings are.
pub(crate) fn own() -> Result<Vec<Measured>> {
    let mut all = Vec::new();
    for firmness in FIRMNESSES {
        for (string, open) in (1..).zip(OPEN) {
            for (muted, palm) in [(true, PalmMute::percent(firmness)), (false, PalmMute::OFF)] {
                // Where chiff plays a key on this string.
                let next = if string == 1 {
                    open + 12
                } else {
                    OPEN[string - 2]
                };
                let mut notes = Vec::new();
                for key in open..next {
                    let samples = play(key, palm)?;
                    let audio = Audio {
                        samples,
                        rate: PLAYED,
                    }
                    .halved_to(RATE);
                    let stiffness = stiffness(string, key);
                    notes.extend(measure::note(&audio.samples, audio.rate, key, stiffness));
                }
                all.push(Measured {
                    player: format!("chiff {firmness:3} %"),
                    string,
                    muted,
                    notes,
                });
            }
        }
    }
    Ok(all)
}

/// `samples` of a note, as long and as loud as the others.
fn cut(samples: &[f64]) -> Vec<f32> {
    let count = |seconds: f64| (seconds * f64::from(PLAYED)) as usize;
    let mut note = samples.to_vec();
    note.resize(count(HELD), 0.0);
    let first = &note[..count(0.3)];
    let level = (first.iter().map(|v| v * v).sum::<f64>() / first.len() as f64).sqrt();
    let (last, fade) = (note.len(), count(FADE));
    let faded = |i: usize| ((last - i) as f64 / fade as f64).min(1.0);
    let heard = note.iter().enumerate();
    heard
        .map(|(i, v)| (v * faded(i) * LEVEL / level.max(1e-9)) as f32)
        .collect()
}

/// One player's muted notes at [`FRETS`] of each string, the lowest first.
fn recorded(ws: &Workspace) -> Result<Vec<(u8, Vec<f64>)>> {
    let manifest = ws.manifest(CORPUS)?;
    let of = |path: &str| manifest.rows.iter().find(|row| row.path == path);
    let labels = of(LABELS).ok_or_else(|| Error::new(LABELS.to_string()))?;
    cache::verify(&ws.cache, &manifest, [labels])?;
    let labels = std::fs::read_to_string(ws.cache.file(CORPUS, labels))
        .map_err(|e| Error::new(format!("{LABELS}: {e}")))?;
    let mut found = Vec::new();
    for string in (1..=OPEN.len()).rev() {
        for row in &manifest.rows {
            if row.singer.as_deref() != Some(PLAYER) || played(row)? != Some((true, string)) {
                continue;
            }
            cache::verify(&ws.cache, &manifest, [row])?;
            let audio = Audio::read_wav(&ws.cache.file(CORPUS, row))?;
            let labels = labelled(&labels, &row.path)?;
            for key in FRETS.map(|fret| OPEN[string - 1] + fret) {
                let Some(at) = labels.iter().position(|label| label.1 == key) else {
                    continue;
                };
                let sample = |s: f64| (s * f64::from(audio.rate)) as usize;
                let end = labels
                    .get(at + 1)
                    .map_or(f64::INFINITY, |next| next.0 - 0.02);
                let to = sample(end.min(labels[at].0 + HELD)).min(audio.samples.len());
                found.push((key, audio.samples[sample(labels[at].0)..to].to_vec()));
            }
        }
    }
    Ok(found)
}

/// Writes `palm-recording.wav`, `palm-chiff.wav` (for `chiff-tune compare`)
/// and `palm-recording-then-chiff.wav` into `to`.
pub fn listen(ws: &Workspace, to: &Path) -> Result<String> {
    std::fs::create_dir_all(to).map_err(|e| Error::new(format!("{}: {e}", to.display())))?;
    let (mut recording, mut own, mut both) = (Vec::new(), Vec::new(), Vec::new());
    for (key, samples) in recorded(ws)? {
        let (theirs, ours) = (cut(&samples), cut(&play(key, PalmMute::USUAL)?));
        both.extend_from_slice(&theirs);
        both.extend_from_slice(&ours);
        recording.extend(theirs);
        own.extend(ours);
    }
    let mut written = Vec::new();
    for (what, samples) in [
        ("recording", &recording),
        ("chiff", &own),
        ("recording-then-chiff", &both),
    ] {
        let path = to.join(format!("palm-{what}.wav"));
        write_wav(&path, PLAYED, samples)?;
        written.push(path.display().to_string());
    }
    Ok(written.join("\n"))
}
