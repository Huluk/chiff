//! The planner against Tontreffer's requests (fixtures/planner.txt): the
//! clips it plans and their mix by the formula of [`crate::Plan`]; for
//! melodies, the clips and their placements.

use crate::fixtures::{BIT_EXACT, double, fields, int, libm_matches, sound_miss};
use crate::plan::mix::span;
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
            lines.next_if(|line| !["strum", "note", "chord", "melody", "fade"].contains(&line[0]))
        {
            body.push(line);
        }
        if ["melody", "fade"].contains(&head[0]) {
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
/// fast and slow, and a part fading out: each note's layer, by Hz and
/// attack share, and where, how long and how loud it sounds, its entry
/// and its glides.
#[test]
fn plans_melodies_as_tontreffer() {
    let mut lines = fields(PLANNER)
        .skip_while(|line| !["melody", "fade"].contains(&line[0]))
        .peekable();
    let mut cases = 0;
    while let Some(head) = lines.next() {
        let name = format!("{} {}", head[0], head[1]);
        let mut body = Vec::new();
        while let Some(line) = lines.next_if(|line| !["melody", "fade"].contains(&line[0])) {
            body.push(line);
        }
        let events = body
            .iter()
            .filter(|l| l[0] == "mnote")
            .map(|l| {
                let (start, length) = (Micros(int(l[1])), Micros(int(l[2])));
                let note = TrackNote::new(Pitch::Key(int(l[3]) as u8), start, length);
                Event::Note(note.weight(double(l[4])))
            })
            .collect();
        let mut track = Track::new(melody_instrument(head[4]), Style::Melody, events);
        if head[0] == "fade" {
            track = track.fade_out_at(Micros(int(head[5])));
        }
        let session = Session::new(int(head[2]) as u32)
            .unwrap()
            .a4(double(head[3]));
        let plan = session.plan(&track).unwrap();
        let placements = plan.placements();
        if head[0] == "fade" {
            let faded = &body.last().unwrap();
            let fade = plan.fade_out().unwrap();
            let mut starts: Vec<_> = placements.iter().map(|p| p.at).collect();
            starts.dedup();
            let last = placements.iter().map(|p| p.at + p.count as u64).max();
            assert_eq!(
                (fade.from, fade.over, plan.samples(), starts.len()),
                (
                    int(faded[1]) as u64,
                    int(faded[2]) as u64,
                    int(faded[3]) as u64,
                    int(faded[4]) as usize
                ),
                "{name}"
            );
            assert_eq!(last, Some(int(faded[5]) as u64), "{name}");
            cases += 1;
            continue;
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
        // A tongued note going on is the app's one layer, its start
        // crossfaded into its own attack's, and chiff's two placements of
        // one start: its start fading out, its own fading in.
        let mut placed = placements.iter().peekable();
        for (k, want) in places.iter().enumerate() {
            let mut got = placed.next().unwrap();
            let mut level = double(want[5]);
            let mut glides: Vec<_> = match want[9] {
                "-" => Vec::new(),
                glides => glides
                    .split(',')
                    .map(|g| {
                        let g: Vec<_> = g.split(':').collect();
                        (int(g[0]), int(g[1]) as usize, double(g[2]))
                    })
                    .collect(),
            };
            let mut skip = match want[10].split_once(':') {
                Some((from, within)) => Skip::RisingFrom {
                    from: int(from) as usize,
                    within: int(within) as usize,
                },
                None => Skip::At(int(want[6]) as usize),
            };
            let start_only = plan.clips()[got.clip].id().as_str().ends_with("-start-s0");
            if let Some(own) = placed.next_if(|own| start_only && own.at == got.at) {
                let entry = match skip {
                    Skip::RisingFrom { from, .. } => from,
                    Skip::At(_) => 0,
                };
                let (from, over) = (int(head[5]) - entry as i64, int(head[6]) as usize);
                let start: Vec<_> = got.glides.iter().map(|g| (g.at, g.over, g.to)).collect();
                glides.push((from, over, 0.0));
                // Open: the app reads a slurred note going on from where its
                // entry rises through 0, chiff both its placements from the
                // entry's `from`.
                if entry > 0 {
                    skip = Skip::At(entry);
                }
                assert_eq!(
                    (got.skip, got.count, got.fade_out, got.level, start),
                    (skip, from as usize + over, 0, level, glides),
                    "{name}: note {k} start"
                );
                (got, level, glides) = (own, 0.0, vec![(from, over, 1.0)]);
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
        assert!(placed.next().is_none(), "{name}");
        cases += 1;
    }
    assert_eq!(cases, 26);
}
