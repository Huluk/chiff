//! Recorded slurs and chiff's, one after another, for listening and to be
//! measured alike.

use crate::measure::{self, RATE, Slurred};
use crate::{ACOUSTIC, ELECTRIC, Measured, OPEN, played};
use chiff::{Event, Guitar, Instrument, Join, Micros, Pitch, Session, Style, Track, TrackNote};
use chiff_tune::cache;
use chiff_tune::measure::audio::Audio;
use chiff_tune::play::write_wav;
use chiff_tune::{Error, Result, Workspace};
use std::path::Path;

/// How long after its start a string slips off chiff's finger, in s.
const LATE: f64 = 0.008;

/// The keys of chiff's own slurs to measure.
const KEYS: std::ops::RangeInclusive<u8> = 43..=76;

/// The player heard, and the slurs of each string.
const PLAYER: &str = "GiaFer";
const EACH: usize = 2;

/// How long a slurred note is heard in s, before the player's next pluck, its fade and the pause after it,
/// and the level of the first 0.3 s.
const HELD: f64 = 0.3;
const FADE: f64 = 0.05;
const PAUSE: f64 = 0.25;
const LEVEL: f64 = 0.07;

fn play(events: Vec<Event>, rate: u32) -> Result<Vec<f64>> {
    let guitar = Instrument::Guitar(Guitar::default());
    let track = Track::new(guitar, Style::Melody, events);
    let sound = Session::new(rate)
        .and_then(|session| session.render(&track))
        .map_err(|e| Error::new(e.to_string()))?;
    Ok(sound.samples.iter().map(|&v| f64::from(v)).collect())
}

fn micros(seconds: f64) -> Micros {
    Micros((seconds * 1e6).round() as i64)
}

/// `from` plucked at `start` s and, `after` s, slurred to `to`.
fn slur(from: u8, to: u8, start: f64, after: f64, held: f64) -> [Event; 2] {
    let (start, after, held) = (micros(start), micros(after), micros(held));
    let pluck = TrackNote::new(Pitch::Key(from), start, after);
    let slurred = TrackNote::new(Pitch::Key(to), Micros(start.0 + after.0), held);
    [Event::Note(pluck), Event::Note(slurred.join(Join::Slur))]
}

/// chiff's slurs, measured as the recordings are.
pub(crate) fn own() -> Result<Vec<Measured>> {
    const AFTER: f64 = 0.5;
    const REST: f64 = 0.4;
    let mut slurs = Vec::new();
    for semitones in [1, 2, 3, -1, -2, -3] {
        let pairs = KEYS.map(|key| (key, key.saturating_add_signed(semitones)));
        // Recorded, both are plucked on the string of the slur; chiff plucks
        // each where it lies lowest.
        let string = |key: u8| OPEN.iter().filter(|&&open| open <= key).count();
        let pairs: Vec<(u8, u8)> = pairs.filter(|&(a, b)| string(a) == string(b)).collect();
        let start = |i: usize| i as f64 * (AFTER + 0.6 + REST);
        let slurred = pairs.iter().enumerate();
        let events = slurred.flat_map(|(i, &(from, to))| slur(from, to, start(i), AFTER, 0.6));
        let samples = play(events.collect(), RATE)?;
        for (i, (from, to)) in pairs.into_iter().enumerate() {
            let pluck = start(i) + LATE;
            slurs.extend(measure::slurred(&samples, from, to, pluck, pluck + AFTER));
        }
    }
    Ok(vec![Measured {
        take: "chiff".to_string(),
        player: "chiff".to_string(),
        string: 0,
        strength: "-".to_string(),
        slurs,
    }])
}

/// `samples` of a slur, `after` s after its pluck, as long and as loud as
/// the others.
fn cut(samples: &[f64], pluck: f64, after: f64) -> Vec<f32> {
    let count = |seconds: f64| (seconds * f64::from(RATE)) as usize;
    let mut slur: Vec<f64> = samples.iter().skip(count(pluck)).copied().collect();
    slur.resize(count(after + HELD), 0.0);
    let first = &slur[..count(0.3)];
    let level = (first.iter().map(|v| v * v).sum::<f64>() / first.len() as f64).sqrt();
    let (last, fade) = (slur.len(), count(FADE));
    let faded = |i: usize| ((last - i) as f64 / fade as f64).min(1.0);
    let heard = slur.iter().enumerate();
    heard
        .map(|(i, v)| (v * faded(i) * LEVEL / level.max(1e-9)) as f32)
        .chain(vec![0.0; count(PAUSE)])
        .collect()
}

/// Slurs of `count` recordings or places on each string, each with its
/// samples and its pluck in s.
fn recorded(
    ws: &Workspace,
    corpus: &str,
    technique: &str,
) -> Result<Vec<(Vec<f64>, f64, Slurred)>> {
    let manifest = ws.manifest(corpus)?;
    let mut found = Vec::new();
    for string in (1..=OPEN.len()).rev() {
        let mut rows = Vec::new();
        for row in &manifest.rows {
            let (what, on, strength) = played(row)?;
            let player = corpus != ACOUSTIC || row.singer.as_deref() == Some(PLAYER);
            if (what, on) == (technique, string) && player && ["mf", "-"].contains(&strength) {
                rows.push(row);
            }
        }
        // One recording holds a whole string, or one slur.
        let whole = corpus == ACOUSTIC;
        let picked = (0..if whole { 1 } else { EACH }).map(|i| rows.len() * (2 * i + 1) / 4);
        for row in picked.filter_map(|i| rows.get(i)) {
            cache::verify(&ws.cache, &manifest, [*row])?;
            let audio = Audio::read_wav(&ws.cache.file(corpus, row))?.halved_to(RATE);
            let samples = audio.samples;
            let open = OPEN[string - 1];
            if whole {
                let slurs = measure::hammered(&samples, open);
                let picked = (0..EACH).filter_map(|i| slurs.get(slurs.len() * (2 * i + 1) / 6));
                found.extend(picked.map(|s| (samples.clone(), s.pluck, s.clone())));
            } else if let Some(slur) = measure::one(&samples, open) {
                found.push((samples, slur.pluck, slur));
            }
        }
    }
    Ok(found)
}

/// Writes for hammer-ons and pull-offs `<technique>-recording.wav`,
/// `<technique>-chiff.wav` (for `chiff-tune compare`) and
/// `<technique>-recording-then-chiff.wav` into `to`.
pub fn listen(ws: &Workspace, to: &Path) -> Result<String> {
    std::fs::create_dir_all(to).map_err(|e| Error::new(format!("{}: {e}", to.display())))?;
    let mut written = Vec::new();
    for (name, corpus) in [("hammer-on", ACOUSTIC), ("pull-off", ELECTRIC)] {
        let (mut recording, mut own, mut both) = (Vec::new(), Vec::new(), Vec::new());
        for (samples, pluck, slurred) in recorded(ws, corpus, name)? {
            let theirs = cut(&samples, pluck, slurred.after);
            let events = slur(slurred.from, slurred.to, 0.0, slurred.after, HELD);
            let ours = cut(&play(events.into(), RATE)?, LATE, slurred.after);
            both.extend_from_slice(&theirs);
            both.extend_from_slice(&ours);
            recording.extend(theirs);
            own.extend(ours);
        }
        for (what, samples) in [
            ("recording", &recording),
            ("chiff", &own),
            ("recording-then-chiff", &both),
        ] {
            let path = to.join(format!("{name}-{what}.wav"));
            write_wav(&path, RATE, samples)?;
            written.push(path.display().to_string());
        }
    }
    Ok(written.join("\n"))
}
