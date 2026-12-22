//! The planner's organ tracks, with the stops given: the styles it plans,
//! a melody as the organ's run of the same notes, each note on its
//! written key, and Tontreffer's notes and melodies (`planner.txt`).

use chiff::{
    Error, Event, Instrument, Join, Micros, Note, Onset, Organ, OrganTouch, Pitch, Plan,
    Registration, Run, Session, Sound, Step, Style, Track, TrackChord, TrackNote, Tuning,
    TuningTable,
};

mod common;
use common::fnv;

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
    clip_hz(session.plan(&track).unwrap().clips()[0].id().as_str())
}

/// `plan` rendered and mixed whole by the formula of `Plan`.
fn mix(session: &Session, plan: &Plan) -> Vec<f32> {
    assert!(plan.fade_out().is_none());
    let mut renderer = session.renderer();
    let clips: Vec<Vec<f32>> = plan
        .clips()
        .iter()
        .map(|clip| renderer.render_clip(clip).unwrap().samples)
        .collect();
    let rise = |x: f64| 0.5 - 0.5 * (core::f64::consts::PI * x).cos();
    let mut out = vec![0.0f32; plan.samples() as usize];
    for p in plan.placements() {
        assert!(p.glides.is_empty() && p.level == 1.0);
        let clip = &clips[p.clip];
        let s = p.skip.resolve(clip);
        let n = p.count.min(clip.len().saturating_sub(s));
        for j in 0..n {
            let left = n - 1 - j;
            let fading = if left < p.fade_out {
                rise(left as f64 / p.fade_out as f64)
            } else {
                1.0
            };
            let i = p.at as usize + j;
            let add = f64::from(clip[s + j]) * p.gain * p.level * fading;
            out[i] = (f64::from(out[i]) + add) as f32;
        }
    }
    out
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
        (Style::Single, vec![chord.clone()], Ok((2, 2))),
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
        let got = session(16_000, 440.0)
            .plan(&track)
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
            &[(Some(60), 19_950), (Some(62), 30)],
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
            let plan = session.plan(&track).unwrap();
            let natural = Track::new(instrument.clone(), Style::Melody, naturals).seed(7);
            assert_eq!(session.plan(&natural).unwrap(), plan, "{name}");
            let mixed = mix(&session, &plan);
            let run = Sound::Run(Run::new(instrument, steps).seed(7));
            let run = session.renderer().render(&run).unwrap().samples;
            let (same, after) = run.split_at(mixed.len());
            assert!(after.iter().all(|&s| s == 0.0), "{name}");
            let bits = |s: &[f32]| s.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
            assert!(bits(&mixed) == bits(same), "{name}");
        }
    }
}

#[test]
fn renders_a_note_cut_by_the_fade_out_for_its_cut_length() {
    let session = session(44_100, 440.0);
    let note = Event::Note(TrackNote::new(Pitch::Key(60), Micros(0), ms(4000)));
    let track = Track::new(
        organ(Registration::SOFT, OrganTouch::Legato),
        Style::Single,
        vec![note],
    );
    let mut renderer = session.renderer();
    let mut clip = |track: &Track| {
        let plan = session.plan(track).unwrap();
        let clip = &plan.clips()[0];
        let samples = renderer.render_clip(clip).unwrap().samples;
        (clip.id().as_str().to_owned(), samples)
    };
    let (whole_id, whole) = clip(&track);
    let (cut_id, cut) = clip(&track.clone().fade_out_at(Micros(0)));
    assert!(whole_id.contains("-l4000000"), "{whole_id}");
    assert!(cut_id.contains("-l2000000"), "{cut_id}");
    assert!(cut.len() < whole.len());
    assert_ne!(cut[..], whole[..cut.len()]);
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
    let plan = session
        .plan(&Track::new(bright.clone(), Style::Single, vec![alone]))
        .unwrap();
    let mut renderer = session.renderer();
    let clip = renderer.render_clip(&plan.clips()[0]).unwrap().samples;
    let mut note = |key: Option<u8>| {
        let note = Note::new(bright.clone(), hz, ms(1500));
        let note = key.map_or(note.clone(), |key| note.key(key));
        renderer.render(&Sound::Note(note)).unwrap().samples
    };
    assert!(plan.clips()[0].id().as_str().contains("-k73-l1500000-"));
    assert_eq!(clip, note(Some(73)));
    assert_ne!(clip, note(None));
}

const PLANNER: &str = include_str!("planner.txt");

const BIT_EXACT: bool = cfg!(all(target_os = "macos", target_arch = "aarch64"));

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

/// Whether `got` is the sound of the hashed `fields` (count, hash, the
/// first 16 samples, where the middle 16 start and those, the last 16).
fn hashes_as(got: &[f32], fields: &[&str]) -> bool {
    let count: usize = fields[0].parse().unwrap();
    let excerpt = |from: usize, want: &[&str]| {
        want.iter()
            .enumerate()
            .all(|(k, w)| format!("{:08x}", got[from + k].to_bits()) == *w)
    };
    let middle: usize = fields[18].parse().unwrap();
    got.len() == count
        && excerpt(0, &fields[2..18])
        && excerpt(middle, &fields[19..35])
        && excerpt(count - 16, &fields[35..51])
        && format!("{:016x}", fnv(got)) == fields[1]
}

/// Tontreffer's organ notes alone and melodies at A4 = 440 Hz
/// (`planner.txt`): the Hz of each clip and the mix, notes before their
/// release fade, bit for bit on the fixtures' platform.
#[test]
fn plans_and_mixes_as_tontreffer() {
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
            .take_while(|l| !["note", "melody"].contains(&l[0]))
            .collect();
        at += 1 + body.len();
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
        let plan = session
            .plan(&Track::new(instrument, style, events))
            .unwrap();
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
            let close = if BIT_EXACT {
                got == want
            } else {
                (got - want).abs() <= want * 1e-12
            };
            assert!(close, "{name}: {got} against {want}");
        }
        assert!(plan.placements().iter().all(|p| p.gain == 1.0), "{name}");
        cases += 1;
        if !BIT_EXACT {
            continue;
        }
        let mut mixed = mix(&session, &plan);
        let last = body.last().unwrap();
        let count: usize = last[1].parse().unwrap();
        // A plan ends with its last sound, the app's melody with its last
        // note: a detached one sounds 0.8 of it.
        if last[0] == "mix" {
            mixed.resize(count.max(mixed.len()), 0.0);
        }
        let got = &mixed[..count];
        assert!(hashes_as(got, &last[1..]), "{name}");
    }
    assert_eq!(cases, 11);
}
