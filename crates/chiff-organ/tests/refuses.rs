//! What the organ refuses, with its stops given.

use chiff::{
    Capability, Chord, Error, Event, Hit, Instrument, InstrumentKind, Join, Micros, Note, Onset,
    Organ, Pitch, Registration, Renderer, Session, Sound, Style, Track, TrackNote,
};

const IN_COMPASS_HZ: f64 = 440.0;

#[test]
fn refuses_no_stops_then_pitches_from_half_the_rate() {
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
        Sound::Chord(Chord::new(organ(empty), vec![f64::NAN], Micros(0))),
        Sound::Hit(Hit::new(organ(empty))),
    ];
    for sound in refused {
        assert_eq!(renderer.render(&sound), Err(Error::InvalidRegistration));
    }
    for stops in [Registration::SOFT, Registration::TRUMPET] {
        for hz in [0.99, 4000.0, f64::INFINITY] {
            assert_eq!(
                renderer.render(&note(stops, hz)),
                Err(Error::InvalidPitch { hz, at: None })
            );
        }
        for hz in [1.0, 3999.99] {
            let out = renderer.render(&note(stops, hz)).unwrap().samples;
            assert!(out.iter().all(|s| s.is_finite()), "{hz}");
        }
    }
}

#[test]
fn plays_notes_and_chords_only() {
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
    for (emphasis, refused) in [
        (0.5, unsupported(Capability::Emphasis)),
        (1.5, Err(Error::InvalidEmphasis { at: None })),
    ] {
        let note = a4.clone().emphasis(emphasis);
        assert_eq!(renderer.render(&Sound::Note(note)), refused);
    }
    assert_eq!(
        renderer.render(&Sound::Note(a4.onset(tongued))),
        unsupported(Capability::Tongued)
    );
    let chord = Chord::new(organ.clone(), vec![IN_COMPASS_HZ], Micros(100_000));
    assert!(renderer.render(&Sound::Chord(chord)).is_ok());
    assert_eq!(
        renderer.render(&Sound::Hit(Hit::new(organ.clone()))),
        unsupported(Capability::Hit)
    );
    let session = Session::new(44_100).unwrap().with_data(chiff_organ::data());
    for (join, what) in [
        (Join::Slur, Capability::Slur),
        (Join::Onset(tongued), Capability::Tongued),
    ] {
        let note = |key, start| TrackNote::new(Pitch::Key(key), Micros(start), Micros(100_000));
        let events = vec![
            Event::Note(note(69, 0)),
            Event::Note(note(71, 100_000).join(join)),
        ];
        let track = Track::new(organ.clone(), Style::Melody, events);
        assert_eq!(session.render(&track), unsupported(what));
    }
}
