use crate::pitch::hz_of;
use crate::signal::peak_of;
use crate::{
    Accent, Capability, Chord, Direction, Guitar, GuitarAttack, GuitarKind, Instrument, Micros,
    Note, Renderer, Sound, Spread,
};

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

/// Without a seed, a hand crosses the strings in the middle of its times.
#[test]
fn strums_in_the_order_of_pitch() {
    let offsets = |attack, direction| {
        let hz = [57.0, 40.0, 64.0, 52.0, 47.0, 59.0].map(hz_of);
        let guitar = Instrument::Guitar(Guitar::default().attack(attack));
        let offsets = Chord::natural_offsets(&guitar, &hz, direction, &[], 0).unwrap();
        offsets.iter().map(|at| at.0).collect::<Vec<_>>()
    };
    assert_eq!(
        offsets(GuitarAttack::Pick, Direction::Rising),
        [29_000, 0, 44_000, 20_500, 11_500, 37_500]
    );
    assert_eq!(
        offsets(GuitarAttack::Pick, Direction::Falling),
        [16_400, 35_200, 0, 23_200, 30_000, 9_200]
    );
    assert_eq!(
        offsets(GuitarAttack::Finger, Direction::Rising),
        [60_000, 0, 100_000, 40_000, 20_000, 80_000]
    );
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

#[test]
fn an_accent_silences_a_note() {
    for (name, kind) in KINDS {
        let cut = |chord: Chord| render(Sound::Chord(chord.accent(Accent::new(0, -10_000.0))));
        let strum = cut(strum(kind, 800));
        assert!(
            strum.iter().all(|s| s.is_finite()) && peak_of(&strum) > 0.1,
            "{name}"
        );
        let alone = Chord::new(guitar(kind), vec![220.0], Micros(800_000));
        assert!(cut(alone).iter().all(|&s| s == 0.0), "{name}");
    }
}

/// A string let go before it slips off finger or pick is not plucked: the
/// touch on it is all that sounds.
#[test]
fn is_silent_before_the_string_slips_off() {
    for (attack, ms) in [(GuitarAttack::Finger, 7), (GuitarAttack::Pick, 1)] {
        let guitar = Instrument::Guitar(Guitar::default().attack(attack));
        let note = Note::new(guitar, 220.0, Micros::from_millis(ms));
        assert!(
            peak_of(&render(Sound::Note(note.clone()))) < 1e-3,
            "{attack:?}"
        );
        assert_eq!(peak_of(&render(Sound::Release(note))), 0.0, "{attack:?}");
    }
}

#[test]
fn strums_alike_in_any_order_of_pitches() {
    let emphases = [-1.0, 0.0, 0.5, 1.0, 0.0, -0.5];
    let chord = |order: [usize; 6]| {
        let mut chord = strum(GuitarKind::FlatTop, 800).emphasis(order.map(|i| emphases[i]).into());
        chord.hz = order.map(|i| hz_of(E_MINOR[i])).into();
        render(Sound::Chord(chord))
    };
    assert_eq!(chord([0, 1, 2, 3, 4, 5]), chord([3, 5, 0, 4, 2, 1]));
}

/// Of a strum as short as the planner renders one, too.
#[test]
fn a_strum_is_let_go_without_a_step() {
    for (name, kind) in KINDS {
        for direction in [Direction::Rising, Direction::Falling] {
            for last in [120, 250] {
                let offsets = (0..6).map(|i| Micros(last * 200 * i)).collect();
                let chord = strum(kind, 580)
                    .direction(direction)
                    .spread(Spread::Offsets(offsets))
                    .accent(Accent::new(5, 12.0));
                let mut renderer = Renderer::new(RATE).unwrap();
                let held = 18_000;
                let strum = renderer
                    .render(&Sound::Chord(chord.clone()))
                    .unwrap()
                    .samples;
                let release = renderer.render_keys_let_go(&chord, held).unwrap();
                let long = Chord {
                    length: Micros(2_000_000),
                    ..chord
                };
                let long = renderer.render(&Sound::Chord(long)).unwrap().samples;
                let off = |a: &[f32], b: &[f32]| {
                    let steps = a.iter().zip(b).take(12).map(|(a, b)| (a - b).abs());
                    steps.fold(0.0, f32::max) / peak_of(&strum) as f32
                };
                let (step, longer) = (
                    off(&release, &strum[held..]),
                    off(&strum[held..], &long[held..]),
                );
                assert!(
                    step < 0.02 && longer < 0.02,
                    "{name} {last}: {step} {longer}"
                );
            }
        }
    }
}
