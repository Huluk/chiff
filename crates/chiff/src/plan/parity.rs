//! The planner against Tontreffer's requests (fixtures/planner.txt): the
//! clips it plans.

use crate::fixtures::{double, fields, int, libm_matches};
use crate::{
    Direction, Event, Guitar, GuitarAttack, GuitarStrings, Harp, Harpsichord, Instrument, Micros,
    Piano, Pitch, Plan, Session, Sound, Style, Track, TrackChord, TrackNote, Tuning, TuningTable,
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

/// The Hz of each clip of `plan`.
fn clip_hz(plan: &Plan) -> Vec<Vec<f64>> {
    plan.clips()
        .iter()
        .map(|clip| match clip.sound() {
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

/// The clips Tontreffer plans: their pitches, and the strums' directions
/// or the layers' gains. Their mix is the formula's (`mix.rs`); the sound
/// of the clips is checked by chiff-similarity.
#[test]
fn plans_as_tontreffer() {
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
        let clips: Vec<_> = body.iter().filter(|l| l[0] == "layer").collect();
        let (session, track) = match head[0] {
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
                            TrackChord::new(keys(l[5]), Micros(int(l[1])), Micros(int(l[2])))
                                .direction(direction(l[3]))
                                .gain_db(double(l[4])),
                        )
                    })
                    .collect();
                let track = Track::new(Instrument::Guitar(guitar), Style::Strums, events)
                    .gain_db(double(head[7]));
                (session, track)
            }
            "note" => {
                let (key, cents) = (int(head[5]) as u8, double(head[6]));
                let pitch = if cents == 0.0 {
                    Pitch::Key(key)
                } else {
                    Pitch::Exact { key, cents }
                };
                let note = TrackNote::new(pitch, Micros(0), Micros(int(head[7])));
                let events = vec![Event::Note(note)];
                (
                    session,
                    Track::new(instrument(head[4]), Style::Single, events),
                )
            }
            _ => {
                let chord = TrackChord::new(keys(head[6]), Micros(0), Micros(int(head[5])));
                let events = vec![Event::Chord(chord)];
                (
                    session,
                    Track::new(instrument(head[4]), Style::Single, events),
                )
            }
        };
        let plan = session.plan(&track).unwrap();
        let want: Vec<Vec<f64>> = clips.iter().map(|l| hz_of(l[1])).collect();
        let got = clip_hz(&plan);
        assert_eq!(got.len(), want.len(), "{name}");
        for (got, want) in got.iter().zip(&want) {
            assert_eq!(got.len(), want.len(), "{name}");
            assert!(
                got.iter().zip(want).all(|(&g, &w)| libm_matches(g, w)),
                "{name}"
            );
        }
        if head[0] == "strum" {
            let directions = plan.clips().iter().map(|clip| match clip.sound() {
                Sound::Chord(chord) => chord.direction,
                _ => unreachable!(),
            });
            let want = clips.iter().map(|l| direction(l[2]));
            assert!(directions.eq(want), "{name}");
        } else {
            assert_eq!(plan.placements().len(), clips.len(), "{name}");
            let gains = plan.placements().iter().map(|p| p.gain);
            let want = clips.iter().map(|l| double(l[2]));
            assert!(gains.zip(want).all(|(g, w)| libm_matches(g, w)), "{name}");
        }
        cases += 1;
    }
    assert_eq!(cases, 11);
}
