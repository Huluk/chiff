//! The planner against Tontreffer's requests (fixtures/planner.txt): the
//! layers it plans and their mix by the formula of [`crate::Plan`].

use crate::fixtures::{BIT_EXACT, double, fields, int, libm_matches, sound_miss};
use crate::plan::mix::span;
use crate::{
    Direction, Event, Guitar, GuitarAttack, GuitarStrings, Harp, Harpsichord, Instrument, Micros,
    Part, PartChord, PartNote, Piano, Pitch, Plan, Session, Sound, Texture, Tuning, TuningTable,
};

const PLANNER: &str = include_str!("../../fixtures/planner.txt");

fn instrument(name: &str) -> Instrument {
    match name {
        "piano" => Instrument::Piano(Piano::default()),
        "cembalo" => Instrument::Harpsichord(Harpsichord::default()),
        "guitar" => Instrument::Guitar(Guitar::default()),
        "harp" => Instrument::Harp(Harp::default()),
        other => panic!("no instrument {other}"),
    }
}

fn keys(field: &str) -> Vec<Pitch> {
    field
        .split(',')
        .map(|k| Pitch::Key(k.parse().unwrap()))
        .collect()
}

/// The Hz of each layer of `plan`.
fn layer_hz(plan: &Plan) -> Vec<Vec<f64>> {
    plan.layers()
        .iter()
        .map(|layer| match layer.sound() {
            Sound::Note(note) => vec![note.hz],
            Sound::Chord(chord) => chord.hz.clone(),
            _ => unreachable!(),
        })
        .collect()
}

fn direction(field: &str) -> Direction {
    match field {
        "rising" => Direction::Rising,
        _ => Direction::Falling,
    }
}

fn hz_of(field: &str) -> Vec<f64> {
    field.split(',').map(double).collect()
}

/// `plan` rendered and mixed whole.
fn mix(session: &Session, plan: &Plan) -> Vec<f32> {
    let mut renderer = session.renderer();
    let rendered: Vec<Vec<f32>> = plan
        .layers()
        .iter()
        .map(|layer| renderer.render_layer(layer).unwrap().samples)
        .collect();
    let layers: Vec<&[f32]> = rendered.iter().map(Vec::as_slice).collect();
    span(
        plan.placements(),
        plan.fade_out(),
        &layers,
        0,
        plan.samples(),
    )
}

/// Bit for bit against Tontreffer on the fixtures' platform: strums whole,
/// notes and chords before their release fade.
#[test]
fn plans_and_mixes_as_tontreffer() {
    let mut lines = fields(PLANNER).peekable();
    let mut cases = 0;
    while let Some(head) = lines.next() {
        let name = format!("{} {}", head[0], head[1]);
        let session = Session::new(int(head[2]) as u32)
            .unwrap()
            .a4(double(head[3]));
        let mut body = Vec::new();
        while let Some(line) = lines.next_if(|line| !["strum", "note", "chord"].contains(&line[0]))
        {
            body.push(line);
        }
        let layers: Vec<_> = body.iter().filter(|l| l[0] == "layer").collect();
        let last = body.last().unwrap();
        let (session, part) = match head[0] {
            "strum" => {
                let strings = match head[4] {
                    "steel" => GuitarStrings::Steel,
                    _ => GuitarStrings::Nylon,
                };
                let mut guitar = Guitar::default().strings(strings);
                match head[5] {
                    "pick" => guitar = guitar.attack(GuitarAttack::Pick),
                    "finger" => guitar = guitar.attack(GuitarAttack::Finger),
                    _ => {}
                }
                let session = match head[6] {
                    "equal" => session,
                    offsets => {
                        let offsets: Vec<f64> = hz_of(offsets);
                        session.tuning(Tuning::Table(TuningTable::twelve(
                            offsets.try_into().unwrap(),
                        )))
                    }
                };
                let events = body
                    .iter()
                    .filter(|l| l[0] == "event")
                    .map(|l| {
                        Event::Chord(
                            PartChord::new(keys(l[5]), Micros(int(l[1])), Micros(int(l[2])))
                                .direction(direction(l[3]))
                                .gain_db(double(l[4])),
                        )
                    })
                    .collect();
                let part = Part::new(Instrument::Guitar(guitar), Texture::Strums, events)
                    .gain_db(double(head[7]));
                (session, part)
            }
            "note" => {
                let (key, cents) = (int(head[5]) as u8, double(head[6]));
                let pitch = if cents == 0.0 {
                    Pitch::Key(key)
                } else {
                    Pitch::Exact { key, cents }
                };
                let note = PartNote::new(pitch, Micros(0), Micros(int(head[7])));
                let events = vec![Event::Note(note)];
                (
                    session,
                    Part::new(instrument(head[4]), Texture::Alone, events),
                )
            }
            _ => {
                let chord = PartChord::new(keys(head[6]), Micros(0), Micros(int(head[5])));
                let events = vec![Event::Chord(chord)];
                (
                    session,
                    Part::new(instrument(head[4]), Texture::Alone, events),
                )
            }
        };
        let plan = session.plan(&part).unwrap();
        let want: Vec<Vec<f64>> = layers.iter().map(|l| hz_of(l[1])).collect();
        let got = layer_hz(&plan);
        assert_eq!(got.len(), want.len(), "{name}");
        for (got, want) in got.iter().zip(&want) {
            assert_eq!(got.len(), want.len(), "{name}");
            assert!(
                got.iter().zip(want).all(|(&g, &w)| libm_matches(g, w)),
                "{name}"
            );
        }
        if head[0] == "strum" {
            let directions = plan.layers().iter().map(|layer| match layer.sound() {
                Sound::Chord(chord) => chord.direction,
                _ => unreachable!(),
            });
            let want = layers.iter().map(|l| direction(l[2]));
            assert!(directions.eq(want), "{name}");
        } else {
            assert_eq!(plan.placements().len(), layers.len(), "{name}");
            let gains = plan.placements().iter().map(|p| p.gain);
            let want = layers.iter().map(|l| double(l[2]));
            assert!(gains.zip(want).all(|(g, w)| libm_matches(g, w)), "{name}");
        }
        cases += 1;
        if !BIT_EXACT {
            continue;
        }
        let mixed = mix(&session, &plan);
        let got = match last[0] {
            "mix" => &mixed[..],
            _ => &mixed[..int(last[1]) as usize],
        };
        assert_eq!(sound_miss(got, "hashed", &last[1..]), None, "{name}");
    }
    assert_eq!(cases, 11);
}
