//! Renders notes bowed on the cello to a 48 kHz, 32-bit float WAV.
//!
//! cargo run --release -p chiff --example bowed -- OUT.wav VIBRATO SEED NOTE...
//!
//! A NOTE is `midi:ms`, `~midi:ms` for one slurred to the note before,
//! `^midi:ms` for one on a new bow, `+midi:ms` for one that starts with the one
//! before, on a string of its own (`+midi:ms@later` so many ms later), or `r:ms` for a
//! rest. A drone under two notes: `57:600 +50:1200 59:600`.

use chiff::{
    Cello, Event, Instrument, Join, Lead, Micros, Onset, Pitch, Session, Style, Track, TrackNote,
};

const RATE: u32 = 48_000;

/// `note` from `at` on, which it moves to its end; none of a rest.
fn read(note: &str, at: &mut Micros) -> Result<Option<Event>, Box<dyn std::error::Error>> {
    let (key, ms) = note
        .split_once(':')
        .ok_or(format!("{note}: want midi:ms"))?;
    let (start, length) = (*at, Micros::from_millis(ms.parse()?));
    at.0 += length.0;
    if key == "r" {
        return Ok(None);
    }
    let (key, join) = match (key.strip_prefix('~'), key.strip_prefix('^')) {
        (Some(key), _) => (key, Join::Slur),
        (_, Some(key)) => (
            key,
            Join::Onset(Onset::Tongued {
                attack_fraction: 0.4,
            }),
        ),
        _ => (key, Join::Auto),
    };
    let note = TrackNote::new(Pitch::Key(key.parse()?), start, length);
    Ok(Some(Event::Note(note.join(join))))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [out, vibrato, seed, notes @ ..] = args.as_slice() else {
        return Err("usage: bowed OUT.wav VIBRATO SEED NOTE...".into());
    };
    let cello = Instrument::Cello(Cello::default().vibrato(vibrato.parse()?));
    let mut at = Micros(0);
    let mut events: Vec<Event> = Vec::new();
    // The notes along with the last of the tune.
    let mut along = 0;
    for note in notes {
        if let Some(with) = note.strip_prefix('+') {
            let Some(Event::Note(before)) = events.iter().rev().nth(along) else {
                return Err(format!("{note}: no note before it").into());
            };
            let (with, later) = with.split_once('@').unwrap_or((with, "0"));
            let later = Micros::from_millis(later.parse()?);
            events.push(read(with, &mut Micros(before.start.0 + later.0))?.ok_or("a note")?);
            along += 1;
            continue;
        }
        events.extend(read(note, &mut at)?);
        along = 0;
    }
    let style = if notes.iter().any(|note| note.starts_with('+')) {
        Style::Harmony(Lead::Highest)
    } else {
        Style::Melody
    };
    let track = Track::new(cello, style, events).seed(seed.parse()?);
    let sound = Session::new(RATE)?.render(&track)?;
    let bytes = sound.samples.len() as u32 * 4;
    let mut wav = Vec::with_capacity(44 + bytes as usize);
    wav.extend(b"RIFF");
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    // Floats, mono.
    wav.extend(3u16.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 4).to_le_bytes());
    wav.extend(4u16.to_le_bytes());
    wav.extend(32u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(bytes.to_le_bytes());
    for sample in sound.samples {
        wav.extend(sample.to_le_bytes());
    }
    std::fs::write(out, wav)?;
    Ok(())
}
