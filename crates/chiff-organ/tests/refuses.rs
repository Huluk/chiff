//! What the organ refuses, with its stops given.

use chiff::{
    Capability, Chord, Error, Hit, Instrument, InstrumentKind, Join, Micros, Note, Onset, Organ,
    Registration, Renderer, Run, Sound, Step,
};

use chiff::__hz_of_note as hz;

const IN_COMPASS_HZ: f64 = 440.0;

#[test]
fn refuses_no_stops_then_keys_outside_its_compass() {
    let mut renderer = Renderer::new(8_000).unwrap().with_data(chiff_organ::data());
    let organ = |registration| Instrument::Organ(Organ::default().registration(registration));
    let note = |registration, hz| Sound::Note(Note::new(organ(registration), hz, Micros(100_000)));
    let empty = Registration::new(&[]);
    let tongued = Onset::Tongued {
        attack_fraction: 0.5,
    };
    let refused = [
        note(empty, f64::NAN),
        Sound::Note(Note::new(organ(empty), IN_COMPASS_HZ, Micros(1000)).onset(tongued)),
        Sound::Run(Run::new(
            organ(empty),
            vec![Step::note(f64::NAN, Micros(0))],
        )),
        Sound::Chord(Chord::new(organ(empty), vec![f64::NAN], Micros(0))),
        Sound::Hit(Hit::new(organ(empty))),
    ];
    for sound in refused {
        assert_eq!(renderer.render(&sound), Err(Error::InvalidRegistration));
    }
    for stops in [Registration::SOFT, Registration::TRUMPET] {
        for key in [28.49, 96.5] {
            assert_eq!(
                renderer.render(&note(stops, hz(key))),
                Err(Error::InvalidPitch {
                    hz: hz(key),
                    at: None
                })
            );
        }
        for key in [28.5, 96.49] {
            assert!(renderer.render(&note(stops, hz(key))).is_ok(), "{key}");
        }
    }
    let run = Run::new(
        organ(Registration::LIGHT),
        vec![
            Step::note(hz(60.0), Micros(1)),
            Step::note(hz(20.0), Micros(1)),
        ],
    );
    assert_eq!(
        renderer.render(&Sound::Run(run)),
        Err(Error::InvalidPitch {
            hz: hz(20.0),
            at: Some(1)
        })
    );
}

#[test]
fn plays_notes_and_runs_only() {
    let mut renderer = Renderer::new(44_100)
        .unwrap()
        .with_data(chiff_organ::data());
    let organ = Instrument::Organ(Organ::default());
    let unsupported = |what| {
        Err(Error::Unsupported {
            instrument: InstrumentKind::Organ,
            what,
        })
    };
    let tongued = Onset::Tongued {
        attack_fraction: 0.5,
    };
    let a4 = Note::new(organ.clone(), IN_COMPASS_HZ, Micros(100_000));
    assert_eq!(
        renderer.render(&Sound::Note(a4.onset(tongued))),
        unsupported(Capability::Tongued)
    );
    let chord = Chord::new(organ.clone(), vec![IN_COMPASS_HZ], Micros(100_000));
    assert_eq!(
        renderer.render(&Sound::Chord(chord)),
        unsupported(Capability::Chord)
    );
    assert_eq!(
        renderer.render(&Sound::Hit(Hit::new(organ.clone()))),
        unsupported(Capability::Hit)
    );
    for (join, what) in [
        (Join::Slur, Capability::Slur),
        (Join::Onset(tongued), Capability::Tongued),
    ] {
        let steps = vec![
            Step::note(IN_COMPASS_HZ, Micros(100_000)),
            Step::joined(494.0, Micros(100_000), join),
        ];
        assert_eq!(
            renderer.render(&Sound::Run(Run::new(organ.clone(), steps))),
            unsupported(what)
        );
    }
}
