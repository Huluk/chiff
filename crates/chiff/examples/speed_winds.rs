//! Times the wind instruments: `cargo run --release --example
//! speed_winds [filter] [runs]`. Each case renders twice to warm up,
//! then `runs` times (9 by default); the table gives the median in ms,
//! per note and per second of audio, and a hash of the samples, which
//! changes when the output does. Only cases whose name contains `filter`
//! run.

use std::time::Instant;

use chiff::{Clarinet, Flute, Instrument, Micros, Note, Renderer, Run, Sound, Step};

const RATE: u32 = 48_000;
const SHORT: Micros = Micros(300_000);
const LONG: Micros = Micros(4_000_000);

/// Runs: eight tongued notes of 250 ms, sixteen of 100 ms, slurred.
const RUNS: [(&str, usize, Micros); 2] = [
    ("run-8 tongued 2s", 8, Micros(250_000)),
    ("run-16 slurred 1.6s", 16, Micros(100_000)),
];

fn cases() -> Vec<(String, Sound, usize)> {
    let notes = |name: &str, instrument: Instrument, pitches: [(&str, f64); 3]| {
        let mut cases = Vec::new();
        for (pitch, hz) in pitches {
            for (span, length) in [("0.3s", SHORT), ("4s", LONG)] {
                let note = Note::new(instrument.clone(), hz, length);
                cases.push((format!("{name} {pitch} {span}"), Sound::Note(note), 1));
            }
        }
        cases
    };
    let run = |instrument: &Instrument, notes: usize, length: Micros| {
        let scale = [
            261.626, 293.665, 329.628, 349.228, 391.995, 440.0, 493.883, 523.251,
        ];
        let steps: Vec<Step> = (0..notes)
            .map(|k| Step::note(scale[k % scale.len()], length))
            .collect();
        (Sound::Run(Run::new(instrument.clone(), steps)), notes)
    };
    let flute = Instrument::Flute(Flute::default());
    let vibrato = Instrument::Flute(Flute::default().vibrato(40.0 / 70.0));
    let clarinet = Instrument::Clarinet(Clarinet::default());
    let mut cases = Vec::new();
    cases.extend(notes(
        "flute",
        flute.clone(),
        [("G3", 195.998), ("C5", 523.251), ("C7", 2093.005)],
    ));
    let vibrato_note = Note::new(vibrato.clone(), 523.251, LONG);
    cases.push(("flute-vibrato C5 4s".into(), Sound::Note(vibrato_note), 1));
    for (label, notes, length) in RUNS {
        let (sound, count) = run(&flute, notes, length);
        cases.push((format!("flute {label}"), sound, count));
    }
    cases.extend(notes(
        "clarinet",
        clarinet.clone(),
        [("D2", 73.416), ("C4", 261.626), ("C6", 1046.502)],
    ));
    for (label, notes, length) in RUNS {
        let (sound, count) = run(&clarinet, notes, length);
        cases.push((format!("clarinet {label}"), sound, count));
    }
    cases
}

/// FNV-1a 64 of the samples' bits.
fn hash(samples: &[f32]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in samples.iter().flat_map(|s| s.to_bits().to_le_bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let filter = args.first().cloned().unwrap_or_default();
    let runs: usize = args.get(1).map_or(9, |runs| runs.parse().expect("runs"));
    let mut renderer = Renderer::new(RATE).expect("rate");
    println!("case\taudio_s\tms_per_note\tms_per_audio_s\thash");
    for (name, sound, count) in cases() {
        if !name.contains(&filter) {
            continue;
        }
        let mut samples = Vec::new();
        for _ in 0..2 {
            samples = renderer.render(&sound).expect("render").samples;
        }
        let mut times: Vec<f64> = (0..runs)
            .map(|_| {
                let start = Instant::now();
                let rendered = renderer.render(&sound).expect("render");
                let ms = start.elapsed().as_secs_f64() * 1e3;
                assert_eq!(rendered.samples, samples, "{name}");
                ms
            })
            .collect();
        times.sort_by(f64::total_cmp);
        let median = times[times.len() / 2];
        let seconds = samples.len() as f64 / f64::from(RATE);
        println!(
            "{name}\t{seconds:.2}\t{:.2}\t{:.2}\t{:016x}",
            median / count as f64,
            median / seconds,
            hash(&samples)
        );
    }
}
