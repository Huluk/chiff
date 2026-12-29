//! The planner's organ tracks, with the stops given: the styles it plans,
//! a melody as the organ's run of the same notes, each note on its
//! written key, and Tontreffer's notes and melodies (`planner.txt`).

use chiff::testing::{Skip, plan_of, render_clip};
use chiff::{
    Error, Event, Hand, Instrument, Join, Lead, Micros, Note, NoteEnd, Onset, Organ, OrganTouch,
    Ornament, Part, Pitch, Registration, Run, Session, Sound, Step, Style, Timeline, Track,
    TrackChord, TrackNote, Tuning, TuningTable, play_ornaments,
};

mod common;

fn session(rate: u32, a4: f64) -> Session {
    Session::new(rate)
        .unwrap()
        .a4(a4)
        .with_data(chiff_organ::data())
}

fn organ(registration: Registration, touch: OrganTouch) -> Instrument {
    Instrument::Organ(Organ::default().registration(registration).touch(touch))
}

fn ms(ms: i64) -> Micros {
    Micros::from_millis(ms)
}

/// The Hz of a clip, from its id.
fn clip_hz(id: &str) -> f64 {
    let at = id.find("-n-").expect("a note") + 3;
    f64::from_bits(u64::from_str_radix(&id[at..at + 16], 16).unwrap())
}

/// The Hz `session` gives `pitch`.
fn hz(session: &Session, pitch: Pitch) -> f64 {
    let note = Event::Note(TrackNote::new(pitch, Micros(0), ms(100)));
    let track = Track::new(
        organ(Registration::SOFT, OrganTouch::Legato),
        Style::Single,
        vec![note],
    );
    clip_hz(plan_of(session, &track).unwrap().clips()[0].id().as_str())
}

/// `track` as a timeline plays it.
fn mix(session: &Session, track: &Track) -> Vec<f32> {
    let mut timeline = Timeline::new(session.sample_rate()).unwrap().unlimited();
    timeline.add(Part::track(session, track).unwrap()).unwrap();
    while timeline.render_next(0).unwrap() {}
    let mut out = vec![0.0; timeline.samples() as usize];
    timeline.mixer().fill(&mut out);
    out
}

/// A pipe held on through the next chord does not speak anew there; the others
/// do, each as late as its pipes.
#[test]
fn hears_a_pipe_held_on() {
    let organ = organ(Registration::LIGHT, OrganTouch::Legato);
    let session = session(48_000, 440.0);
    let chord = |keys: [u8; 3], start| {
        let pitches = keys.map(Pitch::Key).to_vec();
        Event::Chord(TrackChord::new(pitches, ms(start), ms(500)))
    };
    let events = vec![chord([60, 64, 67], 0), chord([60, 65, 69], 500)];
    let track = Track::new(organ.clone(), Style::Harmony(Lead::Highest), events);
    let heard = session.attack_points(&track).unwrap();
    let speaks = |key: u8| {
        let hz = hz(&session, Pitch::Key(key));
        let note = Note::new(organ.clone(), hz, ms(500)).key(key);
        session.renderer().attack_point(&note).unwrap().0
    };
    let listed: Vec<_> = heard
        .iter()
        .map(|n| (n.event, n.note, n.at.0, n.attacked))
        .collect();
    let expected = [
        (0, 0, speaks(60), true),
        (0, 1, speaks(64), true),
        (0, 2, speaks(67), true),
        (1, 0, 500_000, false),
        (1, 1, 500_000 + speaks(65), true),
        (1, 2, 500_000 + speaks(69), true),
    ];
    assert_eq!(listed, expected);

    // Without the organ's data there is no saying.
    let without = Session::new(48_000).unwrap().attack_points(&track);
    assert!(matches!(without, Err(Error::MissingData(_))), "{without:?}");
}

#[test]
fn plans_the_organ_alone_and_in_melodies() {
    let light = organ(Registration::LIGHT, OrganTouch::Legato);
    let note =
        |key, start, length| Event::Note(TrackNote::new(Pitch::Key(key), ms(start), ms(length)));
    let chord = Event::Chord(TrackChord::new(
        vec![Pitch::Key(60), Pitch::Key(64)],
        Micros(0),
        ms(500),
    ));
    // At 16 kHz the Principal 8' of LIGHT sounds up to 8 kHz: B8 (119)
    // past C7, not C9 (120), where no rank sounds.
    let cases = [
        (Style::Single, vec![note(60, 0, 500)], Ok((1, 1))),
        (Style::Single, vec![chord.clone()], Ok((1, 1))),
        (Style::Single, vec![note(119, 0, 500)], Ok((1, 1))),
        (
            Style::Melody,
            vec![note(60, 0, 300), note(62, 300, 300), note(60, 600, 300)],
            Ok((2, 3)),
        ),
        (
            Style::Melody,
            vec![note(28, 0, 300), note(119, 300, 300), note(120, 600, 300)],
            Err(Error::InvalidPitch {
                hz: hz(&session(48_000, 440.0), Pitch::Key(120)),
                at: Some(2),
            }),
        ),
        (
            Style::Melody,
            vec![chord],
            Err(Error::InvalidEvent { at: 0 }),
        ),
    ];
    for (style, events, want) in cases {
        let track = Track::new(light.clone(), style.clone(), events);
        let got = plan_of(&session(16_000, 440.0), &track)
            .map(|plan| (plan.clips().len(), plan.placements().len()));
        assert_eq!(got, want, "{style:?}");
    }
}

#[test]
fn plans_a_melody_as_its_run() {
    // Some(key) or a rest, and its length in ms.
    type Notes = &'static [(Option<u8>, i64)];
    let cases: [(u32, f64, Registration, Notes); 6] = [
        (
            44_100,
            440.0,
            Registration::LIGHT,
            &[
                (Some(28), 300),
                (Some(60), 400),
                (Some(62), 400),
                (Some(64), 400),
                (Some(65), 800),
                (Some(97), 300),
            ],
        ),
        (
            44_100,
            440.0,
            Registration::TRUMPET,
            &[
                (Some(69), 100),
                (Some(69), 100),
                (Some(69), 40),
                (Some(69), 30),
                (Some(71), 400),
            ],
        ),
        (
            48_000,
            440.0,
            Registration::PLENUM,
            &[(Some(48), 2500), (Some(50), 400), (Some(50), 400)],
        ),
        (
            44_100,
            440.0,
            Registration::SOFT,
            &[
                (Some(72), 300),
                (None, 300),
                (Some(72), 300),
                (Some(74), 300),
                (None, 200),
            ],
        ),
        (
            44_100,
            415.0,
            Registration::BRIGHT,
            &[
                (Some(72), 300),
                (Some(73), 300),
                (Some(73), 300),
                (Some(84), 600),
            ],
        ),
        (
            8_000,
            440.0,
            Registration::SOFT,
            &[(Some(60), 59_950), (Some(62), 30)],
        ),
    ];
    for touch in [OrganTouch::Legato, OrganTouch::Detached] {
        for &(rate, a4, registration, notes) in &cases {
            let session = session(rate, a4);
            let instrument = organ(registration, touch);
            let (mut events, mut naturals, mut steps, mut at) =
                (Vec::new(), Vec::new(), Vec::new(), 0);
            for &(key, length) in notes {
                if let Some(key) = key {
                    let pitch = Pitch::Key(key);
                    let note = TrackNote::new(pitch, ms(at), ms(length));
                    naturals.push(Event::Note(note.clone().join(Join::Onset(Onset::Natural))));
                    events.push(Event::Note(note));
                    steps.push(Step::note(hz(&session, pitch), ms(length)).key(key));
                } else {
                    steps.push(Step::rest(ms(length)));
                }
                at += length;
            }
            let name = format!("{touch:?} {rate} {a4} {registration:?} {notes:?}");
            let track = Track::new(instrument.clone(), Style::Melody, events).seed(7);
            let plan = plan_of(&session, &track).unwrap();
            let natural = Track::new(instrument.clone(), Style::Melody, naturals).seed(7);
            assert_eq!(plan_of(&session, &natural).unwrap(), plan, "{name}");
            let mixed = mix(&session, &track);
            let run = Sound::Run(Run::new(instrument, steps).seed(7));
            let run = session.renderer().render(&run).unwrap().samples;
            let (same, after) = run.split_at(mixed.len());
            assert!(after.iter().all(|&s| s == 0.0), "{name}");
            let bits = |s: &[f32]| s.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
            assert!(bits(&mixed) == bits(same), "{name}");
        }
    }
}

/// A pipe is as loud in an ornament as before it, and held up to the next whatever
/// the touch: a short note would else end before it speaks.
#[test]
fn plays_ornaments_legato_and_even() {
    let session = session(48_000, 440.0);
    for style in [Style::Melody, Style::Harmony(Lead::Highest)] {
        for ornament in [Ornament::Trill, Ornament::Cut, Ornament::LeanAbove] {
            let played = |touch| {
                let note = |key, start| {
                    let note = TrackNote::new(Pitch::Key(key), ms(start), ms(600));
                    Event::Note(note.weight(0.15))
                };
                let events = vec![note(69, 0), note(74, 600)];
                let track = Track::new(organ(Registration::LIGHT, touch), style.clone(), events);
                let track = play_ornaments(track, &[(1, ornament)], None);
                let plan = plan_of(&session, &track).unwrap();
                let placed = plan.placements().iter();
                let mut placed: Vec<_> = placed
                    .map(|p| (p.at, p.count, p.fade_out, p.gain * p.level))
                    .collect();
                placed.sort_by_key(|p| p.0);
                // Neither the note before nor the one held at the end.
                placed[1..placed.len() - 1].to_vec()
            };
            let legato = played(OrganTouch::Legato);
            assert!(!legato.is_empty() && legato.iter().all(|p| p.3 == 1.0));
            assert_eq!(played(OrganTouch::Detached), legato);
            assert_eq!(played(OrganTouch::Articulated), legato);
        }
    }
}

/// Clips of one id are one sound, up to where the shorter fades out,
/// however short.
#[test]
fn begins_a_longer_clip_as_a_shorter_one() {
    let session = session(44_100, 440.0);
    let mut renderer = session.renderer();
    let mut clip = |stops, keys: &[u8], length| {
        let organ = organ(stops, OrganTouch::Legato);
        let pitches: Vec<Pitch> = keys.iter().map(|&key| Pitch::Key(key)).collect();
        let event = match pitches[..] {
            [pitch] => Event::Note(TrackNote::new(pitch, Micros(0), ms(length))),
            _ => Event::Chord(TrackChord::new(pitches, Micros(0), ms(length))),
        };
        let track = Track::new(organ, Style::Single, vec![event]).note_end(NoteEnd::Fade);
        let plan = plan_of(&session, &track).unwrap();
        let clip = &plan.clips()[0];
        let samples = render_clip(&mut renderer, clip).unwrap().samples;
        (clip.id().clone(), samples)
    };
    for stops in [
        Registration::LIGHT,
        Registration::PLENUM,
        Registration::TRUMPET,
    ] {
        for keys in [&[36][..], &[60], &[84], &[60, 64, 67]] {
            let (id, long) = clip(stops, keys, 4000);
            for length in [20, 150, 600, 1480, 2100] {
                let (short_id, short) = clip(stops, keys, length);
                assert_eq!(short_id, id);
                assert!(short.len() < long.len());
                let held = short.len() - 44_100 * 80 / 1000;
                assert!(short[..held] == long[..held], "{id:?} {length}");
            }
        }
    }
}

#[test]
fn plays_each_note_on_its_written_key() {
    // At A4 = 415 Hz the key nearest C♯5's pitch at 440 Hz is C5: played
    // on C♯5 (73), the Superoctave breaks back, as it does not on C5.
    let session = session(44_100, 415.0);
    let bright = organ(Registration::BRIGHT, OrganTouch::Legato);
    let c_sharp = Pitch::Key(73);
    let hz = hz(&session, c_sharp);
    let alone = Event::Note(TrackNote::new(c_sharp, Micros(0), ms(400)));
    let plan = plan_of(
        &session,
        &Track::new(bright.clone(), Style::Single, vec![alone]),
    )
    .unwrap();
    let mut renderer = session.renderer();
    let clip = render_clip(&mut renderer, &plan.clips()[0])
        .unwrap()
        .samples;
    let mut note = |key: Option<u8>| {
        let note = Note::new(bright.clone(), hz, ms(400));
        let note = key.map_or(note.clone(), |key| note.key(key));
        let note = renderer.render(&Sound::Note(note)).unwrap();
        note.samples[..note.held].to_vec()
    };
    let held = note(Some(73));
    assert!(plan.clips()[0].id().as_str().contains("-k73-"));
    assert_eq!(clip[..held.len()], held);
    assert_ne!(clip[..held.len()], note(None));
}

const PLANNER: &str = include_str!("planner.txt");

/// Whether `got` is `want` but for the last bits, which libm decides.
fn near(got: f64, want: f64) -> bool {
    (got - want).abs() <= want * 1e-12
}

fn bits(field: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(field, 16).expect("hex"))
}

fn registration(field: &str) -> Registration {
    const NAMES: [&str; 8] = [
        "gedackt8",
        "principal8",
        "octave4",
        "quint2_3",
        "superoctave2",
        "mixture4",
        "trumpet8",
        "oboe8",
    ];
    common::registration(field, &NAMES)
}

/// Notes alone and melodies at A4 = 440 Hz (`planner.txt`): the Hz of each
/// clip.
#[test]
fn plans_as_expected() {
    let lines: Vec<Vec<&str>> = PLANNER
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.split(' ').collect())
        .collect();
    let mut cases = 0;
    let mut at = 0;
    while at < lines.len() {
        let head = &lines[at];
        let body: Vec<&Vec<&str>> = lines[at + 1..]
            .iter()
            .take_while(|l| !["note", "melody", "accented", "harmony"].contains(&l[0]))
            .collect();
        at += 1 + body.len();
        if ["accented", "harmony"].contains(&head[0]) {
            continue;
        }
        let name = format!("{} {}", head[0], head[1]);
        let mut session = session(head[2].parse().unwrap(), bits(head[3]));
        let (style, touch, events) = match head[0] {
            "note" => {
                let (key, cents) = (head[5].parse().unwrap(), bits(head[6]));
                let pitch = if cents == 0.0 {
                    Pitch::Key(key)
                } else {
                    Pitch::Exact { key, cents }
                };
                let length = Micros(head[7].parse().unwrap());
                let note = Event::Note(TrackNote::new(pitch, Micros(0), length));
                (Style::Single, OrganTouch::Legato, vec![note])
            }
            _ => {
                if head[6] != "equal" {
                    let offsets: Vec<f64> = head[6].split(',').map(bits).collect();
                    let table = TuningTable::twelve(offsets.try_into().unwrap());
                    session = session.tuning(Tuning::Table(table));
                }
                let touch = match head[5] {
                    "legato" => OrganTouch::Legato,
                    _ => OrganTouch::Detached,
                };
                let events = body
                    .iter()
                    .filter(|l| l[0] == "event")
                    .map(|l| {
                        let pitch = Pitch::Key(l[3].parse().unwrap());
                        let (start, length) = (l[1].parse().unwrap(), l[2].parse().unwrap());
                        Event::Note(TrackNote::new(pitch, Micros(start), Micros(length)))
                    })
                    .collect();
                (Style::Melody, touch, events)
            }
        };
        let instrument = organ(registration(head[4]), touch);
        let plan = plan_of(&session, &Track::new(instrument, style, events)).unwrap();
        let want: Vec<f64> = body
            .iter()
            .filter(|l| l[0] == "layer")
            .map(|l| bits(l[1]))
            .collect();
        let got: Vec<f64> = plan
            .clips()
            .iter()
            .map(|c| clip_hz(c.id().as_str()))
            .collect();
        assert_eq!(got.len(), want.len(), "{name}");
        for (&got, &want) in got.iter().zip(&want) {
            assert!(near(got, want), "{name}: {got} against {want}");
        }
        assert!(plan.placements().iter().all(|p| p.gain == 1.0), "{name}");
        cases += 1;
    }
    assert_eq!(cases, 11);
}

/// Melodies with weights (`planner.txt`): late
/// downbeats, a unit of value for each section and weak beats held short,
/// in each touch: the Hz of each clip, each placement.
#[test]
fn accents_melodies_as_expected() {
    let lines: Vec<Vec<&str>> = PLANNER
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.split(' ').collect())
        .collect();
    let int = |field: &str| field.parse::<i64>().unwrap();
    let mut cases = 0;
    for (at, head) in lines.iter().enumerate() {
        if head[0] != "accented" {
            continue;
        }
        let body: Vec<&Vec<&str>> = lines[at + 1..]
            .iter()
            .take_while(|l| !["accented", "harmony"].contains(&l[0]))
            .collect();
        let of = |kind: &'static str| body.iter().filter(move |l| l[0] == kind);
        let name = head[1];
        let session = session(head[2].parse().unwrap(), bits(head[3]));
        let touch = match head[5] {
            "legato" => OrganTouch::Legato,
            "articulated" => OrganTouch::Articulated,
            _ => OrganTouch::Detached,
        };
        let events = of("event")
            .map(|l| {
                let pitch = Pitch::Key(l[3].parse().unwrap());
                let note = TrackNote::new(pitch, Micros(int(l[1])), Micros(int(l[2])));
                Event::Note(note.weight(bits(l[4])))
            })
            .collect();
        let mut track = Track::new(organ(registration(head[4]), touch), Style::Melody, events)
            .note_end(NoteEnd::Fade);
        if head[6] != "-" {
            track = track.sections(head[6].split(',').map(|s| Micros(int(s))).collect());
        }
        let plan = plan_of(&session, &track).unwrap();
        let hz = |clip: usize| clip_hz(plan.clips()[clip].id().as_str());
        assert_eq!(plan.clips().len(), of("layer").count(), "{name}");
        for (k, l) in of("layer").enumerate() {
            assert!(near(hz(k), bits(l[1])), "{name}: {} of {l:?}", hz(k));
        }
        assert_eq!(plan.placements().len(), of("place").count(), "{name}");
        for (p, l) in plan.placements().iter().zip(of("place")) {
            let got = (p.at as i64, p.count as i64, p.fade_out as i64);
            assert_eq!(got, (int(l[1]), int(l[2]), int(l[3])), "{name}: {l:?}");
            assert!(near(hz(p.clip), bits(l[4])), "{name}: {l:?}");
            assert_eq!((p.gain, p.level, p.skip), (1.0, 1.0, Skip::At(0)), "{name}");
            assert!(p.glides.is_empty() && p.goes_on.is_none(), "{name}");
        }
        cases += 1;
    }
    assert_eq!(cases, 11);
}

/// What `planner.txt` does not show: a note without a weight is on time
/// and legato where articulated, a note alone late only after a rest, the
/// sections taken in any order.
#[test]
fn accents_melodies_by_their_weights_alone() {
    let session = session(48_000, 440.0);
    let note = |key, start, length| TrackNote::new(Pitch::Key(key), ms(start), ms(length));
    let plan = |touch, notes: &[TrackNote], sections: &[i64]| {
        let events = notes.iter().cloned().map(Event::Note).collect();
        let track = Track::new(organ(Registration::LIGHT, touch), Style::Melody, events)
            .sections(sections.iter().map(|&at| ms(at)).collect());
        plan_of(&session, &track).unwrap()
    };
    let plain = [note(60, 0, 400), note(62, 400, 200), note(62, 600, 200)];
    assert_eq!(
        plan(OrganTouch::Articulated, &plain, &[]).placements(),
        plan(OrganTouch::Legato, &plain, &[]).placements()
    );
    let alone = |start| {
        let notes = [note(60, start, 600).weight(1.0)];
        let plan = plan(OrganTouch::Legato, &notes, &[]);
        let p = &plan.placements()[0];
        (p.at, p.count)
    };
    assert_eq!(alone(0), (0, 28_800 + 3840));
    assert_eq!(alone(100), (6_240, 27_360 + 3840));
    let repeats = [
        note(60, 0, 1000),
        note(60, 1000, 1000),
        note(60, 2000, 200),
        note(60, 2200, 200),
        note(60, 2400, 800),
        note(60, 3200, 800),
    ];
    let sectioned = plan(OrganTouch::Legato, &repeats, &[2000, 2400]);
    assert_eq!(plan(OrganTouch::Legato, &repeats, &[2400, 2000]), sectioned);
    let counts: Vec<_> = sectioned.placements().iter().map(|p| p.count).collect();
    assert_eq!(counts, [24_000, 24_000, 4_800, 4_800, 19_200, 42_240]);
}

/// Harmonies (`planner.txt`): block chords
/// of a built-in song, legato, articulated and detached, its
/// chord reference, and two hands with a sung line, a metre change and
/// shared notes held, in each touch and faster, and one hand alone: the Hz
/// of each clip and each placement.
#[test]
fn plans_harmony_as_expected() {
    let lines: Vec<Vec<&str>> = PLANNER
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.split(' ').collect())
        .skip_while(|l: &Vec<&str>| l[0] != "harmony")
        .collect();
    let mut cases = 0;
    let mut at = 0;
    while at < lines.len() {
        let head = &lines[at];
        let body: Vec<&Vec<&str>> = lines[at + 1..]
            .iter()
            .take_while(|l| l[0] != "harmony")
            .collect();
        at += 1 + body.len();
        let name = head[1];
        let session = session(head[2].parse().unwrap(), bits(head[3]));
        let int = |field: &str| field.parse::<i64>().unwrap();
        let events = body
            .iter()
            .filter(|l| l[0] == "hnote")
            .map(|l| {
                let note = TrackNote::new(
                    Pitch::Key(l[3].parse().unwrap()),
                    Micros(int(l[1])),
                    Micros(int(l[2])),
                )
                .weight(bits(l[4]))
                .hand(if l[5] == "l" {
                    Hand::Lower
                } else {
                    Hand::Upper
                });
                Event::Note(note)
            })
            .collect();
        let lead = match head[8] {
            "none" => Lead::None,
            "highest" => Lead::Highest,
            _ => Lead::Given(
                body.iter()
                    .filter(|l| l[0] == "sung")
                    .map(|l| (Micros(int(l[1])), Pitch::Key(l[2].parse().unwrap())))
                    .collect(),
            ),
        };
        let touch = match head[11] {
            "legato" => OrganTouch::Legato,
            "articulated" => OrganTouch::Articulated,
            _ => OrganTouch::Detached,
        };
        let mut track = Track::new(
            organ(registration(head[12]), touch),
            Style::Harmony(lead),
            events,
        )
        .tempo_factor(f64::from_bits(u64::from_str_radix(head[9], 16).unwrap()))
        .note_end(NoteEnd::Fade);
        if head[10] != "-" {
            track = track.fade_out_at(Micros(int(head[10])));
        }
        if head[13] != "-" {
            track = track.sections(head[13].split(',').map(|s| Micros(int(s))).collect());
        }
        assert_eq!(head[14], "equal");
        let plan = plan_of(&session, &track).unwrap();
        if name == "organ_hands_legato" {
            let mut shuffled = track.events.clone();
            shuffled.sort_by_key(|event| match event {
                Event::Note(note) => std::cmp::Reverse(note.start),
                _ => unreachable!(),
            });
            let sectioned = |events, sections: [i64; 2]| {
                let mut track = track.clone().sections(sections.map(ms).to_vec());
                track.events = events;
                plan_of(&session, &track).unwrap()
            };
            assert_eq!(
                sectioned(shuffled, [1800, 900]),
                sectioned(track.events.clone(), [900, 1800]),
                "{name}: in any order"
            );
        }
        let ends = body.iter().find(|l| l[0] == "ends").unwrap();
        // A plan ends with its last sound, the app's part with its last
        // note: a detached one sounds 0.8 of it, an articulated weak one
        // less.
        let ends = int(ends[1]) as usize;
        match touch {
            OrganTouch::Legato => assert_eq!(plan.samples() as usize, ends, "{name}: length"),
            _ => assert!(plan.samples() as usize <= ends, "{name}: length"),
        }
        let mut want: Vec<u64> = body
            .iter()
            .filter(|l| l[0] == "hlayer")
            .map(|l| bits(l[1]).to_bits())
            .collect();
        let hz = |clip: usize| clip_hz(plan.clips()[clip].id().as_str()).to_bits();
        let mut got: Vec<u64> = (0..plan.clips().len()).map(hz).collect();
        want.sort_unstable();
        got.sort_unstable();
        assert_eq!(got, want, "{name}: layers");
        // Tontreffer holds a note for 20 s at most and strikes these again.
        if matches!(
            name,
            "organ_frereJacques_slow_chords" | "organ_frereJacques_slow_chords_articulated"
        ) {
            let held: Vec<_> = plan.placements().iter().map(|p| (p.at, p.count)).collect();
            assert_eq!(held, [(0, 1_114_286); 4], "{name}: held on");
            cases += 1;
            continue;
        }
        type Placed = (u64, u64, usize, usize, u64, usize, Vec<(i64, usize, u64)>);
        let mut want: Vec<Placed> = body
            .iter()
            .filter(|l| l[0] == "place")
            .map(|l| {
                assert_eq!(bits(l[4]), 1.0, "{name}: gain");
                let glides = match l[9] {
                    "-" => Vec::new(),
                    glides => glides
                        .split(',')
                        .map(|g| {
                            let g: Vec<_> = g.split(':').collect();
                            (int(g[0]), int(g[1]) as usize, bits(g[2]).to_bits())
                        })
                        .collect(),
                };
                let at = int(l[1]) as u64;
                let (count, fade) = (int(l[2]) as usize, int(l[3]) as usize);
                let skip = int(l[6]) as usize;
                (
                    at,
                    bits(l[7]).to_bits(),
                    count,
                    fade,
                    bits(l[5]).to_bits(),
                    skip,
                    glides,
                )
            })
            .collect();
        let mut got: Vec<Placed> = plan
            .placements()
            .iter()
            .map(|p| {
                assert_eq!(p.gain, 1.0, "{name}: gain");
                let Skip::At(skip) = p.skip else {
                    panic!("{name}: a slurred organ note")
                };
                let glides = p
                    .glides
                    .iter()
                    .map(|g| (g.at, g.over, g.to.to_bits()))
                    .collect();
                let level = p.level.to_bits();
                (p.at, hz(p.clip), p.count, p.fade_out, level, skip, glides)
            })
            .collect();
        want.sort();
        got.sort();
        assert_eq!(got, want, "{name}: placements");
        cases += 1;
    }
    assert_eq!(cases, 9);
}

/// A chord is one sound at note loudness: its notes, each on its written
/// key at the session's A4, mixed and scaled as a whole.
#[test]
fn plays_a_chord_as_its_notes_on_their_keys() {
    let session = session(44_100, 415.0);
    let light = organ(Registration::PLENUM, OrganTouch::Legato);
    let keys = [60, 67, 72].map(Pitch::Key);
    let rendered = |event| {
        let track = Track::new(light.clone(), Style::Single, vec![event]);
        let plan = plan_of(&session, &track).unwrap();
        let [clip] = plan.clips() else {
            panic!("one clip")
        };
        let samples = render_clip(&mut session.renderer(), clip).unwrap().samples;
        assert_eq!(samples.len(), clip.samples());
        (clip.id().as_str().to_owned(), samples)
    };
    let (id, chord) = rendered(Event::Chord(TrackChord::new(
        keys.to_vec(),
        Micros(0),
        ms(900),
    )));
    assert!(id.ends_with("-up-nat-k60_67_72-s0"), "{id}");
    // Up to where both fade out.
    let chord = &chord[..chord.len() - 44_100 * 80 / 1000];
    let mut sum = vec![0.0f32; chord.len()];
    for key in keys {
        let (_, note) = rendered(Event::Note(TrackNote::new(key, Micros(0), ms(900))));
        for (to, s) in sum.iter_mut().zip(note) {
            *to += s;
        }
    }
    let power = |x: &[f32]| x.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>();
    let gain = (power(chord) / power(&sum)).sqrt();
    assert!((0.3..0.9).contains(&gain), "{gain}");
    for (a, b) in chord.iter().zip(&sum) {
        assert!((f64::from(*a) - gain * f64::from(*b)).abs() < 1e-6);
    }
}

#[test]
fn plans_a_harmony_at_the_smallest_tempo_factor() {
    let note = |key, start| Event::Note(TrackNote::new(Pitch::Key(key), ms(start), ms(300)));
    let organ = organ(Registration::LIGHT, OrganTouch::default());
    let events = vec![note(60, 0), note(64, 300)];
    let track = Track::new(organ, Style::Harmony(Lead::Highest), events);
    let track = track.tempo_factor(f64::MIN_POSITIVE);
    let plan = plan_of(&session(48_000, 440.0), &track).unwrap();
    assert_eq!(plan.placements().len(), 2);
}

/// Microseconds since 1970 as well as from 0.
#[test]
fn plans_a_track_that_starts_far_out() {
    let organ = organ(Registration::LIGHT, OrganTouch::default());
    let at = |style: &Style, from: i64| {
        let note = |key, start: i64| {
            let start = Micros(from + 1000 * start);
            Event::Note(TrackNote::new(Pitch::Key(key), start, ms(300)))
        };
        let events = vec![note(60, 0), note(64, 300)];
        let plan = plan_of(
            &session(48_000, 440.0),
            &Track::new(organ.clone(), style.clone(), events),
        )
        .unwrap();
        let first = from as u64 / 1_000_000 * 48_000;
        let placed = plan.placements().iter().map(|p| (p.at - first, p.count));
        placed.collect::<Vec<_>>()
    };
    for style in [Style::Melody, Style::Harmony(Lead::Highest)] {
        let near = at(&style, 0);
        assert_eq!(near.len(), 2);
        assert_eq!(at(&style, 1_766_000_000_000_000), near, "{style:?}");
    }
}
