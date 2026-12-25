//! The recordings and chiff's stops for listening: the same keys, first
//! recorded, then chiff's.

use chiff::HarpsichordStop;
use chiff_tune::cache;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::plucked::onset;
use chiff_tune::play::write_wav;
use chiff_tune::{Error, Result, Workspace};
use std::path::Path;

use crate::{BOTH, CORPORA, FOUR, MUTED, above, held_key, play};

/// The keys played, or those recorded nearest to them.
const KEYS: [u8; 8] = [36, 43, 48, 55, 60, 67, 72, 79];

/// Those of two strings together, whose beating is heard best down low.
const LOW: [u8; 8] = [30, 33, 36, 38, 41, 43, 46, 48];

/// What is heard: its name, the choir recorded, chiff's stops and the keys.
type Heard = (
    &'static str,
    &'static str,
    &'static [HarpsichordStop],
    [u8; 8],
);
const HEARD: [Heard; 5] = [
    ("back8", "english", &[HarpsichordStop::Back8], KEYS),
    ("front8", "baillon-upper", &[HarpsichordStop::Front8], KEYS),
    ("choir4", FOUR, &[HarpsichordStop::Choir4], KEYS),
    ("lute8", MUTED, &[HarpsichordStop::Lute8], KEYS),
    (
        "both8",
        BOTH,
        &[HarpsichordStop::Back8, HarpsichordStop::Front8],
        LOW,
    ),
];

/// Seconds of each note, of its fade and of the silence before chiff's.
const EACH: f64 = 1.4;
const FADE: f64 = 0.1;
const PAUSE: f64 = 0.5;

/// Every note's level over its first 0.4 s.
const LEVEL: f64 = 0.05;

/// The start of the note in `audio`, all notes as loud and as long.
fn cut(audio: &Audio) -> Vec<f32> {
    let rate = f64::from(audio.rate);
    let count = |seconds: f64| (seconds * rate) as usize;
    let from = onset(&audio.samples).saturating_sub(count(0.005));
    let mut note: Vec<f64> = audio.samples[from..].to_vec();
    note.resize(count(EACH), 0.0);
    let first = &note[..count(0.4)];
    let level = (first.iter().map(|v| v * v).sum::<f64>() / first.len() as f64).sqrt();
    let (last, fade) = (note.len(), count(FADE));
    let faded = |i: usize| ((last - i) as f64 / fade as f64).min(1.0);
    let note = note.iter().enumerate();
    note.map(|(i, v)| (v * faded(i) * LEVEL / level.max(1e-9)) as f32)
        .collect()
}

/// Writes for each stop, and for both 8′ together, `<stop>-recording.wav`, `<stop>-chiff.wav` (for
/// `chiff-tune compare`) and `<stop>-recording-then-chiff.wav` into `to`.
pub fn listen(ws: &Workspace, to: &Path) -> Result<String> {
    std::fs::create_dir_all(to).map_err(|e| Error::new(format!("{}: {e}", to.display())))?;
    let mut written = Vec::new();
    for (name, choir, stops, keys) in HEARD {
        // How far the sound lies from the key: the 4′'s octave is the
        // stop's, only another tuning moves the key chiff plays.
        let above = above(choir) % 12;
        let mut files = Vec::new();
        for corpus in CORPORA {
            let manifest = ws.manifest(corpus)?;
            for row in &manifest.rows {
                if let (true, Some(key)) = (row.singer.as_deref() == Some(choir), held_key(row)?) {
                    files.push((
                        key.saturating_add_signed(above),
                        manifest.clone(),
                        row.clone(),
                    ));
                }
            }
        }
        let (mut recorded, mut own, mut rate) = (Vec::new(), Vec::new(), None);
        for key in keys {
            let nearest = files.iter().min_by_key(|(k, _, _)| k.abs_diff(key));
            let Some((key, manifest, row)) = nearest else {
                return Err(Error::new(format!("no recordings of {choir}")));
            };
            cache::verify(&ws.cache, manifest, [row])?;
            let audio = Audio::read_wav(&ws.cache.file(&manifest.corpus, row))?;
            if *rate.get_or_insert(audio.rate) != audio.rate {
                return Err(Error::new(format!("{choir}: recorded at different rates")));
            }
            recorded.extend(cut(&audio));
            own.extend(cut(&play(stops, *key, 1_500, audio.rate)?));
        }
        let rate = rate.unwrap_or(48_000);
        let pause = vec![0.0; (PAUSE * f64::from(rate)) as usize];
        let both = [&recorded[..], &pause, &own].concat();
        for (what, samples) in [
            ("recording", &recorded),
            ("chiff", &own),
            ("recording-then-chiff", &both),
        ] {
            let path = to.join(format!("{name}-{what}.wav"));
            write_wav(&path, rate, samples)?;
            written.push(path.display().to_string());
        }
    }
    Ok(written.join("\n"))
}
