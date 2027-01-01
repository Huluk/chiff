//! Recorded notes under a half pedal and chiff's, one after another, for listening and
//! to be measured alike.

use crate::measure::{Fall, Strike, falls, hz_of};
use crate::{CORPUS, SCORE, late, score, strike};
use chiff::{
    Event, Instrument, Micros, Note, Piano, PianoPedal, Pitch, Renderer, Session, Sound, Style,
    Track, TrackNote,
};
use chiff_tune::cache;
use chiff_tune::measure::audio::Audio;
use chiff_tune::play::write_wav;
use chiff_tune::{Error, Result, Workspace};
use std::path::Path;

/// The rate chiff's notes are rendered at: the recordings'.
const PLAYED: u32 = 44_100;

/// The keys heard, and the depths chiff's own are measured at.
const KEYS: [u8; 6] = [36, 48, 60, 68, 76, 84];
const DEPTHS: [u8; 4] = [30, 40, 50, 60];

/// How long a note is heard in s, the fade at its end, and the level of its first
/// 0.3 s.
const HEARD: f64 = 1.95;
const FADE: f64 = 0.05;
const LEVEL: f64 = 0.06;

/// `key` held for 1 s, and for 1 s more where the pedal is down.
fn play(key: u8, pedal: PianoPedal) -> Result<Vec<f64>> {
    let held = Micros(if pedal == PianoPedal::DOWN {
        2_000_000
    } else {
        1_000_000
    });
    let piano = Instrument::Piano(Piano::default());
    let note = Note::new(piano, hz_of(key), held).pedal(pedal);
    let sound = Renderer::new(PLAYED)
        .and_then(|mut r| r.render(&Sound::Note(note)))
        .map_err(|e| Error::new(e.to_string()))?;
    let mut samples: Vec<f64> = sound.samples.iter().map(|&v| f64::from(v)).collect();
    samples.resize(2 * PLAYED as usize, 0.0);
    Ok(samples)
}

fn let_go(samples: &[f64]) -> Strike<'_> {
    Strike {
        samples,
        rate: f64::from(PLAYED),
        let_go: 1.0,
    }
}

/// chiff's notes measured as the recordings are.
pub(crate) fn own() -> Result<Vec<Fall>> {
    let mut all = Vec::new();
    for key in (28..=84).step_by(4) {
        let down = play(key, PianoPedal::DOWN)?;
        for depth in DEPTHS {
            let partly = play(key, PianoPedal::percent(depth))?;
            all.extend(falls(key, depth, &let_go(&partly), &let_go(&down)));
        }
    }
    Ok(all)
}

/// `samples` of a note, as long and as loud as the others.
fn cut(samples: &[f64]) -> Vec<f32> {
    let count = |seconds: f64| (seconds * f64::from(PLAYED)) as usize;
    let mut note = samples.to_vec();
    note.resize(count(HEARD), 0.0);
    let first = &note[..count(0.3)];
    let level = (first.iter().map(|v| v * v).sum::<f64>() / first.len() as f64).sqrt();
    let (last, fade) = (note.len(), count(FADE));
    let faded = |i: usize| ((last - i) as f64 / fade as f64).min(1.0);
    let heard = note.iter().enumerate();
    heard
        .map(|(i, v)| (v * faded(i) * LEVEL / level.max(1e-9)) as f32)
        .collect()
}

/// Four bars of broken chords, played by chiff with the pedal up, halfway and down,
/// changed with each bar, a second of silence after each.
fn phrase() -> Result<Vec<f32>> {
    const BARS: [[u8; 5]; 4] = [
        [36, 60, 64, 67, 72],
        [33, 57, 60, 64, 72],
        [29, 57, 60, 65, 69],
        [43, 59, 62, 67, 71],
    ];
    const EIGHTH: i64 = 250;
    let ms = Micros::from_millis;
    let mut out = Vec::new();
    for depth in [0, 50, 100] {
        let (mut events, mut pedal) = (Vec::new(), Vec::new());
        for (bar, [bass, a, b, c, d]) in (0..).zip(BARS) {
            let start = 8 * EIGHTH * bar;
            let played = (0..).zip([bass, a, b, c, d, c, b, a]);
            events.extend(played.map(|(i, key)| {
                let note = TrackNote::new(Pitch::Key(key), ms(start + EIGHTH * i), ms(EIGHTH - 30));
                Event::Note(note)
            }));
            pedal.push((ms(start), PianoPedal::UP));
            pedal.push((ms(start + 60), PianoPedal::percent(depth)));
        }
        pedal.push((ms(4 * 8 * EIGHTH), PianoPedal::UP));
        let piano = Instrument::Piano(Piano::default());
        let track = Track::new(piano, Style::Melody, events).pedal(pedal);
        let samples = Session::new(PLAYED)
            .and_then(|session| session.render(&track))
            .map_err(|e| Error::new(e.to_string()))?
            .samples;
        out.extend(samples);
        out.extend(vec![0.0; PLAYED as usize]);
    }
    Ok(out)
}

/// Writes `half-pedal-recording.wav`, `half-pedal-chiff.wav` (for `chiff-tune compare`)
/// and `half-pedal-recording-then-chiff.wav` into `to`: each note held for 1 s, then
/// let go under the half pedal; and `half-pedal-phrase.wav`, chiff alone with the pedal up,
/// halfway and down.
pub fn listen(ws: &Workspace, to: &Path) -> Result<String> {
    std::fs::create_dir_all(to).map_err(|e| Error::new(format!("{}: {e}", to.display())))?;
    let manifest = ws.manifest(CORPUS)?;
    cache::verify(&ws.cache, &manifest, &manifest.rows)?;
    let recording = manifest.rows.iter().find(|row| row.path != SCORE);
    let recording = recording.ok_or_else(|| Error::new(CORPUS.to_string()))?;
    let file = ws.cache.file(CORPUS, recording);
    let score = score(&file.with_file_name(SCORE))?;
    let audio = Audio::read_aiff(&file)?;
    let late = late(&audio, &score);
    let (mut theirs, mut ours, mut both) = (Vec::new(), Vec::new(), Vec::new());
    for key in KEYS {
        let note = score
            .iter()
            .find(|n| n.key == key && n.depth == 50 && n.ahead == 0);
        let note = note.ok_or_else(|| Error::new(format!("no note {key}")))?;
        let recorded = cut(strike(&audio, late, note).samples);
        let own = cut(&play(key, PianoPedal::percent(50))?);
        both.extend_from_slice(&recorded);
        both.extend_from_slice(&own);
        theirs.extend(recorded);
        ours.extend(own);
    }
    let phrase = phrase()?;
    let mut written = Vec::new();
    for (what, samples) in [
        ("recording", &theirs),
        ("chiff", &ours),
        ("recording-then-chiff", &both),
        ("phrase", &phrase),
    ] {
        let path = to.join(format!("half-pedal-{what}.wav"));
        write_wav(&path, PLAYED, samples)?;
        written.push(path.display().to_string());
    }
    Ok(written.join("\n"))
}
