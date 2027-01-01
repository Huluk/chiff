//! How notes end: their releases, fades and pedal.

use super::*;
use crate::GuitarKind;

fn harpsichord() -> Instrument {
    Instrument::Harpsichord(Harpsichord::default())
}

/// Where each placement starts, how long it sounds, its fade and whether
/// it is a release, in ms.
fn sounds(plan: &Plan) -> Vec<(u64, u64, u64, bool)> {
    plan.placements()
        .iter()
        .map(|p| {
            (
                p.at / 48,
                p.count as u64 / 48,
                p.fade_out as u64 / 48,
                p.release,
            )
        })
        .collect()
}

/// A melody's notes: each held unfaded to its written end or to before a
/// repeat, not into the next note nor through a rest, its release after it,
/// up to a new stroke of its key; the held clips keep their ids and
/// lengths.
#[test]
fn releases_the_notes_of_a_melody() {
    let events = vec![
        note(60, 0, 500),
        note(62, 500, 500),
        note(62, 1000, 500),
        note(62, 1500, 30),
        note(62, 1530, 500),
        note(60, 2030, 500),
        note(64, 3000, 500),
    ];
    let track = Track::new(harpsichord(), Style::Melody, events);
    let faded = at_once().plan(&track.clone().note_end(NoteEnd::Fade));
    let faded = faded.unwrap();
    let released = at_once().plan(&track).unwrap();
    assert_eq!(
        sounds(&faded),
        [
            (0, 560, 80, false),
            (500, 450, 80, false),
            (1000, 450, 80, false),
            (1500, 22, 22, false),
            (1530, 560, 80, false),
            (2030, 1030, 80, false),
            (3000, 500, 80, false),
        ]
    );
    let length = |key: u8| {
        let hz = crate::plan::tuning::key_hz(key, 0.0, 440.0);
        harpsichord::release::length(hz).0 as u64 / 1000
    };
    assert_eq!((length(60), length(62)), (400, 400));
    assert_eq!(
        sounds(&released),
        [
            (0, 500, 0, false),
            (500, 400, 0, true),
            (500, 480, 0, false),
            (980, 400, 0, true),
            (1000, 480, 0, false),
            (1480, 400, 0, true),
            // Struck again too soon: its fade stays.
            (1500, 22, 0, false),
            (1522, 400, 0, true),
            (1530, 500, 0, false),
            (2030, 400, 0, true),
            (2030, 500, 0, false),
            (2530, 400, 0, true),
            (3000, 500, 0, false),
            (3500, 400, 0, true),
        ]
    );
    let held: Vec<_> = released
        .clips()
        .iter()
        .filter(|clip| !clip.id().as_str().contains("-rel-"))
        .collect();
    assert_eq!(held, faded.clips().iter().collect::<Vec<_>>());
    // Two notes held as long share a release; none is worth keeping.
    assert_eq!(released.clips().len(), 3 + 5);
    for p in released.placements() {
        let clip = &released.clips()[p.clip];
        assert_eq!(clip.id().as_str().contains("-rel-"), p.release);
    }
    let without: Vec<_> = released
        .placements()
        .iter()
        .filter(|p| !p.release)
        .collect();
    for (p, faded) in without.into_iter().zip(faded.placements()) {
        assert_eq!((p.at, p.gain), (faded.at, faded.gain));
        // Before a repeat it is let go 30 ms later than a plain fade ends.
        assert!(p.count <= faded.count + 30 * 48);
    }
}

/// Each note of [`Lead::Equal`] sounds at its own gain, however many sound
/// with it.
#[test]
fn keeps_the_balance_of_a_harmony_of_equals() {
    let played = |key, start, length, gain_db| {
        let note = TrackNote::new(Pitch::Key(key), ms(start), ms(length));
        Event::Note(note.gain_db(gain_db))
    };
    let events = vec![
        played(48, 0, 400, -12.0),
        played(64, 0, 400, 0.0),
        played(67, 10, 390, -3.0),
        played(64, 400, 400, -6.0),
        played(72, 400, 400, 2.0),
    ];
    let harp = Instrument::Harp(Harp::default());
    for instrument in [piano(), guitar(), harp, harpsichord()] {
        let track = Track::new(instrument, Style::Harmony(Lead::Equal), events.clone());
        let plan = at_once().plan(&track).unwrap();
        let mut gains: Vec<(u64, f64)> = plan
            .placements()
            .iter()
            .filter(|p| !p.release)
            .map(|p| (p.at / 48, p.gain * p.level))
            .collect();
        gains.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let mut want = [(0, -12.0), (0, 0.0), (10, -3.0), (400, -6.0), (400, 2.0)]
            .map(|(at, db)| (at, from_db(db)));
        want.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(gains, want);
    }
}

/// A harmony's notes are let go at their written ends, before a new stroke
/// of their key earlier, also where no line leads.
#[test]
fn releases_the_notes_of_a_harmony_and_a_note_alone() {
    let plan = |style, events| {
        let track = Track::new(harpsichord(), style, events).note_end(NoteEnd::Release);
        at_once().plan(&track).unwrap()
    };
    let chord = |start| Event::Chord(chord(&[60, 64], start, 500));
    let blocks = plan(Style::Harmony(Lead::None), vec![chord(0), chord(500)]);
    assert_eq!(
        sounds(&blocks),
        [
            (0, 480, 0, false),
            (0, 480, 0, false),
            (480, 400, 0, true),
            (480, 400, 0, true),
            (500, 500, 0, false),
            (500, 500, 0, false),
            (1000, 400, 0, true),
            (1000, 400, 0, true),
        ]
    );
    let led = plan(Style::Harmony(Lead::Highest), vec![chord(0), chord(500)]);
    assert_eq!(
        sounds(&led)[..4],
        [
            (0, 480, 0, false),
            (0, 480, 0, false),
            (480, 400, 0, true),
            (480, 400, 0, true),
        ]
    );
    for p in led.placements().iter().filter(|p| p.release) {
        let held = led.placements().iter().find(|held| {
            held.at + held.count as u64 == p.at && (held.gain, held.level) == (p.gain, p.level)
        });
        assert!(held.is_some(), "as loud as its note");
    }
    let alone = plan(Style::Single, vec![chord(100)]);
    assert_eq!(sounds(&alone), [(100, 500, 0, false), (600, 400, 0, true)]);
}

/// The piano's notes are let go as the harpsichord's, a key without a
/// damper ringing on into its next stroke, which takes it over.
#[test]
fn releases_the_notes_of_a_piano() {
    let events = vec![note(60, 0, 300), note(96, 300, 300), note(96, 1300, 300)];
    let track = Track::new(piano(), Style::Harmony(Lead::Highest), events);
    let plan = at_once().plan(&track.note_end(NoteEnd::Release)).unwrap();
    assert_eq!(
        sounds(&plan),
        [
            (0, 300, 0, false),
            (300, 300, 0, true),
            (300, 300, 0, false),
            (600, 780, 80, true),
            (1300, 300, 0, false),
            (1600, 2000, 0, true),
        ]
    );
}

/// With the pedal down a note is held to where it comes up or its key is
/// struck again, and sounds so where it is down for at least half of it.
#[test]
fn holds_the_notes_of_a_piano_by_its_pedal() {
    let events = vec![
        note(48, 0, 300),
        note(60, 200, 200),
        note(60, 600, 400),
        note(64, 1000, 500),
        note(65, 1500, 500),
        note(67, 1900, 500),
    ];
    let track = |instrument, style, pedal| {
        Track::new(instrument, style, events.clone())
            .pedal(pedal)
            .note_end(NoteEnd::Fade)
    };
    let (up, down) = (PianoPedal::UP, PianoPedal::DOWN);
    // Down again where it is, changed at 1 s and too short to be heard at 2.1 s.
    let marks = vec![
        (ms(1000), up),
        (ms(1000), down),
        (ms(1500), up),
        (ms(100), down),
        (ms(500), down),
        (ms(2100), down),
        (ms(2100), up),
        (ms(2300), down),
        (ms(3000), up),
    ];
    let ids = |plan: &Plan| -> Vec<bool> {
        let down = |p: &Placement| plan.clips()[p.clip].id().as_str().contains("piano_pedal");
        plan.placements().iter().map(down).collect()
    };
    let style = Style::Harmony(Lead::None);
    let plan = track(piano(), style.clone(), marks.clone()).note_end(NoteEnd::Release);
    let plan = at_once().plan(&plan).unwrap();
    let held: Vec<_> = plan.placements().iter().zip(ids(&plan)).collect();
    let held: Vec<_> = held
        .iter()
        .filter(|(p, _)| !p.release)
        .map(|(p, down)| (p.at / 48, p.count / 48, *down))
        .collect();
    assert_eq!(
        held,
        [
            (0, 1000, true),
            (200, 400, true),
            (600, 400, true),
            (1000, 500, true),
            (1500, 500, false),
            (1900, 1100, true),
        ]
    );
    let faded = track(piano(), Style::Harmony(Lead::Highest), marks.clone());
    let faded = at_once().plan(&faded).unwrap();
    assert_eq!(ids(&faded), [true, true, true, true, false, true]);
    assert!(faded.placements().iter().all(|p| p.fade_out > 0));
    let plain = track(piano(), style.clone(), Vec::new());
    let empty = track(
        piano(),
        style.clone(),
        vec![(ms(5), down), (ms(5), up), (ms(9), up)],
    );
    assert_eq!(at_once().plan(&plain), at_once().plan(&empty));
    let without = |instrument: Instrument| {
        let pedalled = track(instrument.clone(), style.clone(), marks.clone());
        let plain = track(instrument, style.clone(), Vec::new());
        assert_eq!(at_once().plan(&pedalled), at_once().plan(&plain));
    };
    without(harpsichord());
    without(guitar());
    // Left down, it comes up with the last key.
    let left = track(piano(), style.clone(), vec![(ms(100), down)]);
    let lifted = track(piano(), style, vec![(ms(100), down), (ms(2400), up)]);
    assert_eq!(at_once().plan(&left), at_once().plan(&lifted));
    let long = Track::new(piano(), Style::Single, vec![note(60, 0, 500)]).note_end(NoteEnd::Fade);
    let long = at_once()
        .plan(&long.pedal(vec![(ms(0), down), (ms(90_000), up)]))
        .unwrap();
    assert_eq!(long.samples(), 60 * 48_000);
    // As long as a clip, written: the pedal is heard all the same.
    for length in [59_000, 60_000] {
        let long = Track::new(piano(), Style::Single, vec![note(60, 0, length)])
            .note_end(NoteEnd::Fade)
            .pedal(vec![(ms(0), down)]);
        let long = at_once().plan(&long);
        assert_eq!(ids(&long.unwrap()), [true], "{length}");
    }
}

/// Let go with the pedal halfway, a note goes on by itself until that comes up; held by
/// the pedal and that then half lifted, from there.
#[test]
fn leaves_a_note_ringing_under_a_half_pedal() {
    let half = PianoPedal::percent(50);
    let (up, down) = (PianoPedal::UP, PianoPedal::DOWN);
    let plan = |marks: &[(i64, PianoPedal)]| {
        let marks = marks.iter().map(|&(at, pedal)| (ms(at), pedal)).collect();
        let track = Track::new(piano(), Style::Single, vec![note(40, 0, 500)]).pedal(marks);
        let plan = at_once().plan(&track).unwrap();
        let [held, release] = plan.placements() else {
            panic!("{plan:?}");
        };
        let id = plan.clips()[release.clip].id().as_str().to_owned();
        let pedal = id["k1-piano".len()..]
            .split("-r")
            .next()
            .unwrap()
            .to_owned();
        (
            held.count / 48,
            release.count / 48,
            release.fade_out / 48,
            pedal,
        )
    };
    let (_, whole, _, _) = plan(&[]);
    let (held, free, _, pedal) = plan(&[(0, half)]);
    assert_eq!((held, pedal.as_str()), (500, "_pedal50"));
    assert!(free > 3 * whole, "{free} {whole}");
    let pedal = "_pedal50".to_owned();
    assert_eq!(plan(&[(0, half), (900, up)]), (500, 480, 80, pedal.clone()));
    assert_eq!(
        plan(&[(100, down), (800, half), (1000, up)]),
        (800, 280, 80, pedal)
    );
    // Lifted right as the key is, and as far down as all the way.
    assert_eq!(plan(&[(0, half), (400, up)]).3, "");
    let most = [(0, PianoPedal::percent(80)), (900, up)];
    assert_eq!(plan(&most), plan(&[(0, down), (900, up)]));
}

/// However soon after a short note its pitch is struck again, both sound.
#[test]
fn plays_a_short_note_before_its_repeat() {
    for (length, apart, sounds) in [(20, 40, 30), (20, 80, 60), (20, 100, 75), (20, 101, 51)] {
        let events = vec![note(60, 0, length), note(60, apart, length)];
        let track = Track::new(harpsichord(), Style::Melody, events);
        let plan = at_once().plan(&track.note_end(NoteEnd::Fade)).unwrap();
        let counts: Vec<_> = plan.placements().iter().map(|p| p.count / 48).collect();
        assert_eq!(counts, [sounds, 20], "{length} ms, {apart} ms apart");
    }
}

/// Let go for a repeat, a harpsichord, a piano and a guitar leave no hole before it, in
/// a melody and in a harmony: late, and the release goes on under the new stroke, a
/// piano's for 80 ms. With plain fades they stop as early as the others.
#[test]
fn lets_go_of_a_string_just_before_its_repeat() {
    let held = |instrument: Instrument, style, end, apart| {
        let events = vec![note(60, 0, apart), note(60, apart, 300)];
        let track = Track::new(instrument, style, events).note_end(end);
        sounds(&at_once().plan(&track).unwrap())[0].1
    };
    for style in [Style::Melody, Style::Harmony(Lead::Highest)] {
        let held = |instrument, end, apart| held(instrument, style.clone(), end, apart);
        assert_eq!(held(harpsichord(), NoteEnd::Release, 180), 160);
        assert_eq!(held(harpsichord(), NoteEnd::Release, 40), 30);
        for (instrument, release) in [
            (harpsichord(), (160, 400, 0, true)),
            (guitar(), (160, 400, 0, true)),
            (piano(), (160, 100, 80, true)),
        ] {
            let events = vec![note(60, 0, 180), note(60, 180, 300)];
            let track = Track::new(instrument.clone(), style.clone(), events);
            assert_eq!(sounds(&at_once().plan(&track).unwrap())[1], release);
            assert_eq!(held(instrument.clone(), NoteEnd::Release, 180), 160);
            assert_eq!(held(instrument, NoteEnd::Fade, 180), 130);
        }
    }
}

/// A new stroke on a key ends the note before it even where its pitch is
/// another, a piano's release fading out under it.
#[test]
fn ends_a_key_struck_again_at_another_pitch() {
    let at = |cents, start| {
        let pitch = Pitch::Exact { key: 60, cents };
        Event::Note(TrackNote::new(pitch, ms(start), ms(300)))
    };
    for style in [Style::Melody, Style::Harmony(Lead::None)] {
        let track = Track::new(piano(), style, vec![at(0.0, 0), at(20.0, 300)]);
        let plan = at_once().plan(&track.note_end(NoteEnd::Release)).unwrap();
        assert_eq!(
            sounds(&plan),
            [
                (0, 300, 0, false),
                (300, 80, 80, true),
                (300, 300, 0, false),
                (600, 300, 0, true)
            ]
        );
    }
}

/// Where the track fades out, no release sounds past its end; a note held
/// into the longest clip's coda keeps its end.
#[test]
fn keeps_releases_within_the_track_and_the_longest_clip() {
    let track = Track::new(
        harpsichord(),
        Style::Melody,
        vec![note(60, 0, 1800), note(62, 1800, 5000)],
    )
    .note_end(NoteEnd::Release)
    .fade_out_at(ms(0));
    let plan = at_once().plan(&track).unwrap();
    assert_eq!(
        sounds(&plan),
        [
            (0, 1800, 0, false),
            (1800, 200, 10, true),
            (1800, 200, 80, false)
        ]
    );
    assert_eq!(plan.samples(), 96_000);
    for (held, releases) in [(59_900, 1), (59_950, 0)] {
        let track = Track::new(harpsichord(), Style::Single, vec![note(60, 0, held)]);
        let track = track.note_end(NoteEnd::Release);
        let plan = at_once().plan(&track).unwrap();
        assert_eq!(
            plan.placements().iter().filter(|p| p.release).count(),
            releases
        );
    }
}

/// A string of a strum rings on under strokes across others until it is struck
/// again, and all of them to the end of their stroke, where the next chord begins.
#[test]
fn strings_ring_until_struck_again() {
    let events = vec![
        Event::Chord(chord(&[48, 52, 55, 60, 64], 0, 2000)),
        Event::Chord(chord(&[52, 55, 60, 64], 500, 1500)),
        Event::Chord(chord(&[55, 60, 64], 1000, 1000)),
        Event::Chord(chord(&[43, 47, 50, 55, 59, 67], 2000, 500)),
    ];
    let track = Track::new(guitar(), Style::Strums, events);
    let plan = at_once().plan(&track).unwrap();
    // Its start and length in ms, and the MIDI keys of its notes.
    let parts = |plan: &Plan| -> Vec<(u64, usize, Vec<i64>)> {
        let held = plan.placements().iter().filter(|p| !p.release);
        held.map(|p| {
            let clip = &plan.clips()[p.clip];
            let Some(Sound::Chord(chord)) = clip.sound() else {
                unreachable!()
            };
            let hz = clip.hz_of(chord);
            let keys = hz.iter().map(|&hz| crate::math::note_of(hz).round() as i64);
            (p.at / 48, p.count / 48, keys.collect())
        })
        .collect()
    };
    let expected = [
        (0, 500, vec![52, 55, 60, 64]),
        (0, 2000, vec![48]),
        (500, 500, vec![55, 60, 64]),
        (500, 1500, vec![52]),
        (1000, 1000, vec![55, 60, 64]),
        (2000, 500, vec![43, 47, 50, 55, 59, 67]),
    ];
    assert_eq!(parts(&plan), expected);
    // Only the last is let go with nothing after it.
    let releases: Vec<_> = plan.placements().iter().filter(|p| p.release).collect();
    assert_eq!((releases.len(), releases[0].at), (1, 48 * 2500));
    let faded = at_once()
        .plan(&track.clone().note_end(NoteEnd::Fade))
        .unwrap();
    assert_eq!(parts(&faded), expected);

    // A harp's strokes stay whole.
    let harp = Track {
        instrument: Instrument::Harp(Harp::default()),
        ..track
    };
    let plan = at_once().plan(&harp).unwrap();
    assert_eq!(plan.placements().iter().filter(|p| !p.release).count(), 4);

    // One string let go while others ring on is let go with its release.
    let events = vec![
        Event::Chord(chord(&[48, 52, 55, 60, 64], 0, 800)),
        note(64, 300, 1200),
    ];
    let plan = at_once()
        .plan(&Track::new(guitar(), Style::Strums, events))
        .unwrap();
    let releases: Vec<_> = plan.placements().iter().filter(|p| p.release).collect();
    let ats: Vec<_> = releases.iter().map(|p| p.at / 48).collect();
    assert_eq!(ats, [800, 1500]);
}

/// The strings of a strum, rendered apart, add up to it.
#[test]
fn strings_apart_add_up_to_the_strum() {
    let hz = |key: u8| 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0);
    let mut renderer = Renderer::new(48_000).unwrap();
    for (kind, seed, length) in [
        (GuitarKind::FlatTop, 0, 700),
        (GuitarKind::Classical, 7, 1500),
        (GuitarKind::ArchTop, 3, 700),
    ] {
        let guitar = Instrument::Guitar(Guitar::default().kind(kind));
        let hz = [48, 52, 55, 60, 64].map(hz).to_vec();
        let strum = crate::Chord::new(guitar, hz, ms(length))
            .direction(crate::Direction::Falling)
            .emphasis(vec![0.0, 0.5, -0.5, 1.0, 0.0])
            .accent(crate::Accent::new(4, 4.0))
            .seed(seed);
        let whole = Clip::new(Sound::Chord(strum.clone()), 48_000);
        let whole = renderer.render_clip(&whole).unwrap().samples;
        let mut sum = vec![0.0f32; whole.len()];
        for strings in [0b00_0010, 0b01_1100, 0b10_0000] {
            let part = Clip::strings(strum.clone(), strings, 48_000);
            let part = renderer.render_clip(&part).unwrap().samples;
            assert_eq!(part.len(), whole.len());
            for (sum, part) in sum.iter_mut().zip(part) {
                *sum += part;
            }
        }
        // Up to the hand that stops them at the end of the clip.
        let held = whole.len() - 48 * 200;
        for (i, (a, b)) in sum.iter().zip(&whole).take(held).enumerate() {
            assert!((a - b).abs() < 2e-6, "{kind:?} {i}: {a} {b}");
        }
    }
}

/// A strum rings out by its release; one struck into it ends it, whatever
/// its notes.
#[test]
fn releases_a_strum_unless_the_next_follows() {
    let events = vec![
        Event::Chord(chord(&[60, 64, 67], 0, 500)),
        Event::Chord(chord(&[59, 62, 67], 500, 500)),
        Event::Chord(chord(&[60, 64, 67], 1200, 500)),
    ];
    let track = Track::new(guitar(), Style::Strums, events).note_end(NoteEnd::Release);
    let plan = at_once().plan(&track).unwrap();
    let releases: Vec<_> = plan
        .placements()
        .iter()
        .filter(|p| p.release)
        .map(|p| (p.at, p.count))
        .collect();
    assert_eq!(releases, [(48_000, 9_600), (81_600, 19_200)]);
}

/// Without a release clip of its own, a note fades out after its end over
/// its instrument's release where nothing follows on it, in less where the
/// next comes sooner; where the next follows on it as with a fade.
#[test]
fn lets_go_by_a_fade_after_the_end() {
    for (instrument, join, release) in [
        (Instrument::PlainTone(PlainTone::default()), 50, 20),
        (Instrument::Flute(Flute::default()), 50, 80),
        (Instrument::Clarinet(Clarinet::default()), 50, 60),
    ] {
        let events = vec![
            note(72, 0, 700),
            note(72, 700, 300),
            note(74, 1010, 690),
            note(74, 2000, 700),
        ];
        let track = Track::new(instrument.clone(), Style::Melody, events);
        let plan = at_once().plan(&track).unwrap();
        assert_eq!(plan.held(), 48 * 2700, "{instrument:?}");
        assert_eq!(plan.samples(), 48 * (2700 + release), "{instrument:?}");
        // The plain tone stops before a repeat.
        let stops = match instrument.kind() {
            InstrumentKind::PlainTone => 650,
            _ => 700,
        };
        assert_eq!(
            sounds(&plan),
            [
                (0, stops, join, false),
                (700, 310, join, false),
                (1010, 690 + release, release, false),
                (2000, 700 + release, release, false),
            ],
            "{instrument:?}"
        );
        let faded = at_once().plan(&track.note_end(NoteEnd::Fade)).unwrap();
        assert_eq!((faded.held(), faded.samples()), (48 * 2700, 48 * 2700));
        for style in [Style::Single, Style::Harmony(Lead::Highest)] {
            let track = Track::new(instrument.clone(), style, vec![note(72, 100, 500)]);
            let plan = at_once().plan(&track).unwrap();
            assert_eq!(sounds(&plan), [(100, 500 + release, release, false)]);
            assert_eq!(plan.held(), 48 * 600);
        }
    }
}

/// Mixed, a note let go goes on without a step: up to there it is the note
/// held on, and nowhere around it does the sound jump further from sample
/// to sample than the held note itself does, or the jacks' noise. By chance
/// that noise is now and then stronger there than later, so the median of
/// several seeds counts: a step would show with each.
#[test]
fn lets_go_without_a_click() {
    for (key, length) in [
        (36, 40),
        (36, 700),
        (60, 15),
        (60, 150),
        (60, 3000),
        (84, 100),
        (84, 900),
    ] {
        let mut shares = [0, 1, 2, 3, 4].map(|seed| bend_let_go(key, length, seed));
        shares.sort_by(f32::total_cmp);
        assert!(shares[2] <= 1.0, "{key} {length}: {shares:?}");
    }
}

/// The sharpest bend where a harpsichord's note is let go, as a share of
/// what the note held on and the jacks' noise allow.
fn bend_let_go(key: u8, length: i64, seed: u64) -> f32 {
    let single =
        |length| Track::new(harpsichord(), Style::Single, vec![note(key, 0, length)]).seed(seed);
    let (plan, out) = mixed(&single(length).note_end(NoteEnd::Release));
    let at = plan.placements()[1].at as usize;
    let (_, held) = mixed(&single(length + 200).note_end(NoteEnd::Fade));
    assert!(out[..at] == held[..at], "{key} {length}");
    // The second difference shows a step or a corner.
    let bend = |s: &[f32], i: usize| (s[i + 1] - 2.0 * s[i] + s[i - 1]).abs();
    let around = at - 480..at + 480;
    let most =
        |s: &[f32], range: std::ops::Range<usize>| range.map(|i| bend(s, i)).fold(0.0, f32::max);
    // The jacks' noise once it has risen.
    let noise = most(&out, at + 480..at + 1440);
    most(&out, around.clone()) / (1.3 * most(&held, around).max(noise))
}

/// A harp's string plucked again is not silenced before, however its notes
/// end: there is no silence between the two, in a melody and in a harmony.
#[test]
fn rings_a_harp_string_up_to_its_next_pluck() {
    let melody = vec![note(64, 0, 500), note(64, 500, 500), note(64, 1000, 80)];
    let quick = (0..6).map(|i| note(64, i * 90, 90)).collect::<Vec<_>>();
    let blocks = (0..3).map(|i| Event::Chord(chord(&[55, 64], i * 500, 500)));
    let harmony = |lead| (Style::Harmony(lead), blocks.clone().collect::<Vec<_>>());
    for kind in [HarpKind::Concert, HarpKind::Folk] {
        for end in [NoteEnd::Fade, NoteEnd::Release] {
            for (style, events) in [
                (Style::Melody, melody.clone()),
                (Style::Melody, quick.clone()),
                harmony(Lead::Highest),
                harmony(Lead::Equal),
                harmony(Lead::None),
            ] {
                let harp = Instrument::Harp(Harp::default().kind(kind));
                let start = |event: &Event| match event {
                    Event::Note(note) => note.start.0,
                    Event::Chord(chord) => chord.start.0,
                    Event::Hit(hit) => hit.start.0,
                };
                let last = events.iter().map(start).max().unwrap();
                let track = Track::new(harp, style.clone(), events).note_end(end);
                let (_, mix) = mixed(&track);
                // From the first pluck speaking to the last: 5 ms at a time.
                let until = (last / 1000 * 48) as usize;
                let levels: Vec<f32> = mix[48 * 30..until]
                    .as_chunks::<240>()
                    .0
                    .iter()
                    .map(|x| (x.iter().map(|x| x * x).sum::<f32>() / 240.0).sqrt())
                    .collect();
                let least = levels.iter().copied().fold(f32::MAX, f32::min);
                assert!(least > 0.005, "{kind:?} {end:?} {style:?}: {least}");
            }
        }
    }
}

/// With a fade it sounds into its repeat as into another note; a string held
/// over many of its own plucks is cut soon after the first.
#[test]
fn fades_a_harp_string_under_its_next_pluck() {
    let plan = |style, events| {
        let track = Track::new(Instrument::Harp(Harp::default()), style, events);
        sounds(&at_once().plan(&track.note_end(NoteEnd::Fade)).unwrap())
    };
    let melody = vec![note(64, 0, 500), note(64, 500, 300), note(64, 1000, 500)];
    assert_eq!(
        plan(Style::Melody, melody),
        [
            (0, 560, 80, false),
            (500, 560, 80, false),
            (1000, 500, 80, false)
        ]
    );
    let held = vec![note(64, 0, 2000), note(64, 500, 500), note(72, 500, 500)];
    assert_eq!(
        plan(Style::Harmony(Lead::Highest), held)[0],
        (0, 580, 80, false)
    );
}
