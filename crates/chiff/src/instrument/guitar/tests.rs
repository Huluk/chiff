use crate::fixtures::{BIT_EXACT, fields};
use crate::pitch::hz_of;
use crate::signal::peak_of;
use crate::{
    Capability, Chord, Direction, Guitar, GuitarAttack, GuitarKind, Instrument, InstrumentKind,
    Micros, Note, Renderer, Sound, revision,
};

const HASHES: &str = include_str!("hashes.txt");
const RATE: u32 = 48_000;
const KINDS: [(&str, GuitarKind); 3] = [
    ("arch_top", GuitarKind::ArchTop),
    ("flat_top", GuitarKind::FlatTop),
    ("classical", GuitarKind::Classical),
];
const E_MINOR: [f64; 6] = [40.0, 47.0, 52.0, 55.0, 59.0, 64.0];

fn guitar(kind: GuitarKind) -> Instrument {
    Instrument::Guitar(Guitar::default().kind(kind))
}

fn note(kind: GuitarKind, key: f64, ms: i64) -> Note {
    Note::new(guitar(kind), hz_of(key), Micros::from_millis(ms))
}

fn strum(kind: GuitarKind, ms: i64) -> Chord {
    let hz = E_MINOR.iter().map(|&key| hz_of(key)).collect();
    Chord::new(guitar(kind), hz, Micros::from_millis(ms))
}

fn render(sound: Sound) -> Vec<f32> {
    let mut renderer = Renderer::new(RATE).unwrap();
    renderer.render(&sound).unwrap().samples
}

fn fnv(samples: &[f32]) -> u64 {
    samples
        .iter()
        .flat_map(|s| s.to_bits().to_le_bytes())
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        })
}

#[test]
fn keeps_its_sound_within_a_revision() {
    if !BIT_EXACT {
        return;
    }
    let now = revision(InstrumentKind::Guitar);
    let mut written = String::new();
    for (name, kind) in KINDS {
        for key in [40.0, 57.0, 76.0] {
            let line = fnv(&render(Sound::Note(note(kind, key, 600))));
            written += &format!("{now} {name}-{key} {line:016x}\n");
        }
        let strong = note(kind, 52.0, 600).emphasis(0.7).seed(5);
        let line = fnv(&render(Sound::Note(strong)));
        written += &format!("{now} {name}-strong {line:016x}\n");
        let line = fnv(&render(Sound::Chord(strum(kind, 800))));
        written += &format!("{now} {name}-strum {line:016x}\n");
        let line = fnv(&render(Sound::Release(note(kind, 52.0, 600))));
        written += &format!("{now} {name}-release {line:016x}\n");
    }
    let kept: String = fields(HASHES).map(|line| line.join(" ") + "\n").collect();
    assert!(
        kept == written,
        "the guitar sounds otherwise or its revision changed: raise \
         revision(Guitar) with its sound and write hashes.txt anew, its lines:\n{written}"
    );
}

/// A release goes on from the very sample the note is held to.
#[test]
fn lets_go_without_a_step() {
    for (name, kind) in KINDS {
        for key in [40.0, 55.0, 72.0] {
            let long = render(Sound::Note(note(kind, key, 2_000)));
            let release = render(Sound::Release(note(kind, key, 500)));
            let loud = f64::from(peak_of(&long) as f32);
            for (i, (a, b)) in release.iter().zip(&long[24_000..]).take(12).enumerate() {
                let off = f64::from((a - b).abs()) / loud;
                assert!(off < 0.02, "{name} {key} sample {i}: {off}");
            }
        }
    }
}

/// Emphasis brightens and never loudens beyond the note's loudness; a
/// gentle note is duller.
#[test]
fn emphasis_brightens() {
    let bright = |samples: &[f32]| {
        let steps: f64 = samples
            .windows(2)
            .map(|w| f64::from(w[1] - w[0]).powi(2))
            .sum();
        steps / samples.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>()
    };
    for (name, kind) in KINDS {
        assert!(guitar(kind).supports(Capability::Emphasis));
        let [gentle, plain, strong] = [-1.0, 0.0, 1.0]
            .map(|e| bright(&render(Sound::Note(note(kind, 52.0, 1_000).emphasis(e)))));
        assert!(gentle < plain && plain < strong, "{name}");
    }
}

/// Seeds vary the pluck and the strum, each its own way every time.
#[test]
fn seeds_vary_the_strum() {
    let offsets = |seed, emphasis: f64| {
        let hz: Vec<f64> = E_MINOR.iter().map(|&key| hz_of(key)).collect();
        let emphasis = [emphasis; 6];
        let guitar = guitar(GuitarKind::FlatTop);
        Chord::natural_offsets(&guitar, &hz, Direction::Rising, &emphasis, seed).unwrap()
    };
    assert_eq!(offsets(3, 0.0), offsets(3, 0.0));
    assert_ne!(offsets(3, 0.0), offsets(4, 0.0));
    assert!(offsets(0, 1.0)[5] < offsets(0, 0.0)[5]);
    for seed in 0..50 {
        assert!(offsets(seed, 0.0).windows(2).all(|w| w[0] < w[1]), "{seed}");
    }
    for (name, kind) in KINDS {
        let of = |seed| render(Sound::Note(note(kind, 52.0, 600).seed(seed)));
        assert_eq!(of(7), of(7), "{name}");
        assert_ne!(of(7), of(8), "{name}");
    }
}

#[test]
fn plays_with_a_pick_or_a_finger() {
    for (name, kind) in KINDS {
        let [pick, finger] = [GuitarAttack::Pick, GuitarAttack::Finger].map(|attack| {
            let guitar = Guitar::default().kind(kind).attack(attack);
            let note = Note::new(Instrument::Guitar(guitar), 220.0, Micros(500_000));
            render(Sound::Note(note))
        });
        assert_ne!(pick, finger, "{name}");
    }
}
