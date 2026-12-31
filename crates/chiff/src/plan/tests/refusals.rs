//! What a track is refused for.

use super::*;

#[test]
fn refuses_parts_in_order() {
    let track = |instrument: Instrument, style, events| Track::new(instrument, style, events);
    let alone = |events| track(piano(), Style::Single, events);
    let one = |event: Event| alone(vec![event]);
    let pn = |n: TrackNote| one(Event::Note(n));
    let pc = |c: TrackChord| one(Event::Chord(c));
    let key = |k| TrackNote::new(Pitch::Key(k), ms(0), ms(100));
    let unsupported = |instrument, what| Error::Unsupported { instrument, what };
    let wavering = |n: TrackNote| {
        let flute = Instrument::Flute(Flute::default().vibrato(1.5));
        track(flute, Style::Single, vec![Event::Note(n)])
    };
    let cases = [
        (
            track(Instrument::Organ(Organ::default()), Style::Strums, vec![]),
            unsupported(InstrumentKind::Organ, Capability::Strums),
        ),
        (
            track(
                Instrument::Organ(Organ::default()),
                Style::Harmony(Lead::None),
                vec![note(60, 0, 100)],
            ),
            Error::MissingData(DataSet::Organ),
        ),
        (
            track(
                Instrument::Organ(Organ::default().touch(OrganTouch::Articulated)),
                Style::Melody,
                vec![note(60, 0, 100)],
            ),
            Error::MissingData(DataSet::Organ),
        ),
        (
            track(
                Instrument::Voice(Voice::new(Singer::female())),
                Style::Harmony(Lead::Highest),
                vec![],
            ),
            unsupported(InstrumentKind::Voice, Capability::Harmony),
        ),
        (
            track(Instrument::Claves(Claves::default()), Style::Melody, vec![]),
            unsupported(InstrumentKind::Claves, Capability::Melody),
        ),
        (
            track(
                piano(),
                Style::Harmony(Lead::Highest),
                vec![Event::Chord(
                    chord(&[60, 64], 0, 100).direction(Direction::Falling),
                )],
            ),
            unsupported(InstrumentKind::Piano, Capability::Harmony),
        ),
        (
            track(
                piano(),
                Style::Harmony(Lead::Highest),
                vec![Event::Chord(
                    chord(&[60, 200], 0, 100).direction(Direction::Falling),
                )],
            ),
            Error::InvalidKey {
                key: 200,
                at: Some(0),
            },
        ),
        (
            track(Instrument::Claves(Claves::default()), Style::Single, vec![]),
            unsupported(InstrumentKind::Claves, Capability::Note),
        ),
        (
            track(
                Instrument::Organ(Organ::default()),
                Style::Melody,
                vec![note(60, 0, 100)],
            ),
            Error::MissingData(DataSet::Organ),
        ),
        (
            track(
                Instrument::Voice(Voice::new(Singer::female())),
                Style::Single,
                vec![Event::Chord(chord(&[60, 64], 0, 100))],
            ),
            unsupported(InstrumentKind::Voice, Capability::Chord),
        ),
        (
            alone(vec![note(60, 0, 100), note(200, -1, 0)]),
            Error::InvalidEvent { at: 1 },
        ),
        (
            track(
                Instrument::Flute(Flute::default().vibrato(1.5)),
                Style::Single,
                vec![note(200, -1, 0)],
            ),
            Error::InvalidStart {
                start: ms(-1),
                at: 0,
            },
        ),
        (
            track(
                Instrument::Flute(Flute::default().vibrato(1.5)),
                Style::Single,
                vec![],
            ),
            Error::InvalidVibrato { vibrato: 1.5 },
        ),
        (
            pn(TrackNote::new(Pitch::Key(200), ms(-1), ms(0))),
            Error::InvalidStart {
                start: ms(-1),
                at: 0,
            },
        ),
        (
            track(
                piano(),
                Style::Melody,
                vec![note(60, 0, 100), Event::Chord(chord(&[60, 64], -1, 100))],
            ),
            Error::InvalidEvent { at: 1 },
        ),
        (
            track(
                Instrument::Flute(Flute::default().vibrato(1.5)),
                Style::Melody,
                vec![note(74, 50, 100), note(72, 0, 100)],
            ),
            Error::InvalidEvent { at: 0 },
        ),
        (
            track(
                Instrument::Flute(Flute::default()),
                Style::Melody,
                vec![
                    note(72, 0, 100),
                    Event::Note(TrackNote::new(Pitch::Key(74), ms(120), ms(100)).join(Join::Slur)),
                ],
            ),
            unsupported(InstrumentKind::Flute, Capability::Slur),
        ),
        (
            track(
                Instrument::Clarinet(Clarinet::default()),
                Style::Harmony(Lead::Highest),
                vec![],
            )
            .tempo_factor(0.0),
            Error::InvalidTempoFactor { tempo_factor: 0.0 },
        ),
        (
            pn(key(200).gain_db(48.5)),
            Error::InvalidGain {
                gain_db: 48.5,
                at: Some(0),
            },
        ),
        (
            pn(key(200).weight(1.5)),
            Error::InvalidWeight { weight: 1.5, at: 0 },
        ),
        (
            pn(key(60).join(Join::Slur)),
            unsupported(InstrumentKind::Piano, Capability::Slur),
        ),
        (
            pn(key(60).join(Join::Onset(Onset::Tongued {
                attack_fraction: 0.5,
            }))),
            unsupported(InstrumentKind::Piano, Capability::Tongued),
        ),
        (
            pn(key(60).join(Join::Onset(Onset::Natural))),
            unsupported(InstrumentKind::Piano, Capability::Tongued),
        ),
        (
            track(
                Instrument::Flute(Flute::default()),
                Style::Single,
                vec![Event::Note(key(72).join(Join::Slur))],
            ),
            unsupported(InstrumentKind::Flute, Capability::Slur),
        ),
        (
            wavering(key(72).join(Join::Onset(Onset::Tongued {
                attack_fraction: 0.0,
            }))),
            Error::InvalidOnset {
                attack_fraction: 0.0,
                at: Some(0),
            },
        ),
        (
            pn(key(200).join(Join::Slur)),
            Error::InvalidKey {
                key: 200,
                at: Some(0),
            },
        ),
        (
            pn(TrackNote::new(
                Pitch::Exact {
                    key: 128,
                    cents: 0.0,
                },
                ms(0),
                ms(0),
            )),
            Error::InvalidKey {
                key: 128,
                at: Some(0),
            },
        ),
        (
            pn(TrackNote::new(Pitch::Key(127), ms(0), ms(0))),
            Error::InvalidPitch {
                hz: crate::plan::tuning::key_hz(127, 0.0, 440.0),
                at: Some(0),
            },
        ),
        (
            wavering(TrackNote::new(
                Pitch::Exact {
                    key: 0,
                    cents: -4000.0,
                },
                ms(0),
                ms(0),
            )),
            Error::InvalidPitch {
                hz: crate::plan::tuning::key_hz(0, -4000.0, 440.0),
                at: Some(0),
            },
        ),
        (
            wavering(TrackNote::new(Pitch::Key(72), ms(0), ms(0))),
            Error::InvalidLength {
                length: ms(0),
                at: Some(0),
            },
        ),
        (
            pn(TrackNote::new(Pitch::Key(60), ms(0), ms(60_001))),
            Error::InvalidLength {
                length: ms(60_001),
                at: Some(0),
            },
        ),
        (
            pc(chord(&[60, 64], 0, 100).accent(Accent::new(2, 0.0))),
            Error::AccentOutOfRange { index: 2, notes: 2 },
        ),
        (
            pc(chord(&[60, 64], 0, 100).accent(Accent::new(1, 49.0))),
            Error::InvalidBoost { boost_db: 49.0 },
        ),
        (
            pc(chord(&[60, 64], 0, 100).spread(Spread::Offsets(vec![ms(0), ms(100)]))),
            Error::InvalidSpread { at: Some(0) },
        ),
        (
            pc(chord(&[60, 64], 0, 100).spread(Spread::Offsets(vec![ms(10), ms(20)]))),
            Error::InvalidSpread { at: Some(0) },
        ),
        (
            pc(chord(&[], 0, 0)),
            Error::InvalidLength {
                length: ms(0),
                at: Some(0),
            },
        ),
        (
            track(
                guitar(),
                Style::Strums,
                vec![note(60, 0, 100), Event::Chord(chord(&[60, 64], 0, 10))],
            ),
            Error::InvalidSpread { at: Some(1) },
        ),
        (
            alone(vec![note(200, 0, 100)]).gain_db(f64::INFINITY),
            Error::InvalidKey {
                key: 200,
                at: Some(0),
            },
        ),
        (
            alone(vec![note(60, 0, 100)]).gain_db(f64::INFINITY),
            Error::InvalidGain {
                gain_db: f64::INFINITY,
                at: None,
            },
        ),
    ];
    for (track, error) in cases {
        assert_eq!(session().plan(&track), Err(error));
    }
    let good = alone(vec![note(60, 0, 100)]);
    assert_eq!(session().a4(0.0).plan(&good), Err(Error::InvalidA4(0.0)));
    let mut offsets = [0.0; 12];
    offsets[2] = f64::NAN;
    let table = Tuning::Table(TuningTable::twelve(offsets));
    assert_eq!(
        session().tuning(table).plan(&good),
        Err(Error::InvalidTuning {
            line: 3,
            what: "offset not finite"
        })
    );
    assert_eq!(Session::new(7), Err(Error::InvalidSampleRate(7)));
    let plan = session().plan(&good).unwrap();
    assert_eq!(
        Renderer::new(44_100).unwrap().render_clip(&plan.clips()[0]),
        Err(Error::InvalidSampleRate(44_100))
    );
}

#[test]
fn refuses_what_a_voice_cannot_sing() {
    let voice = Voice::new(Singer::female());
    let hums = voice.clone().phone(Phone::Hum);
    let odd = Vowel::Formants(VowelFormants::new(900.0, 400.0));
    let unsupported = |what| Error::Unsupported {
        instrument: InstrumentKind::Voice,
        what,
    };
    let first = sung(60, 0, 100);
    let then = |note: TrackNote| vec![first.clone(), note];
    let melody = Style::Melody;
    let long: Vec<TrackNote> = (0..4)
        .map(|i| sung(60 + i, i64::from(i) * 16_000, 16_000))
        .collect();
    let cases = [
        (
            Voice::new(Singer::male().breath(4.0)),
            melody.clone(),
            vec![],
            Error::InvalidSinger { field: "breath" },
        ),
        (
            voice.clone().phone(odd),
            Style::Single,
            then(first.clone()),
            Error::InvalidVowel { at: None },
        ),
        (
            voice.clone(),
            melody.clone(),
            then(sung(62, 100, 100).phone(odd)),
            Error::InvalidVowel { at: Some(1) },
        ),
        (
            voice.clone(),
            melody.clone(),
            then(sung(62, 100, 100).phone(Phone::Hum)),
            unsupported(Capability::Phone),
        ),
        (
            hums.clone(),
            melody.clone(),
            then(sung(62, 100, 100).phone(Vowel::A)),
            unsupported(Capability::Phone),
        ),
        (
            voice.clone(),
            melody.clone(),
            then(sung(60, 100, 100).join(Join::Slur)),
            unsupported(Capability::Slur),
        ),
        (
            voice.clone(),
            melody.clone(),
            then(sung(127, 100, 100)),
            Error::InvalidPitch {
                hz: crate::plan::tuning::key_hz(127, 0.0, 440.0),
                at: Some(1),
            },
        ),
        (
            voice.clone(),
            melody.clone(),
            then(sung(62, 50, 100)),
            Error::InvalidEvent { at: 1 },
        ),
        (
            voice,
            melody.clone(),
            long,
            Error::InvalidLength {
                length: ms(64_000),
                at: Some(0),
            },
        ),
    ];
    for (voice, style, notes, error) in cases {
        let events = notes.into_iter().map(Event::Note).collect();
        let track = Track::new(Instrument::Voice(voice), style, events);
        assert_eq!(session().plan(&track), Err(error), "{track:?}");
    }
    let events = vec![Event::Note(first.clone().phone(Phone::Hum))];
    let track = Track::new(Instrument::Voice(hums), melody.clone(), events);
    assert!(session().plan(&track).is_ok());
    let events = vec![Event::Note(first.phone(Vowel::A))];
    let error = Error::Unsupported {
        instrument: InstrumentKind::Piano,
        what: Capability::Phone,
    };
    assert_eq!(
        session().plan(&Track::new(piano(), melody, events)),
        Err(error)
    );
}

#[test]
fn refuses_an_emphasis_at_its_event() {
    let refused = |instrument, style, event| {
        let track = Track::new(instrument, style, vec![note(60, 0, 100), event]);
        session().plan(&track).unwrap_err()
    };
    let single = |event| {
        let track = Track::new(guitar(), Style::Single, vec![event]);
        session().plan(&track).unwrap_err()
    };
    let unsupported = |instrument| Error::Unsupported {
        instrument,
        what: Capability::Emphasis,
    };
    let harpsichord = || Instrument::Harpsichord(Harpsichord::default());
    let bad = |emphasis: Vec<f64>| Event::Chord(chord(&[60, 64], 400, 100).emphasis(emphasis));
    let played =
        |emphasis| Event::Note(TrackNote::new(Pitch::Key(60), ms(100), ms(100)).emphasis(emphasis));
    // Out of range or not one per note, before what is not supported.
    for emphasis in [vec![0.5, 1.5], vec![0.5], vec![0.0, f64::NAN]] {
        for style in [Style::Strums, Style::Harmony(Lead::None)] {
            assert_eq!(
                refused(guitar(), style, bad(emphasis.clone())),
                Error::InvalidEmphasis { at: Some(1) }
            );
        }
        assert_eq!(
            single(bad(emphasis)),
            Error::InvalidEmphasis { at: Some(0) }
        );
    }
    for style in [Style::Melody, Style::Strums, Style::Harmony(Lead::Highest)] {
        assert_eq!(
            refused(guitar(), style.clone(), played(-2.0)),
            Error::InvalidEmphasis { at: Some(1) }
        );
        // Every instrument that strums has an emphasis.
        if style != Style::Strums {
            assert_eq!(
                refused(harpsichord(), style, played(1.0)),
                unsupported(InstrumentKind::Harpsichord)
            );
        }
    }
    assert_eq!(
        refused(
            harpsichord(),
            Style::Harmony(Lead::None),
            bad(vec![0.5, 0.0])
        ),
        unsupported(InstrumentKind::Harpsichord)
    );
    // A chord struck as notes, on an instrument without level-1 chords.
    let track = |emphasis| {
        let plain = Instrument::PlainTone(PlainTone::default());
        session().plan(&Track::new(plain, Style::Single, vec![bad(emphasis)]))
    };
    assert_eq!(
        track(vec![0.5, 2.0]),
        Err(Error::InvalidEmphasis { at: Some(0) })
    );
    assert_eq!(
        track(vec![0.5, 0.0]),
        Err(unsupported(InstrumentKind::PlainTone))
    );
    assert_eq!(track(vec![0.0, 0.0]), track(vec![]));
}
