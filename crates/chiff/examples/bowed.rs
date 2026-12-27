//! Renders notes bowed on the cello to a 48 kHz, 32-bit float WAV.
//!
//! cargo run --release -p chiff --example bowed -- OUT.wav VIBRATO SEED NOTE...
//!
//! A NOTE is `midi:ms`, `~midi:ms` for one slurred to the note before,
//! `^midi:ms` for one on a new bow, or
//! `r:ms` for a rest.

use chiff::{Cello, Instrument, Join, Micros, Onset, Renderer, Run, Sound, Step};

const RATE: u32 = 48_000;

fn step(note: &str) -> Result<Step, Box<dyn std::error::Error>> {
    let (key, ms) = note
        .split_once(':')
        .ok_or(format!("{note}: want midi:ms"))?;
    let length = Micros::from_millis(ms.parse()?);
    if key == "r" {
        return Ok(Step::Rest(length));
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
    let hz = 440.0 * ((key.parse::<f64>()? - 69.0) / 12.0).exp2();
    let mut step = Step::note(hz, length);
    if let Step::Note(note) = &mut step {
        note.join = join;
    }
    Ok(step)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [out, vibrato, seed, notes @ ..] = args.as_slice() else {
        return Err("usage: bowed OUT.wav VIBRATO SEED NOTE...".into());
    };
    let cello = Instrument::Cello(Cello::default().vibrato(vibrato.parse()?));
    let steps = notes.iter().map(|n| step(n)).collect::<Result<_, _>>()?;
    let run = Run::new(cello, steps).seed(seed.parse()?);
    let sound = Renderer::new(RATE)?.render(&Sound::Run(run))?;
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
