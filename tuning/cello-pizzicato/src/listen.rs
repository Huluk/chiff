//! Recorded plucks and chiff's of the same keys, for listening and for
//! `chiff-tune compare`.

use crate::plucks::{self, DYNAMICS};
use crate::{CORPUS, cello, string_of};
use chiff::{Micros, Note, Renderer, Sound};
use chiff_tune::cache;
use chiff_tune::measure::audio::Audio;
use chiff_tune::play::write_wav;
use chiff_tune::{Error, Result, Workspace};
use std::collections::BTreeMap;
use std::path::Path;

/// The keys played, and how long each, in s.
const KEYS: [u8; 12] = [36, 40, 43, 47, 50, 54, 57, 60, 64, 69, 74, 79];
const EACH: f64 = 1.6;

const RATE: u32 = 44_100;

/// `samples` as loud as the others over their first 0.4 s, [`EACH`] long, faded out.
fn even(samples: &[f64]) -> Vec<f32> {
    let count = (EACH * f64::from(RATE)) as usize;
    let first = &samples[..samples.len().min((0.4 * f64::from(RATE)) as usize)];
    let power = first.iter().map(|v| v * v).sum::<f64>() / first.len() as f64;
    let most = samples.iter().fold(0.0, |most: f64, v| most.max(v.abs()));
    let gain = (0.1 / power.sqrt()).min(0.9 / most);
    let fade = f64::from(RATE) * 0.1;
    let at = |i: usize| {
        let left = ((count - i) as f64 / fade).min(1.0);
        (samples.get(i).copied().unwrap_or(0.0) * gain * left) as f32
    };
    (0..count).map(at).collect()
}

/// Writes the same plucks of each dynamic as recorded, as chiff plays them, and in
/// turns, into `folder`.
pub fn write(ws: &Workspace, folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder)
        .map_err(|e| Error::new(format!("{}: {e}", folder.display())))?;
    let manifest = ws.manifest(CORPUS)?;
    cache::verify(&ws.cache, &manifest, &manifest.rows)?;
    let mut found: BTreeMap<(usize, u8), Vec<f64>> = BTreeMap::new();
    for row in &manifest.rows {
        let (dynamic, string, _) = plucks::noted(row)?;
        let audio = Audio::read_aiff(&ws.cache.file(CORPUS, row))?;
        for cut in plucks::cut(&audio, row)? {
            if KEYS.contains(&cut.key) && string_of(cut.key) == string {
                found.entry((dynamic, cut.key)).or_insert(cut.audio.samples);
            }
        }
    }
    let failed = |e: chiff::Error| Error::new(e.to_string());
    let mut renderer = Renderer::new(RATE).map_err(failed)?;
    for (dynamic, name) in DYNAMICS.iter().enumerate() {
        let (mut recorded, mut played, mut turns) = (Vec::new(), Vec::new(), Vec::new());
        for ((_, key), samples) in found.iter().filter(|((of, _), _)| *of == dynamic) {
            let note = Note::new(cello(), plucks::hz_of(f64::from(*key)), Micros(1_600_000))
                .emphasis(dynamic as f64 - 1.0);
            let note = renderer.render(&Sound::Note(note)).map_err(failed)?.samples;
            let note: Vec<f64> = note.iter().map(|&v| f64::from(v)).collect();
            let (one, other) = (even(samples), even(&note));
            turns.extend(one.iter().chain(&other));
            recorded.extend(one);
            played.extend(other);
        }
        for (of, samples) in [("recorded", recorded), ("chiff", played), ("turns", turns)] {
            write_wav(&folder.join(format!("{name}-{of}.wav")), RATE, &samples)?;
        }
    }
    Ok(())
}
