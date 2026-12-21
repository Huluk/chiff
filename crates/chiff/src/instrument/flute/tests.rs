use crate::fixtures::{BIT_EXACT, double, fields, int, sound_miss};
use crate::{
    Flute, FluteKind, FluteSound, Instrument, Join, Micros, Note, Onset, Renderer, Run, Sound, Step,
};

const FLUTE: &str = include_str!("fixtures.txt");
const VIBRATO: &str = include_str!("vibrato.txt");

fn flute(sound: &str, vibrato: Option<f64>) -> Instrument {
    let sound = match sound {
        "blend" => FluteSound::Blend,
        "bass" => FluteSound::Only(FluteKind::Bass),
        "alto" => FluteSound::Only(FluteKind::Alto),
        "concert" => FluteSound::Only(FluteKind::Concert),
        "piccolo" => FluteSound::Only(FluteKind::Piccolo),
        other => panic!("unknown sound {other}"),
    };
    let flute = Flute::default().sound(sound);
    Instrument::Flute(match vibrato {
        Some(share) => flute.vibrato(share),
        None => flute,
    })
}

/// The sound of a fixture line played with `vibrato`, the default if
/// none, and where its samples start.
fn sound_of(line: &[&str], vibrato: Option<f64>) -> (u32, Sound, usize) {
    let rate = int(line[1]) as u32;
    match line[0] {
        "note" => {
            let share = double(line[6]);
            let onset = if share == 1.0 {
                Onset::Natural
            } else {
                Onset::Tongued {
                    attack_fraction: share,
                }
            };
            let note = Note::new(
                flute(line[5], vibrato),
                double(line[2]),
                Micros(int(line[3])),
            )
            .seed(line[4].parse().unwrap())
            .onset(onset);
            (rate, Sound::Note(note), 7)
        }
        "run" => {
            let steps = line[4]
                .split(',')
                .map(|step| {
                    let (hz, micros) = step.split_once(':').unwrap();
                    let length = Micros(int(micros));
                    match hz {
                        "rest" => Step::rest(length),
                        hz => Step::note(double(hz), length),
                    }
                })
                .collect();
            let run = Run::new(flute(line[3], vibrato), steps).seed(line[2].parse().unwrap());
            (rate, Sound::Run(run), 5)
        }
        other => panic!("unknown line {other}"),
    }
}

/// Renders the lines of `fixtures`, each led by its vibrato's share if
/// `led`, else at the default, and returns how many it checked and
/// where they missed: bit for bit
/// against Tontreffer on the fixtures' platform (named in their header).
/// Elsewhere each sample of the lines stored in full is within 2^-20 of
/// Tontreffer's, and the hashed lines are skipped.
fn check(fixtures: &str, led: bool) -> (usize, Vec<String>) {
    let mut checked = 0;
    let mut misses = Vec::new();
    for fields in fields(fixtures) {
        let (vibrato, line) = match led {
            false => (None, &fields[..]),
            true => (Some(double(fields[0])), &fields[1..]),
        };
        let (rate, sound, from) = sound_of(line, vibrato);
        let kind = line[from];
        if !BIT_EXACT && kind != "full" {
            continue;
        }
        let got = Renderer::new(rate).unwrap().render(&sound).unwrap().samples;
        if let Some(miss) = sound_miss(&got, kind, &line[from + 1..]) {
            misses.push(format!("{}: {miss}", fields[..from + 1].join(" ")));
        }
        checked += 1;
    }
    (checked, misses)
}

#[test]
fn sounds_as_dart() {
    let (checked, misses) = check(FLUTE, false);
    assert!(misses.is_empty(), "{}", misses.join("\n"));
    assert_eq!(checked, if BIT_EXACT { 76 } else { 8 });
}

/// Notes and runs at shares of the strong vibrato, Tontreffer's levels
/// and one between, blended and alone, tongued, short and long, as
/// Tontreffer plays them; the strong one, the default, is in
/// `fixtures.txt`.
#[test]
fn vibrates_as_dart() {
    let (checked, misses) = check(VIBRATO, true);
    assert!(misses.is_empty(), "{}", misses.join("\n"));
    assert_eq!(checked, if BIT_EXACT { 69 } else { 0 });
}

/// Joins beyond Tontreffer's runs: an explicit join stands for what Auto
/// chooses, and Auto never slurs across a rest, however short.
#[test]
fn joins_as_the_steps_say() {
    let render = |steps: Vec<Step>| {
        let run = Run::new(Instrument::Flute(Flute::default()), steps);
        Renderer::new(8000)
            .unwrap()
            .render(&Sound::Run(run))
            .unwrap()
            .samples
    };
    let ms = Micros::from_millis;
    let (a, b) = (440.0, 494.0);
    let joined = |join| vec![Step::note(a, ms(300)), Step::joined(b, ms(100), join)];
    let slurred = render(joined(Join::Auto));
    assert_eq!(slurred, render(joined(Join::Slur)));
    assert_ne!(slurred, render(joined(Join::Onset(Onset::Natural))));
    let tongued = |join| vec![Step::note(a, ms(300)), Step::joined(b, ms(300), join)];
    assert_eq!(
        render(tongued(Join::Auto)),
        render(tongued(Join::Onset(Onset::Tongued {
            attack_fraction: 0.45
        })))
    );
    let rested = |rest| {
        let steps = vec![
            Step::note(a, ms(100)),
            Step::rest(ms(rest)),
            Step::note(b, ms(100)),
        ];
        render(steps)[800..800 + 8 * rest as usize]
            .iter()
            .any(|&s| s != 0.0)
    };
    for rest in [1, 15, 16, 249] {
        assert!(!rested(rest), "slurred across a rest of {rest} ms");
    }
}
