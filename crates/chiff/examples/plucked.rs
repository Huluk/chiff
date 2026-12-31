//! Renders notes plucked and slurred on the guitar to a 48 kHz, 32-bit
//! float WAV.
//!
//! cargo run --release -p chiff --example plucked -- OUT.wav KIND SEED NOTE...
//!
//! KIND is `flat-top`, `arch-top` or `classical`. A NOTE is `midi:ms`,
//! `~midi:ms` for one hammered on or pulled off, or `r:ms` for a rest.

use chiff::{
    Event, Guitar, GuitarKind, Instrument, Join, Micros, Pitch, Session, Style, Track, TrackNote,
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
    let (key, join) = match key.strip_prefix('~') {
        Some(key) => (key, Join::Slur),
        None => (key, Join::Auto),
    };
    let note = TrackNote::new(Pitch::Key(key.parse()?), start, length);
    Ok(Some(Event::Note(note.join(join))))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [out, kind, seed, notes @ ..] = args.as_slice() else {
        return Err("usage: plucked OUT.wav KIND SEED NOTE...".into());
    };
    let kind = match kind.as_str() {
        "flat-top" => GuitarKind::FlatTop,
        "arch-top" => GuitarKind::ArchTop,
        "classical" => GuitarKind::Classical,
        _ => return Err(format!("{kind}: no such guitar").into()),
    };
    let guitar = Instrument::Guitar(Guitar::default().kind(kind));
    let mut at = Micros(0);
    let mut events = Vec::new();
    for note in notes {
        events.extend(read(note, &mut at)?);
    }
    let track = Track::new(guitar, Style::Melody, events).seed(seed.parse()?);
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
