use super::check::unsupported;
use super::*;
use crate::error::DataSet;
use crate::instrument::{
    Capability, Cello, Clarinet, Claves, Flute, Guitar, Harp, Harpsichord, Instrument,
    InstrumentKind, Metronome, OrganTouch, Piano, PlainTone, Singer, Voice,
};
use crate::sound::{Accent, Chord, Direction, Hit, Join, MAX_BOOST_DB, Onset, Run, Spread, Step};

/// The largest f64 below 1.0.
const BELOW_ONE: f64 = 1.0 - f64::EPSILON / 2.0;

#[test]
fn checks_the_rate() {
    assert_eq!(Renderer::new(7_999), Err(Error::InvalidSampleRate(7_999)));
    assert_eq!(
        Renderer::new(192_001),
        Err(Error::InvalidSampleRate(192_001))
    );
    assert_eq!(Renderer::new(8_000).map(|r| r.sample_rate()), Ok(8_000));
    assert_eq!(Renderer::new(192_000).map(|r| r.sample_rate()), Ok(192_000));
}

#[test]
fn leaves_out_as_it_was_on_error() {
    let mut renderer = Renderer::new(48_000).unwrap();
    let mut out = vec![0.5];
    let piano = Instrument::Piano(Piano::default());
    let plain_tone = Instrument::PlainTone(PlainTone::default());
    let note = |hz, micros| Sound::Note(Note::new(plain_tone.clone(), hz, Micros(micros)));
    let unsupported = |instrument, what| Error::Unsupported { instrument, what };
    let harp = || Instrument::Harp(Harp::default());
    let claves = || Instrument::Claves(Claves::default());
    let chord = |hz: &[f64], length| Sound::Chord(Chord::new(harp(), hz.to_vec(), length));
    let offsets = |ms: &[i64]| {
        let offsets = ms.iter().map(|&m| Micros(m * 1000)).collect();
        Sound::Chord(
            Chord::new(harp(), vec![220.0, 330.0, 440.0], Micros(50_000))
                .spread(Spread::Offsets(offsets)),
        )
    };
    let rolled = |hz: &[f64], direction, micros| {
        Sound::Chord(Chord::new(harp(), hz.to_vec(), Micros(micros)).direction(direction))
    };
    let broken = |hz: &[f64], micros| {
        Sound::Chord(
            Chord::new(harp(), hz.to_vec(), Micros(micros))
                .accent(Accent::new(5, 0.0))
                .spread(Spread::Offsets(vec![Micros(-1)])),
        )
    };
    let boosted = |boost_db| {
        Sound::Chord(
            Chord::new(harp(), vec![220.0], Micros(1000))
                .accent(Accent::new(0, boost_db))
                .spread(Spread::Offsets(vec![Micros(-1)])),
        )
    };
    let invalid_boost = |boost_db| Error::InvalidBoost { boost_db };
    let invalid_pitch = |hz| Error::InvalidPitch { hz, at: None };
    let invalid_length = |micros| Error::InvalidLength {
        length: Micros(micros),
        at: None,
    };
    let cases = [
        (
            Sound::Note(Note::new(plain_tone.clone(), 440.0, Micros(0)).key(255)),
            Error::InvalidKey { key: 255, at: None },
        ),
        (
            Sound::Run(Run::new(piano, vec![Step::note(440.0, Micros(1000))])),
            unsupported(InstrumentKind::Piano, Capability::Run),
        ),
        (
            Sound::Run(Run::new(
                Instrument::Organ(crate::Organ::default().touch(OrganTouch::Articulated)),
                vec![Step::note(440.0, Micros(1000))],
            )),
            Error::MissingData(DataSet::Organ),
        ),
        (
            Sound::Chord(Chord::new(plain_tone.clone(), vec![440.0], Micros(1000))),
            unsupported(InstrumentKind::PlainTone, Capability::Chord),
        ),
        (
            Sound::Note(
                Note::new(plain_tone.clone(), -1.0, Micros(0)).onset(Onset::Tongued {
                    attack_fraction: 1.0,
                }),
            ),
            unsupported(InstrumentKind::PlainTone, Capability::Tongued),
        ),
        (note(0.0, 1000), invalid_pitch(0.0)),
        (note(-0.0, 1000), invalid_pitch(-0.0)),
        (note(-440.0, 1000), invalid_pitch(-440.0)),
        (note(1e-307, 1000), invalid_pitch(1e-307)),
        (note(f64::INFINITY, 1000), invalid_pitch(f64::INFINITY)),
        (
            note(f64::NEG_INFINITY, 1000),
            invalid_pitch(f64::NEG_INFINITY),
        ),
        (note(24_000.0, 1000), invalid_pitch(24_000.0)),
        (note(440.0, 0), invalid_length(0)),
        (note(440.0, 60_000_001), invalid_length(60_000_001)),
        (
            chord(&[220.0, 24_000.0, 0.0], Micros(1000)),
            Error::InvalidPitch {
                hz: 24_000.0,
                at: Some(1),
            },
        ),
        (
            chord(&[220.0], Micros(60_000_001)),
            invalid_length(60_000_001),
        ),
        (
            Sound::Chord(
                Chord::new(harp(), vec![220.0, 330.0], Micros(1000)).accent(Accent::new(2, 0.0)),
            ),
            Error::AccentOutOfRange { index: 2, notes: 2 },
        ),
        (boosted(f64::NEG_INFINITY), invalid_boost(f64::NEG_INFINITY)),
        (
            boosted(f64::next_up(MAX_BOOST_DB)),
            invalid_boost(f64::next_up(MAX_BOOST_DB)),
        ),
        (boosted(MAX_BOOST_DB), Error::InvalidSpread { at: Some(0) }),
        (boosted(-f64::MAX), Error::InvalidSpread { at: Some(0) }),
        (offsets(&[0]), Error::InvalidSpread { at: None }),
        (offsets(&[0, -1, -2]), Error::InvalidSpread { at: Some(1) }),
        (offsets(&[0, 50, 2]), Error::InvalidSpread { at: Some(1) }),
        (offsets(&[10, 20, 30]), Error::InvalidSpread { at: None }),
        (
            rolled(&[440.0, 220.0, 330.0], Direction::Rising, 67_000),
            Error::InvalidSpread { at: Some(0) },
        ),
        (
            rolled(&[440.0, 220.0, 330.0], Direction::Falling, 39_000),
            Error::InvalidSpread { at: Some(1) },
        ),
        (
            rolled(
                &[130.8, 146.8, 164.8, 174.6, 196.0, 220.0],
                Direction::Rising,
                100_000,
            ),
            Error::InvalidSpread { at: Some(3) },
        ),
        (
            Sound::Note(
                Note::new(harp(), 440.0, Micros(1000)).onset(Onset::Tongued {
                    attack_fraction: 0.5,
                }),
            ),
            unsupported(InstrumentKind::Harp, Capability::Tongued),
        ),
        (
            Sound::Run(Run::new(harp(), vec![Step::note(440.0, Micros(1000))])),
            unsupported(InstrumentKind::Harp, Capability::Run),
        ),
        (
            broken(&[220.0, -1.0], 0),
            Error::InvalidPitch {
                hz: -1.0,
                at: Some(1),
            },
        ),
        (broken(&[220.0], 0), invalid_length(0)),
        (broken(&[220.0], -1), invalid_length(-1)),
        (
            broken(&[220.0], 1000),
            Error::AccentOutOfRange { index: 5, notes: 1 },
        ),
        (broken(&[], 0), invalid_length(0)),
        (
            broken(&[], 1000),
            Error::AccentOutOfRange { index: 5, notes: 0 },
        ),
        (
            Sound::Chord(Chord::new(harp(), vec![], Micros(1000)).spread(Spread::Offsets(vec![]))),
            Error::InvalidSpread { at: None },
        ),
        (
            Sound::Run(Run::new(harp(), vec![Step::rest(Micros(1000))])),
            unsupported(InstrumentKind::Harp, Capability::Run),
        ),
        (
            Sound::Hit(Hit::new(Instrument::Piano(Piano::default()))),
            unsupported(InstrumentKind::Piano, Capability::Hit),
        ),
        (
            Sound::Note(Note::new(claves(), -1.0, Micros(0))),
            unsupported(InstrumentKind::Claves, Capability::Note),
        ),
        (
            Sound::Chord(Chord::new(claves(), vec![], Micros(1000))),
            unsupported(InstrumentKind::Claves, Capability::Chord),
        ),
        (
            Sound::Run(Run::new(
                Instrument::Metronome(Metronome::default()),
                vec![],
            )),
            unsupported(InstrumentKind::Metronome, Capability::Run),
        ),
    ];
    let run = |steps: Vec<Step>| Sound::Run(Run::new(Instrument::Flute(Flute::default()), steps));
    let step = |hz, ms| Step::note(hz, Micros::from_millis(ms));
    let slur = |hz, ms| Step::joined(hz, Micros::from_millis(ms), Join::Slur);
    let tongued = |attack_fraction| {
        Step::joined(
            440.0,
            Micros(1000),
            Join::Onset(Onset::Tongued { attack_fraction }),
        )
    };
    let at = |micros, at| Error::InvalidLength {
        length: Micros(micros),
        at,
    };
    let slur_unsupported = unsupported(InstrumentKind::Flute, Capability::Slur);
    let vibrating = |vibrato| Instrument::Flute(Flute::default().vibrato(vibrato));
    let invalid_vibrato = |vibrato| Error::InvalidVibrato { vibrato };
    let runs = [
        (
            Sound::Note(Note::new(vibrating(-0.1), -1.0, Micros(0))),
            invalid_vibrato(-0.1),
        ),
        (
            Sound::Note(Note::new(vibrating(1.1), 440.0, Micros(1000))),
            invalid_vibrato(1.1),
        ),
        (
            Sound::Run(Run::new(vibrating(f64::INFINITY), vec![step(-1.0, 10)])),
            invalid_vibrato(f64::INFINITY),
        ),
        (
            run(vec![step(440.0, 10), step(24_000.0, 10)]),
            Error::InvalidPitch {
                hz: 24_000.0,
                at: Some(1),
            },
        ),
        (run(vec![step(440.0, 10), step(330.0, 0)]), at(0, Some(1))),
        (
            run(vec![step(440.0, 10), step(330.0, 0).key(128)]),
            Error::InvalidKey {
                key: 128,
                at: Some(1),
            },
        ),
        (
            run(vec![step(440.0, 60_001), step(330.0, 0)]),
            at(60_001_000, Some(0)),
        ),
        (
            run(vec![step(440.0, 10), Step::rest(Micros(-1))]),
            at(-1, Some(1)),
        ),
        (
            run(vec![step(440.0, 10), tongued(0.0)]),
            Error::InvalidOnset {
                attack_fraction: 0.0,
                at: Some(1),
            },
        ),
        (run(vec![slur(440.0, 10)]), slur_unsupported.clone()),
        (
            run(vec![
                step(440.0, 10),
                Step::rest(Micros(1)),
                slur(330.0, 10),
            ]),
            slur_unsupported.clone(),
        ),
        (
            run(vec![step(440.0, 10), slur(440.0, 10)]),
            slur_unsupported,
        ),
        (
            run(vec![
                step(440.0, 20_000),
                step(330.0, 20_000),
                step(440.0, 20_000),
                Step::rest(Micros(1)),
            ]),
            at(60_000_001, None),
        ),
    ];
    for (sound, error) in cases.into_iter().chain(runs) {
        assert_eq!(renderer.render_into(&sound, &mut out), Err(error));
    }
    assert!(matches!(
        renderer.render_into(&note(f64::NAN, 1000), &mut out),
        Err(Error::InvalidPitch { hz, at: None }) if hz.is_nan()
    ));
    assert!(matches!(
        renderer.render_into(
            &Sound::Note(Note::new(vibrating(f64::NAN), 440.0, Micros(1000))),
            &mut out
        ),
        Err(Error::InvalidVibrato { vibrato }) if vibrato.is_nan()
    ));
    assert!(matches!(
        renderer.render_into(&boosted(f64::NAN), &mut out),
        Err(Error::InvalidBoost { boost_db }) if boost_db.is_nan()
    ));
    assert!(matches!(
        renderer.render_into(&chord(&[220.0, f64::NAN], Micros(1000)), &mut out),
        Err(Error::InvalidPitch { hz, at: Some(1) }) if hz.is_nan()
    ));
    assert_eq!(out, [0.5]);
}

#[test]
fn renders_the_start_of_a_wind_note_only() {
    let mut renderer = Renderer::new(24_000).unwrap();
    let tongued = Onset::Tongued {
        attack_fraction: 0.5,
    };
    let rms = |samples: &[f32]| {
        let power: f64 = samples.iter().map(|&x| f64::from(x) * f64::from(x)).sum();
        (power / samples.len() as f64).sqrt()
    };
    let flute = Instrument::Flute(Flute::default());
    let clarinet = Instrument::Clarinet(crate::instrument::Clarinet::default());
    for (instrument, millis) in [
        (&flute, 600),
        (&clarinet, 600),
        (&flute, 1500),
        (&clarinet, 2000),
    ] {
        let note = Note::new(instrument.clone(), 440.0, Micros::from_millis(millis))
            .seed(3)
            .onset(tongued);
        let start = renderer.__render_start(&note).unwrap().samples;
        let whole = renderer.render(&Sound::Note(note.clone())).unwrap().samples;
        let length = 24 * millis as usize;
        assert_eq!(start.len(), length, "{note:?}");
        // As the note let go later starts, but for the last millisecond:
        // there the breath does not follow the tone any more.
        let same = start.iter().zip(&whole).take_while(|(a, b)| a == b).count();
        assert!(same > length - 24, "{note:?}: {same}");
        let (before, end) = (&start[length - 2400..length - 2160], &start[length - 240..]);
        assert!(rms(end) > 0.5 * rms(before), "{note:?}");
        let none = Note {
            length: Micros(1),
            ..note
        };
        assert_eq!(
            renderer.__render_start(&none).unwrap().samples,
            [],
            "{none:?}"
        );
    }
    let piano = Note::new(Instrument::Piano(Piano::default()), 440.0, Micros(1));
    assert_eq!(
        renderer.__render_start(&piano),
        Err(Error::Unsupported {
            instrument: InstrumentKind::Piano,
            what: Capability::Tongued,
        })
    );
}

#[test]
fn renders_from_one_hz() {
    let plain_tone = Instrument::PlainTone(PlainTone::default());
    let note = |hz| Sound::Note(Note::new(plain_tone.clone(), hz, Micros(1000)));
    let mut renderer = Renderer::new(48_000).unwrap();
    let lowest = renderer.render(&note(1.0)).unwrap().samples;
    assert_eq!(lowest.len(), 48 + 960);
    assert!(lowest.iter().all(|s| s.is_finite()));
    assert_eq!(
        renderer.render(&note(BELOW_ONE)),
        Err(Error::InvalidPitch {
            hz: BELOW_ONE,
            at: None
        })
    );
}

#[test]
fn appends() {
    let mut renderer = Renderer::new(48_000).unwrap();
    let note = Sound::Note(Note::new(
        Instrument::PlainTone(PlainTone::default()),
        23_999.0,
        Micros(20_000_000),
    ));
    let alone = renderer.render(&note).unwrap();
    assert_eq!((alone.sample_rate, alone.held), (48_000, 960_000));
    assert_eq!(alone.samples.len(), 960_960);
    let mut out = vec![0.5];
    assert_eq!(renderer.clone().render_into(&note, &mut out), Ok(960_960));
    assert_eq!(out[0], 0.5);
    assert_eq!(out[1..], alone.samples);
}

#[test]
fn holds_a_note_for_a_minute() {
    let mut renderer = Renderer::new(8000).unwrap();
    let minute = Micros(60_000_000);
    for instrument in [
        Instrument::PlainTone(PlainTone::default()),
        Instrument::Flute(Flute::default()),
        Instrument::Clarinet(Clarinet::default()),
        Instrument::Voice(Voice::new(Singer::male())),
    ] {
        let kind = instrument.kind();
        let note = Sound::Note(Note::new(instrument.clone(), 220.0, minute));
        let samples = renderer.render(&note).unwrap().samples;
        assert!(samples.len() >= 480_000, "{kind:?}");
        let level = |second: usize| {
            let of = &samples[second * 8000..(second + 2) * 8000];
            (of.iter().map(|s| s * s).sum::<f32>() / 16_000.0).sqrt()
        };
        let share = level(56) / level(4);
        assert!((0.8..1.25).contains(&share), "{kind:?} {share}");
        if instrument.supports(Capability::Run) {
            let run = Run::new(instrument, vec![Step::note(220.0, minute)]);
            assert!(renderer.render(&Sound::Run(run)).is_ok(), "{kind:?}");
        }
    }
}

#[test]
fn renders_again_as_new() {
    let plain_tone = || Instrument::PlainTone(PlainTone::default());
    let harp = || Instrument::Harp(Harp::default());
    let long = Sound::Note(Note::new(plain_tone(), 220.0, Micros(500_000)));
    let short = Sound::Note(Note::new(plain_tone(), 440.0, Micros(30_000)).seed(7));
    let chord = Sound::Chord(
        Chord::new(harp(), vec![220.0, 330.0], Micros(450_000)).accent(Accent::new(1, 3.0)),
    );
    let plucked = Sound::Note(Note::new(harp(), 440.0, Micros(30_000)));
    let run = Sound::Run(
        Run::new(
            Instrument::Flute(Flute::default()),
            vec![
                Step::note(440.0, Micros(100_000)),
                Step::note(494.0, Micros(100_000)),
            ],
        )
        .seed(3),
    );
    let hit = Sound::Hit(Hit::new(Instrument::Claves(Claves::default())).seed(2));
    let fresh = |sound| Renderer::new(44_100).unwrap().render(sound).unwrap();
    let mut renderer = Renderer::new(44_100).unwrap();
    for sound in [&long, &short, &chord, &hit, &plucked, &run, &long, &hit] {
        assert_eq!(renderer.render(sound).unwrap(), fresh(sound));
    }
    let mut out = vec![0.5];
    let appended = renderer.render_into(&chord, &mut out).unwrap();
    assert_eq!((out[0], appended), (0.5, out.len() - 1));
    assert_eq!(out[1..], fresh(&chord).samples);
    let unseeded = Sound::Note(Note::new(plain_tone(), 440.0, Micros(30_000)));
    assert_eq!(fresh(&short), fresh(&unseeded));
}

#[test]
fn compares_and_shows_without_its_buffers() {
    let mut used = Renderer::new(44_100).unwrap().with_data(Data::default());
    used.render(&Sound::Note(Note::new(
        Instrument::PlainTone(PlainTone::default()),
        440.0,
        Micros(1000),
    )))
    .unwrap();
    assert_eq!(used, Renderer::new(44_100).unwrap());
    assert_ne!(used, Renderer::new(48_000).unwrap());
    assert_eq!(
        format!("{used:?}"),
        "Renderer { sample_rate: 44100, data: Data { organ: None }, .. }"
    );
}

/// Up to where it is let go a note is the same however long it is held,
/// its level too; what follows is its release. A voice sizes its approach
/// to the time held, and a cello its bow.
#[test]
fn lets_a_note_go_after_its_length() {
    let mut renderer = Renderer::new(48_000).unwrap();
    for instrument in instruments() {
        let instrument = match instrument {
            Instrument::Voice(voice) => Instrument::Voice(voice.approach_for(Micros(300_000))),
            other => other,
        };
        let kind = instrument.kind();
        let note =
            |millis| Note::new(instrument.clone(), 220.0, Micros::from_millis(millis)).seed(2);
        let long = renderer.render(&Sound::Note(note(4000))).unwrap();
        for millis in [60, 200, 700, 1450, 2000] {
            let whole = renderer.render(&Sound::Note(note(millis))).unwrap();
            let held = 48 * millis as usize;
            assert_eq!(whole.held, held, "{kind:?}");
            let off = whole.samples[..held]
                .iter()
                .zip(&long.samples)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f32::max);
            let bowed = kind == InstrumentKind::Cello;
            assert!(bowed || off < 2e-3, "{kind:?} {millis}: {off}");
            let release = renderer.render(&Sound::Release(note(millis))).unwrap();
            assert_eq!(release.held, 0);
            assert!(
                whole.samples[held..] == release.samples,
                "{kind:?} {millis}"
            );
            let past = whole.samples.len() - held;
            assert!((1..=96_000).contains(&past), "{kind:?} {past}");
        }
    }
}

/// A chord is let go as a note is, a run where its last note ends, a
/// rest after it or not.
#[test]
fn lets_chords_and_runs_go() {
    let mut renderer = Renderer::new(48_000).unwrap();
    for instrument in instruments() {
        let kind = instrument.kind();
        if instrument.supports(Capability::Chord) {
            let chord = Chord::new(instrument.clone(), vec![220.0, 330.0], Micros(500_000));
            let chord = renderer.render(&Sound::Chord(chord)).unwrap();
            assert_eq!(chord.held, 24_000, "{kind:?}");
            assert!(chord.samples.len() >= 24_000 + 14_400, "{kind:?}");
        }
        if instrument.supports(Capability::Run) {
            let mut run = |rest: i64| {
                let mut steps = vec![Step::note(220.0, Micros(500_000))];
                steps.extend((rest > 0).then(|| Step::rest(Micros(rest))));
                let run = Run::new(instrument.clone(), steps);
                renderer.render(&Sound::Run(run)).unwrap()
            };
            let (plain, rested) = (run(0), run(300_000));
            let ends = plain.lead_in + 24_000;
            assert_eq!((plain.held, rested.held), (ends, ends), "{kind:?}");
            assert_eq!(rested.lead_in, plain.lead_in);
            assert!((1..9_600).contains(&plain.lead_in), "{kind:?}");
            // The guitar's release outlasts the rest.
            let rest = if kind == InstrumentKind::Guitar {
                0
            } else {
                plain.lead_in
            };
            let lasts = plain.samples.len().max(48 * 800 + rest);
            assert_eq!(rested.samples.len(), lasts, "{kind:?}");
            assert!(rested.samples[..plain.samples.len()] == plain.samples);
            assert!(
                rested.samples[plain.samples.len()..]
                    .iter()
                    .all(|&s| s == 0.0)
            );
        }
    }
}

/// Every instrument, the organ aside, whose stops are not here.
fn instruments() -> Vec<Instrument> {
    vec![
        Instrument::PlainTone(PlainTone::default()),
        Instrument::Piano(Piano::default()),
        Instrument::Harp(Harp::default()),
        Instrument::Harpsichord(Harpsichord::default()),
        Instrument::Guitar(Guitar::default()),
        Instrument::Flute(Flute::default()),
        Instrument::Clarinet(Clarinet::default()),
        Instrument::Cello(Cello::default()),
        Instrument::Voice(Voice::new(Singer::female())),
    ]
}

#[test]
fn checks_the_emphasis_of_a_note() {
    let mut renderer = Renderer::new(48_000).unwrap();
    for instrument in instruments() {
        let note = Note::new(instrument.clone(), 440.0, Micros(100_000));
        let plain = renderer.render(&Sound::Note(note.clone())).unwrap();
        for zero in [0.0, -0.0] {
            let sound = Sound::Note(note.clone().emphasis(zero));
            assert_eq!(renderer.render(&sound).unwrap(), plain, "{instrument:?}");
        }
        for emphasis in [-1.01, 1.01, f64::NAN, f64::INFINITY] {
            assert_eq!(
                renderer.render(&Sound::Note(note.clone().emphasis(emphasis))),
                Err(Error::InvalidEmphasis { at: None }),
                "{instrument:?} {emphasis}"
            );
        }
        for emphasis in [-1.0, 0.5, 1.0] {
            if instrument.supports(Capability::Emphasis) {
                let sound = Sound::Note(note.clone().emphasis(emphasis));
                assert_ne!(renderer.render(&sound).unwrap(), plain, "{instrument:?}");
                continue;
            }
            assert_eq!(
                renderer.render(&Sound::Note(note.clone().emphasis(emphasis))),
                Err(unsupported(&instrument, Capability::Emphasis)),
                "{instrument:?} {emphasis}"
            );
        }
    }
}

#[test]
fn checks_the_emphasis_of_each_step_of_a_run() {
    let mut renderer = Renderer::new(48_000).unwrap();
    for instrument in instruments() {
        if !instrument.supports(Capability::Run) {
            continue;
        }
        let mut render = |emphases: [f64; 2]| {
            let step = |hz, emphasis| Step::note(hz, Micros(200_000)).emphasis(emphasis);
            let [first, last] = emphases;
            let steps = vec![step(440.0, first), Step::rest(Micros(1)), step(330.0, last)];
            renderer.render(&Sound::Run(Run::new(instrument.clone(), steps)))
        };
        let plain = render([0.0; 2]).unwrap();
        assert_eq!(render([0.0, -0.0]).unwrap(), plain, "{instrument:?}");
        for (emphases, at) in [([1.01, 0.0], 0), ([0.0, f64::NAN], 2)] {
            assert_eq!(
                render(emphases),
                Err(Error::InvalidEmphasis { at: Some(at) }),
                "{instrument:?} {emphases:?}"
            );
        }
        let strong = render([0.0, 0.5]);
        // The guitar has it, but not in runs yet.
        if matches!(instrument, Instrument::Clarinet(_)) {
            assert_ne!(strong.unwrap(), plain);
        } else {
            assert_eq!(strong, Err(unsupported(&instrument, Capability::Emphasis)));
        }
    }
}

#[test]
fn checks_the_emphasis_of_each_note_of_a_chord() {
    let mut renderer = Renderer::new(48_000).unwrap();
    for instrument in instruments() {
        if !instrument.supports(Capability::Chord) {
            continue;
        }
        let mut render = |emphasis: &[f64]| {
            let hz = vec![220.0, 330.0, 440.0];
            let chord = Chord::new(instrument.clone(), hz, Micros(200_000));
            renderer.render(&Sound::Chord(chord.emphasis(emphasis.to_vec())))
        };
        let plain = render(&[]).unwrap();
        assert_eq!(render(&[0.0, -0.0, 0.0]).unwrap(), plain);
        for (emphasis, at) in [
            (&[0.0, 0.0][..], None),
            (&[0.5; 4], None),
            (&[0.5, 1.5, 2.0], Some(1)),
            (&[0.0, 0.0, f64::NAN], Some(2)),
        ] {
            assert_eq!(
                render(emphasis),
                Err(Error::InvalidEmphasis { at }),
                "{instrument:?} {emphasis:?}"
            );
        }
        let one = render(&[0.0, 0.0, 0.5]);
        if instrument.supports(Capability::Emphasis) {
            assert_ne!(one.unwrap(), plain, "{instrument:?}");
        } else {
            assert_eq!(one, Err(unsupported(&instrument, Capability::Emphasis)));
        }
    }
}
