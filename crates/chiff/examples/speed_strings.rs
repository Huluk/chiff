//! Times the string instruments: `cargo run --release --example
//! speed_strings [filter] [runs]`. Each case renders twice to warm up,
//! then `runs` times (9 by default); the table gives the median in ms,
//! per note and per second of audio, and a hash of the samples, which
//! changes when the output does. Only cases whose name contains `filter`
//! run.

use std::time::Instant;

use chiff::{
    Chord, Guitar, GuitarAttack, GuitarStrings, Harp, Harpsichord, Instrument, Micros, Note, Piano,
    Renderer, Sound,
};

const RATE: u32 = 48_000;
const SHORT: Micros = Micros(300_000);
const LONG: Micros = Micros(4_000_000);

fn cases() -> Vec<(String, Sound)> {
    let note = |instrument: &Instrument, hz: f64, length: Micros| {
        Sound::Note(Note::new(instrument.clone(), hz, length))
    };
    let notes = |name: &str, instrument: Instrument, pitches: [(&str, f64); 3]| {
        let mut cases = Vec::new();
        for (pitch, hz) in pitches {
            for (span, length) in [("0.3s", SHORT), ("4s", LONG)] {
                cases.push((
                    format!("{name} {pitch} {span}"),
                    note(&instrument, hz, length),
                ));
            }
        }
        cases
    };
    let keys = [("C2", 65.406), ("C4", 261.626), ("C6", 1046.502)];
    let guitar = [("E2", 82.407), ("E3", 164.814), ("E5", 659.255)];
    let steel = Instrument::Guitar(Guitar::default());
    let nylon = Instrument::Guitar(Guitar::default().strings(GuitarStrings::Nylon));
    let pick = Instrument::Guitar(Guitar::default().attack(GuitarAttack::Pick));
    let open = vec![82.407, 110.0, 146.832, 195.998, 246.942, 329.628];
    let roll = vec![
        130.813, 164.814, 195.998, 261.626, 329.628, 391.995, 523.251,
    ];
    let chord = |instrument: &Instrument, hz: &[f64]| {
        Sound::Chord(Chord::new(instrument.clone(), hz.to_vec(), LONG))
    };
    let mut cases = Vec::new();
    cases.extend(notes("piano", Instrument::Piano(Piano::default()), keys));
    cases.extend(notes(
        "harpsichord",
        Instrument::Harpsichord(Harpsichord::default()),
        keys,
    ));
    let harp = Instrument::Harp(Harp::default());
    cases.extend(notes("harp", harp.clone(), keys));
    cases.push(("harp roll-7 4s".into(), chord(&harp, &roll)));
    cases.extend(notes("guitar-steel", steel.clone(), guitar));
    cases.push(("guitar-steel-pick E3 4s".into(), note(&pick, 164.814, LONG)));
    cases.push(("guitar-steel strum-6 4s".into(), chord(&steel, &open)));
    cases.extend(notes("guitar-nylon", nylon.clone(), guitar));
    cases.push(("guitar-nylon strum-6 4s".into(), chord(&nylon, &open)));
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
    for (name, sound) in cases() {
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
            "{name}\t{seconds:.2}\t{median:.2}\t{:.2}\t{:016x}",
            median / seconds,
            hash(&samples)
        );
    }
}
