use crate::pitch::hz_of;
use crate::signal::peak_of;
use crate::{
    Accent, Capability, Chord, Direction, Guitar, GuitarAttack, GuitarKind, Instrument, Join,
    Micros, Note, PalmMute, Renderer, Run, Sound, Spread, Step,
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

/// An open chord of C is played open whatever A4 the strings are tuned to.
#[test]
fn keeps_its_strings_at_any_a4() {
    for a4 in [392.0, 415.0, 440.0, 466.0] {
        let Instrument::Guitar(guitar) = guitar(GuitarKind::FlatTop).strung_to(a4) else {
            panic!("a guitar")
        };
        let keys = [48.0, 52.0, 55.0, 60.0, 64.0];
        let keys = keys.map(|key| super::key_on(&guitar, hz_of(key) * a4 / 440.0));
        let strings = &super::kind(guitar.kind).strings;
        assert_eq!(super::strings_of(&keys, strings), [1, 2, 3, 4, 5], "{a4}");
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
        let step = Step::note(note.hz, note.length);
        let run = Run::new(note.instrument.clone(), vec![step]);
        assert_eq!(peak_of(&render(Sound::Run(run))), 0.0, "{attack:?}");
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

fn run(kind: GuitarKind, steps: &[(f64, i64, Join)]) -> Vec<f32> {
    let steps = steps
        .iter()
        .map(|&(key, ms, join)| Step::joined(hz_of(key), Micros::from_millis(ms), join));
    render(Sound::Run(Run::new(guitar(kind), steps.collect())))
}

/// The level of `samples` over `count` from `ms` on, in dB.
fn level(samples: &[f32], ms: usize, count: usize) -> f64 {
    let part = &samples[48 * ms..48 * (ms + count)];
    let power = part.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>() / part.len() as f64;
    10.0 * power.log10()
}

/// How strong `samples` are at `key`, over `count` ms from `ms` on.
fn at_key(samples: &[f32], key: f64, ms: usize, count: usize) -> f64 {
    let part = &samples[48 * ms..48 * (ms + count)];
    let (mut re, mut im) = (0.0, 0.0);
    for (i, &x) in part.iter().enumerate() {
        let t = core::f64::consts::TAU * i as f64;
        let (sin, cos) = (t * hz_of(key) / f64::from(RATE)).sin_cos();
        let x = f64::from(x) * (0.5 - 0.5 * (t / part.len() as f64).cos());
        re += x * cos;
        im += x * sin;
    }
    re.hypot(im)
}

/// A run of one note is that note, and plucked anew every note is about as
/// loud.
#[test]
fn plucks_a_run_evenly() {
    for (name, kind) in KINDS {
        let keys = [40.0, 47.0, 52.0, 57.0, 64.0, 71.0, 76.0];
        for key in keys {
            let alone = render(Sound::Note(note(kind, key, 500)));
            let one = run(kind, &[(key, 500, Join::Auto)]);
            assert_eq!(one.len(), 48 * 900);
            let off = level(&one, 0, 400) - level(&alone, 0, 400);
            assert!(off.abs() < 0.5, "{name} {key}: {off}");
        }
        let all = run(kind, &keys.map(|key| (key, 400, Join::Auto)));
        let levels: Vec<f64> = (0..keys.len())
            .map(|i| level(&all, 400 * i + 20, 300))
            .collect();
        let mean = levels.iter().sum::<f64>() / levels.len() as f64;
        for (key, level) in keys.iter().zip(levels) {
            assert!(
                (level - mean).abs() < 2.5,
                "{name} {key}: {level} of {mean}"
            );
        }
    }
}

/// A slur sounds at the new pitch, softer than a pluck, and not as a new one:
/// the string sounds through.
#[test]
fn hammers_on_and_pulls_off() {
    for (name, kind) in KINDS {
        for (from, to) in [(45.0, 47.0), (64.0, 65.0), (67.0, 64.0), (57.0, 55.0)] {
            let of = |join| run(kind, &[(from, 400, Join::Auto), (to, 500, join)]);
            let (slurred, plucked) = (of(Join::Slur), of(Join::Onset(crate::Onset::Natural)));
            let case = format!("{name} {from} to {to}");
            let [new, old] = [to, from].map(|key| at_key(&slurred, key, 430, 200));
            assert!(new > 4.0 * old, "{case}: {new} against {old}");
            let softer = level(&plucked, 420, 200) - level(&slurred, 420, 200);
            assert!((1.0..15.0).contains(&softer), "{case}: {softer} dB");
            let dip = level(&slurred, 380, 10).min(level(&slurred, 420, 10));
            for ms in 390..420 {
                assert!(level(&slurred, ms, 10) > dip - 6.0, "{case} at {ms}");
            }
        }
    }
}

fn muted(kind: GuitarKind, firmness: u8) -> Instrument {
    let palm = PalmMute::percent(firmness);
    Instrument::Guitar(Guitar::default().kind(kind).palm_mute(palm))
}

/// The firmer the palm, the shorter a note, a strum and a run; none starts
/// louder than open.
#[test]
fn a_palm_shortens_and_never_loudens() {
    for (name, kind) in KINDS {
        let sounds: [(&str, &dyn Fn(Instrument) -> Sound); 4] = [
            ("low", &|instrument| {
                let note = note(kind, 40.0, 800);
                Sound::Note(Note { instrument, ..note })
            }),
            ("high", &|instrument| {
                let note = note(kind, 72.0, 800);
                Sound::Note(Note { instrument, ..note })
            }),
            ("strum", &|instrument| {
                let strum = strum(kind, 800);
                Sound::Chord(Chord {
                    instrument,
                    ..strum
                })
            }),
            ("run", &|instrument| {
                let ms = Micros::from_millis;
                let steps = vec![
                    Step::note(hz_of(45.0), ms(400)),
                    Step::joined(hz_of(47.0), ms(400), Join::Slur),
                ];
                Sound::Run(Run::new(instrument, steps))
            }),
        ];
        for (what, sound) in sounds {
            let of = |firmness| render(sound(muted(kind, firmness)));
            let open = of(0);
            let mut before = level(&open, 250, 100);
            for firmness in [10, 50, 75, 100] {
                let muted = of(firmness);
                let case = format!("{name} {what} {firmness} %");
                let left = level(&muted, 250, 100);
                assert!(left < before - 0.5, "{case}: {left} after {before}");
                before = left;
                assert!(peak_of(&muted) < 1.1 * peak_of(&open), "{case}");
                assert!(level(&muted, 0, 60) < level(&open, 0, 60), "{case}");
            }
        }
    }
    assert_eq!(PalmMute::percent(200), PalmMute::FIRM);
}

/// Muted, a release goes on from the very sample the note is held to, too.
#[test]
fn lets_go_under_the_palm_without_a_step() {
    for (name, kind) in KINDS {
        for firmness in [50, 100] {
            let of = |ms| Note {
                instrument: muted(kind, firmness),
                ..note(kind, 43.0, ms)
            };
            let long = render(Sound::Note(of(2_000)));
            let release = render(Sound::Release(of(200)));
            let loud = peak_of(&long) as f32;
            for (i, (a, b)) in release.iter().zip(&long[9_600..]).take(12).enumerate() {
                let off = (a - b).abs() / loud;
                assert!(off < 0.02, "{name} {firmness} sample {i}: {off}");
            }
        }
    }
}

/// Slurs shorter than the finger rests before it plucks, far apart, and one
/// after another.
#[test]
fn slurs_whatever_is_asked() {
    for (_, kind) in KINDS {
        let trill: Vec<_> = (0..40)
            .map(|i| match i {
                0 => (64.0, 5, Join::Auto),
                _ => (64.0 + f64::from(i % 2), 5 + 3 * i64::from(i), Join::Slur),
            })
            .collect();
        for steps in [
            trill,
            vec![(28.0, 1, Join::Auto), (100.0, 1, Join::Slur)],
            vec![(100.0, 300, Join::Auto), (28.0, 300, Join::Slur)],
        ] {
            let samples = run(kind, &steps);
            assert!(samples.iter().all(|x| x.is_finite() && x.abs() <= 0.891));
            assert!(samples.iter().any(|&x| x != 0.0));
            assert!(samples.last().unwrap().abs() < 1e-3);
        }
    }
}
