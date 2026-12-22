//! The planner against Tontreffer's requests (fixtures/planner.txt): the
//! clips it plans and their mix by the formula of [`crate::Plan`]; for
//! melodies, the clips and their placements.

use crate::fixtures::{BIT_EXACT, double, fields, int, libm_matches, sound_miss};
use crate::plan::mix::{self, span};
use crate::plan::rules::as_timed;
use crate::{
    Clarinet, Direction, Event, Flute, Guitar, GuitarAttack, GuitarStrings, Harp, Harpsichord,
    Instrument, Micros, Onset, Piano, Pitch, PlainTone, Plan, Session, Skip, Sound, Style, Track,
    TrackChord, TrackNote, Tuning, TuningTable,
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

/// `plan` rendered and mixed whole.
fn mix(session: &Session, plan: &Plan) -> Vec<f32> {
    let mut renderer = session.renderer();
    let rendered: Vec<Vec<f32>> = plan
        .clips()
        .iter()
        .map(|clip| renderer.render_clip(clip).unwrap().samples)
        .collect();
    let clips: Vec<&[f32]> = rendered.iter().map(Vec::as_slice).collect();
    span(
        plan.placements(),
        plan.fade_out(),
        &clips,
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
        while let Some(line) =
            lines.next_if(|line| !["strum", "note", "chord", "melody", "part"].contains(&line[0]))
        {
            body.push(line);
        }
        if ["melody", "part"].contains(&head[0]) {
            continue;
        }
        let clips: Vec<_> = body.iter().filter(|l| l[0] == "layer").collect();
        let last = body.last().unwrap();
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

fn melody_instrument(name: &str) -> Instrument {
    match name {
        "flute" => Instrument::Flute(Flute::default()),
        "clarinet" => Instrument::Clarinet(Clarinet::default()),
        "tone" => Instrument::PlainTone(PlainTone::default()),
        other => instrument(other),
    }
}

/// Against Tontreffer's `SequenceRequest` of the built-in songs' phrases,
/// fast and slow, of notes after a rest and without weights, and its
/// `TrackRequest` of parts, of the songs and of gaps, repeats, overlaps
/// and slurs, at three speeds and fading out: each note's layer, by Hz and
/// attack share, and where, how long and how loud it sounds, where it is
/// read from and its glides.
#[test]
fn plans_melodies_as_tontreffer() {
    let heads = ["melody", "part"];
    let mut lines = fields(PLANNER)
        .skip_while(|line| !heads.contains(&line[0]))
        .peekable();
    let mut cases = 0;
    while let Some(head) = lines.next() {
        let name = format!("{} {}", head[0], head[1]);
        let mut body = Vec::new();
        while let Some(line) = lines.next_if(|line| !heads.contains(&line[0])) {
            body.push(line);
        }
        let events = body
            .iter()
            .filter(|l| l[0] == "mnote")
            .map(|l| {
                let (start, length) = (Micros(int(l[1])), Micros(int(l[2])));
                let note = TrackNote::new(Pitch::Key(int(l[3]) as u8), start, length);
                Event::Note(match l[4] {
                    "-" => note,
                    weight => note.weight(double(weight)),
                })
            })
            .collect();
        let instrument = match melody_instrument(head[4]) {
            Instrument::Flute(flute) => {
                Instrument::Flute(flute.vibrato(head[7].parse::<f64>().unwrap() / 70.0))
            }
            other => other,
        };
        let part = head[0] == "part";
        let style = if part { Style::Part } else { Style::Melody };
        let mut track = Track::new(instrument, style, events);
        if part {
            track = track.tempo_factor(f64::from_bits(u64::from_str_radix(head[8], 16).unwrap()));
            if head[9] != "-" {
                track = track.fade_out_at(Micros(int(head[9])));
            }
        }
        let session = Session::new(int(head[2]) as u32)
            .unwrap()
            .a4(double(head[3]));
        let plan = session.plan(&track).unwrap();
        let mut renderer = session.renderer();
        let placements = plan.placements();
        if let Some(ends) = body.iter().find(|l| l[0] == "ends") {
            assert_eq!(plan.samples(), int(ends[1]) as u64, "{name}: length");
        }
        let layer = |hz: f64, share: f64| (hz.to_bits(), share.to_bits(), hz);
        let mut want: Vec<_> = body
            .iter()
            .filter(|l| l[0] == "mlayer")
            .map(|l| layer(double(l[1]), double(l[2])))
            .collect();
        let mut got: Vec<_> = plan
            .clips()
            .iter()
            .map(|clip| match clip.sound() {
                Sound::Note(note) => match note.onset {
                    Onset::Natural => layer(note.hz, 1.0),
                    Onset::Tongued { attack_fraction } => layer(note.hz, attack_fraction),
                },
                _ => unreachable!(),
            })
            .collect();
        want.sort_unstable_by_key(|l| (l.0, l.1));
        got.sort_unstable_by_key(|l| (l.0, l.1));
        assert_eq!(got.len(), want.len(), "{name}: layers");
        for (got, want) in got.iter().zip(&want) {
            assert!(
                libm_matches(got.2, want.2) && got.1 == want.1,
                "{name}: layers"
            );
        }
        let places: Vec<_> = body.iter().filter(|l| l[0] == "place").collect();
        for (k, (want, got)) in places.iter().zip(placements).enumerate() {
            let level = double(want[5]);
            let glides: Vec<_> = match want[9] {
                "-" => Vec::new(),
                glides => glides
                    .split(',')
                    .map(|g| {
                        let g: Vec<_> = g.split(':').collect();
                        (int(g[0]), int(g[1]) as usize, double(g[2]))
                    })
                    .collect(),
            };
            let skip = match want[10].split_once(':') {
                Some((from, within)) => Skip::RisingFrom {
                    from: int(from) as usize,
                    within: int(within) as usize,
                },
                None => Skip::At(int(want[6]) as usize),
            };
            // A tongued note going on: the app's one layer of its start
            // crossfaded into its own attack's, chiff's clip of the start
            // going on as that of its own attack.
            if let Some(on) = got.goes_on {
                let start = plan.clips()[got.clip].samples() as i64;
                let (from, over) = (int(head[5]), int(head[6]));
                assert_eq!(
                    (on.from as i64, on.over as i64),
                    (from, over.min(start - from)),
                    "{name}: note {k} goes on"
                );
                let hz = |clip: usize| match plan.clips()[clip].sound() {
                    Sound::Note(note) => (note.hz.to_bits(), note.onset == Onset::Natural),
                    _ => unreachable!(),
                };
                assert_eq!(
                    (hz(on.clip), hz(got.clip).0),
                    ((hz(got.clip).0, true), hz(got.clip).0),
                    "{name}: note {k} goes on as its own attack"
                );
            }
            if let (true, Skip::RisingFrom { .. }) = (BIT_EXACT, got.skip) {
                let mut render =
                    |clip: usize| renderer.render_clip(&plan.clips()[clip]).unwrap().samples;
                let start = render(got.clip);
                let read = match got.goes_on {
                    Some(on) => mix::going_on(&start, &render(on.clip), on),
                    None => start,
                };
                assert_eq!(
                    got.skip.resolve(&read),
                    int(want[6]) as usize,
                    "{name}: note {k} read from"
                );
            }
            let got_glides: Vec<_> = got.glides.iter().map(|g| (g.at, g.over)).collect();
            let want_glides: Vec<_> = glides.iter().map(|g| (g.0, g.1)).collect();
            assert_eq!(
                (got.at, got.count, got.fade_out, got.skip, got_glides),
                (
                    int(want[1]) as u64,
                    int(want[2]) as usize,
                    int(want[3]) as usize,
                    skip,
                    want_glides
                ),
                "{name}: note {k}"
            );
            assert!(
                libm_matches(got.gain, double(want[4]))
                    && libm_matches(got.level, level)
                    && got
                        .glides
                        .iter()
                        .zip(&glides)
                        .all(|(g, w)| libm_matches(g.to, w.2)),
                "{name}: note {k} gain, level and glides"
            );
        }
        assert_eq!(placements.len(), places.len(), "{name}");
        cases += 1;
    }
    assert_eq!(cases, 34);
}

/// Against Tontreffer's timing of a part's gaps and chord window
/// (`TrackRequest`'s `_asTimed`) at tempo factors of songs and runs
/// where dividing and multiplying by the inverse round apart: at an exact
/// half (song 120 bpm, run 116, 250 ms), for each of 15, 30 and 250 ms
/// either way, and at the slowest and fastest tempos.
#[test]
fn times_parts_as_tontreffer() {
    let mut cases = 0;
    for line in fields(PLANNER).filter(|line| line[0] == "timed") {
        let factor = f64::from_bits(u64::from_str_radix(line[1], 16).unwrap());
        assert_eq!(
            as_timed(Micros(int(line[2])), factor),
            Micros(int(line[3])),
            "{line:?}"
        );
        cases += 1;
    }
    assert_eq!(cases, 8);
}
