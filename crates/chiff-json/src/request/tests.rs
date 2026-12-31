use chiff::{
    Accent, Chord, Clarinet, ClarinetKind, ClarinetSound, Claves, Direction, Flute, FluteKind,
    FluteSound, Guitar, GuitarAttack, GuitarKind, Harp, HarpKind, Harpsichord,
    HarpsichordRegistration, HarpsichordStop, Hit, Join, Metronome, Micros, Note, Onset, Organ,
    OrganStop, OrganTouch, PalmMute, Phone, Piano, PianoKind, PianoPedal, PlainTone, Registration,
    Run, Singer, Spread, Step, Strength, Swell, Voice, VoiceBlend, VoiceType, Vowel, VowelFormants,
    VowelSet,
};

use super::*;

/// The sound of a request; `start_only` is checked in `lib.rs`.
fn parse(json: &str) -> Result<Sound, ReadError> {
    super::parse(json).map(|request| request.sound)
}

#[test]
fn reads_every_field_and_the_setters_defaults() {
    let cases = [
        (
            r#"{"note": {"instrument": {"plain_tone": {}}, "hz": 440.5, "length": 250000}}"#,
            Sound::Note(Note::new(
                Instrument::PlainTone(PlainTone::default()),
                440.5,
                Micros(250_000),
            )),
        ),
        (
            r#"{"note": {"instrument": {"flute": {"sound": {"only": "alto"}}}, "hz": 0.1,
                    "length": 1, "seed": 18446744073709551615,
                    "onset": {"tongued": {"attack_fraction": 0.3}}, "key": 79}}"#,
            Sound::Note(
                Note::new(
                    Instrument::Flute(Flute::default().sound(FluteSound::Only(FluteKind::Alto))),
                    0.1,
                    Micros(1),
                )
                .seed(u64::MAX)
                .onset(Onset::Tongued {
                    attack_fraction: 0.3,
                })
                .key(79),
            ),
        ),
        (
            r#"{"run": {"instrument": {"clarinet": {}}, "seed": 7, "steps": [
                    {"note": {"hz": 220, "length": 100000}},
                    {"rest": 20000},
                    {"note": {"hz": 330, "length": 100000, "join": "slur", "key": 127}},
                    {"note": {"hz": 440, "length": 100000,
                              "join": {"onset": "natural"}}}]}}"#,
            Sound::Run(
                Run::new(
                    Instrument::Clarinet(Clarinet::default()),
                    vec![
                        Step::note(220.0, Micros(100_000)),
                        Step::rest(Micros(20_000)),
                        Step::joined(330.0, Micros(100_000), Join::Slur).key(127),
                        Step::joined(440.0, Micros(100_000), Join::Onset(Onset::Natural)),
                    ],
                )
                .seed(7),
            ),
        ),
        (
            r#"{"chord": {"instrument": {"guitar": {"kind": "classical",
                    "attack": "pick"}}, "hz": [110, 220], "length": 2000000,
                    "accent": {"index": 1, "boost_db": 3.5}, "direction": "falling",
                    "spread": {"offsets": [10000, 0]}, "emphasis": [-0.25, 1], "seed": 3}}"#,
            Sound::Chord(
                Chord::new(
                    Instrument::Guitar(
                        Guitar::default()
                            .kind(GuitarKind::Classical)
                            .attack(GuitarAttack::Pick),
                    ),
                    vec![110.0, 220.0],
                    Micros(2_000_000),
                )
                .accent(Accent::new(1, 3.5))
                .direction(Direction::Falling)
                .spread(Spread::Offsets(vec![Micros(10_000), Micros(0)]))
                .emphasis(vec![-0.25, 1.0])
                .seed(3),
            ),
        ),
        (
            r#"{"note": {"instrument": {"harp": {}}, "hz": 440, "length": 1,
                    "emphasis": 0.75, "palm_mute": 101}}"#,
            Sound::Note(
                Note::new(Instrument::Harp(Harp::default()), 440.0, Micros(1))
                    .emphasis(0.75)
                    .palm_mute(PalmMute::FIRM),
            ),
        ),
        (
            r#"{"hit": {"instrument": {"claves": {}}, "strength": "accented",
                    "seed": 3}}"#,
            Sound::Hit(
                Hit::new(Instrument::Claves(Claves::default()))
                    .strength(Strength::Accented)
                    .seed(3),
            ),
        ),
        (
            r#"{"hit": {"instrument": {"claves": {}}, "strength": "plain"}}"#,
            Sound::Hit(Hit::new(Instrument::Claves(Claves::default())).strength(Strength::Plain)),
        ),
        (
            r#"{"hit": {"instrument": {"metronome": {}}}}"#,
            Sound::Hit(Hit::new(Instrument::Metronome(Metronome::default()))),
        ),
        (
            r#"{"chord": {"instrument": {"harp": {}}, "hz": [], "length": 5}}"#,
            Sound::Chord(Chord::new(
                Instrument::Harp(Harp::default()),
                vec![],
                Micros(5),
            )),
        ),
    ];
    for (json, sound) in cases {
        assert_eq!(parse(json).unwrap(), sound, "{json}");
    }
}

#[test]
fn reads_the_other_variants_and_explicit_nulls() {
    let note = |instrument| Sound::Note(Note::new(instrument, 440.0, Micros(1)));
    let cases = [
        (
            r#"{"note": {"instrument": {"piano": {}}, "hz": 440, "length": 1,
                    "onset": "natural"}}"#,
            note(Instrument::Piano(Piano::default())),
        ),
        (
            r#"{"note": {"instrument": {"piano": {"kind": "upright", "pedal": "down"}},
                    "hz": 440, "length": 1}}"#,
            note(Instrument::Piano(
                Piano::default()
                    .kind(PianoKind::Upright)
                    .pedal(PianoPedal::Down),
            )),
        ),
        (
            r#"{"note": {"instrument": {"harp": {"kind": "folk"}}, "hz": 440, "length": 1}}"#,
            note(Instrument::Harp(Harp::default().kind(HarpKind::Folk))),
        ),
        (
            r#"{"note": {"instrument": {"harpsichord": {}}, "hz": 440, "length": 1}}"#,
            note(Instrument::Harpsichord(Harpsichord::default())),
        ),
        (
            r#"{"note": {"instrument": {"harpsichord": {"registration":
                    ["lute_8", "back_8", "front_8", "choir_4", "lute_8"]}}, "hz": 440, "length": 1}}"#,
            note(Instrument::Harpsichord(
                Harpsichord::default()
                    .registration(HarpsichordRegistration::new(HarpsichordStop::ALL)),
            )),
        ),
        (
            r#"{"note": {"instrument": {"harpsichord": {"registration": []}},
                    "hz": 440, "length": 1}}"#,
            note(Instrument::Harpsichord(
                Harpsichord::default().registration(HarpsichordRegistration::new(&[])),
            )),
        ),
        (
            r#"{"note": {"instrument": {"flute": {}}, "hz": 440, "length": 1}}"#,
            note(Instrument::Flute(Flute::default())),
        ),
        (
            r#"{"run": {"instrument": {"flute": {"sound": "blend"}}, "steps": [
                    {"note": {"hz": 440, "length": 1,
                    "join": {"onset": {"tongued": {"attack_fraction": 0.5}}}}}]}}"#,
            Sound::Run(Run::new(
                Instrument::Flute(Flute::default()),
                vec![Step::joined(
                    440.0,
                    Micros(1),
                    Join::Onset(Onset::Tongued {
                        attack_fraction: 0.5,
                    }),
                )],
            )),
        ),
        (
            r#"{"chord": {"instrument": {"guitar": {"kind": "arch_top",
                    "attack": "finger"}}, "hz": [440], "length": 1, "accent": null, "palm_mute": 40,
                    "direction": "rising", "spread": "natural"}}"#,
            Sound::Chord(
                Chord::new(
                    Instrument::Guitar(
                        Guitar::default()
                            .kind(GuitarKind::ArchTop)
                            .attack(GuitarAttack::Finger),
                    ),
                    vec![440.0],
                    Micros(1),
                )
                .palm_mute(PalmMute::percent(40)),
            ),
        ),
        (
            r#"{"chord": {"instrument": {"guitar": {"attack": null}}, "hz": [440],
                    "length": 1}}"#,
            Sound::Chord(Chord::new(
                Instrument::Guitar(Guitar::default()),
                vec![440.0],
                Micros(1),
            )),
        ),
    ];
    for (json, sound) in cases {
        assert_eq!(parse(json).unwrap(), sound, "{json}");
    }
    for (number, vibrato) in [("0", 0.0), ("0.25", 0.25), ("1", 1.0)] {
        let json = format!(
            r#"{{"note": {{"instrument": {{"flute": {{"vibrato": {number}}}}},
                    "hz": 440, "length": 1}}}}"#
        );
        assert_eq!(
            parse(&json).unwrap(),
            note(Instrument::Flute(Flute::default().vibrato(vibrato))),
            "{json}"
        );
    }
    for (name, kind) in [
        ("bass", ClarinetKind::Bass),
        ("b_flat", ClarinetKind::BFlat),
    ] {
        let json = format!(
            r#"{{"note": {{"instrument": {{"clarinet": {{"sound": {{"only": "{name}"}}}}}},
                    "hz": 440, "length": 1}}}}"#
        );
        let sound = ClarinetSound::Only(kind);
        assert_eq!(
            parse(&json).unwrap(),
            note(Instrument::Clarinet(Clarinet::default().sound(sound))),
            "{json}"
        );
    }
    for (name, kind) in [
        ("bass", FluteKind::Bass),
        ("concert", FluteKind::Concert),
        ("piccolo", FluteKind::Piccolo),
    ] {
        let json = format!(
            r#"{{"note": {{"instrument": {{"flute": {{"sound": {{"only": "{name}"}}}}}},
                    "hz": 440, "length": 1}}}}"#
        );
        assert_eq!(
            parse(&json).unwrap(),
            note(Instrument::Flute(
                Flute::default().sound(FluteSound::Only(kind))
            )),
            "{json}"
        );
    }
}

#[test]
fn reads_the_examples_of_the_json_doc() {
    let doc = include_str!("../../../../doc/dev/json.md");
    let (_, examples) = doc.split_once("\n### Examples\n").unwrap();
    let (requests, _) = examples.split_once("\n## Sessions and tracks\n").unwrap();
    let examples: Vec<Sound> = requests
        .split("```json\n")
        .skip(1)
        .map(|block| parse(&block[..block.find("```").unwrap()]).unwrap())
        .collect();
    let expected = [
        Sound::Note(
            Note::new(
                Instrument::Flute(
                    Flute::default()
                        .sound(FluteSound::Only(FluteKind::Alto))
                        .vibrato(0.5),
                ),
                440.0,
                Micros(500_000),
            )
            .seed(7)
            .onset(Onset::Tongued {
                attack_fraction: 0.5,
            }),
        ),
        Sound::Run(
            Run::new(
                Instrument::Clarinet(Clarinet::default()),
                vec![
                    Step::note(220.0, Micros(250_000)),
                    Step::joined(246.94, Micros(250_000), Join::Slur),
                    Step::rest(Micros(50_000)),
                    Step::joined(261.63, Micros(500_000), Join::Onset(Onset::Natural)),
                ],
            )
            .seed(1),
        ),
        Sound::Chord(
            Chord::new(
                Instrument::Guitar(
                    Guitar::default()
                        .kind(GuitarKind::Classical)
                        .attack(GuitarAttack::Finger),
                ),
                vec![98.0, 146.83, 196.0],
                Micros(2_000_000),
            )
            .accent(Accent::new(2, 3.0))
            .direction(Direction::Falling)
            .spread(Spread::Offsets(vec![
                Micros(40_000),
                Micros(20_000),
                Micros(0),
            ])),
        ),
        Sound::Run(
            Run::new(
                Instrument::Voice(
                    Voice::new(Singer::female().breath(1.5))
                        .phone(Vowel::O)
                        .blend(VoiceBlend::Among),
                ),
                vec![
                    Step::note(392.0, Micros(400_000)),
                    Step::sung(440.0, Micros(600_000), Join::Auto, Vowel::A),
                ],
            )
            .seed(69),
        ),
        Sound::Hit(Hit::new(Instrument::Claves(Claves::default())).strength(Strength::Accented)),
    ];
    assert_eq!(examples, expected);
}

#[test]
fn a_missing_flute_sound_or_vibrato_is_the_default_and_null_is_refused() {
    let flute = |sound: &str| {
        parse(&format!(
            r#"{{"note": {{"instrument": {{"flute": {{{sound}}}}}, "hz": 440,
                    "length": 1}}}}"#
        ))
    };
    assert_eq!(
        flute("").unwrap(),
        Sound::Note(Note::new(
            Instrument::Flute(Flute::default().sound(FluteSound::Blend).vibrato(1.0)),
            440.0,
            Micros(1)
        ))
    );
    assert!(flute(r#""sound": null"#).is_err());
    assert!(flute(r#""vibrato": null"#).is_err());
}

#[test]
fn reads_an_organ_by_its_stops_and_touch() {
    let organ = |fields: &str| {
        let json = format!(
            r#"{{"note": {{"instrument": {{"organ": {{{fields}}}}}, "hz": 440,
                    "length": 1}}}}"#
        );
        match parse(&json).unwrap() {
            Sound::Note(note) => note.instrument,
            sound => panic!("{sound:?}"),
        }
    };
    assert_eq!(organ(""), Instrument::Organ(Organ::default()));
    assert_eq!(
        organ(
            r#""registration": ["gedackt_8", "principal_8", "octave_4", "quint_2_2_3",
                    "superoctave_2", "mixture_iv", "trumpet_8", "oboe_8", "oboe_8",
                    "bourdon_16", "flute_4", "krummhorn_8"],
                    "touch": "detached""#
        ),
        Instrument::Organ(
            Organ::default()
                .registration(Registration::new(OrganStop::ALL))
                .touch(OrganTouch::Detached)
        )
    );
    assert_eq!(
        organ(r#""registration": [], "touch": "legato""#),
        Instrument::Organ(Organ::default().registration(Registration::new(&[])))
    );
    assert_eq!(
        organ(r#""touch": "articulated""#),
        Instrument::Organ(Organ::default().touch(OrganTouch::Articulated))
    );
    for (percent, swell) in [
        ("100", Swell::OPEN),
        ("40", Swell::percent(40)),
        ("0", Swell::CLOSED),
    ] {
        assert_eq!(
            organ(&format!(r#""swell": {percent}"#)),
            Instrument::Organ(Organ::default().swell(swell))
        );
    }
}

#[test]
fn reads_a_voice_and_leaves_out_what_is_its_default() {
    let instrument = |voice: &str| {
        let json = format!(
            r#"{{"note": {{"instrument": {{"voice": {voice}}}, "hz": 220, "length": 1}}}}"#
        );
        match parse(&json) {
            Ok(Sound::Note(note)) => Ok(note.instrument),
            Ok(sound) => panic!("{sound:?}"),
            Err(error) => Err(error),
        }
    };
    let read = |voice: &str| instrument(voice).unwrap_or_else(|e| panic!("{voice}: {e}"));
    assert_eq!(
        read(r#"{"singer": {"base": "male"}}"#),
        Instrument::Voice(Voice::new(Singer::male()))
    );
    assert_eq!(
        read(
            r#"{"singer": {"base": "female", "formant_scale": 1.1, "f2_scale": 0.9,
                    "tilt_db": -3, "breath": 1.5,
                    "vibrato_rate": 5, "vibrato_depth": 40, "attack": 100000},
                    "phone": {"vowel": {"formants": {"f1": 400, "f2": 1800, "f3": 2600}}},
                    "vowel_set": "classical", "vibrato": 0.5, "blend": "among",
                    "approach_for": 300000}"#
        ),
        Instrument::Voice(
            Voice::new(
                Singer::female()
                    .formant_scale(1.1)
                    .f2_scale(0.9)
                    .tilt_db(-3.0)
                    .breath(1.5)
                    .vibrato_rate(5.0)
                    .vibrato_depth(40.0)
                    .attack(Micros(100_000))
            )
            .phone(Vowel::Formants(
                VowelFormants::new(400.0, 1800.0).f3(2600.0)
            ))
            .vowel_set(VowelSet::Classical)
            .vibrato(0.5)
            .blend(VoiceBlend::Among)
            .approach_for(Micros(300_000))
        )
    );
    assert_eq!(
        read(r#"{"singer": {"base": "male", "persona": 7, "tilt_db": 1, "vibrato_rate": 5}}"#),
        Instrument::Voice(Voice::new(
            Singer::male().persona(7).tilt_db(1.0).vibrato_rate(5.0)
        ))
    );
    for (base, voice_type) in [
        ("bass", VoiceType::Bass),
        ("baritone", VoiceType::Baritone),
        ("tenor", VoiceType::Tenor),
        ("alto", VoiceType::Alto),
        ("mezzo", VoiceType::Mezzo),
        ("soprano", VoiceType::Soprano),
    ] {
        assert_eq!(
            read(&format!(
                r#"{{"singer": {{"base": "{base}", "persona": 7}}}}"#
            )),
            Instrument::Voice(Voice::new(voice_type.singer().persona(7)))
        );
    }
    let male = || Voice::new(Singer::male());
    for (voice, expected) in [
        (r#""phone": "hum""#, male().phone(Phone::Hum)),
        (
            r#""phone": {"vowel": "o"}, "vowel_set": "contemporary", "blend": "lead""#,
            male().phone(Vowel::O).blend(VoiceBlend::Lead),
        ),
        (
            r#""phone": {"vowel": {"formants": {"f1": 300, "f2": 900, "f3": null}}}"#,
            male().phone(Vowel::Formants(VowelFormants::new(300.0, 900.0))),
        ),
        (r#""phone": {"vowel": "e"}"#, male().phone(Vowel::E)),
        (r#""phone": {"vowel": "u"}"#, male().phone(Vowel::U)),
        (
            r#""phone": {"vowel": {"formants": {"f1": 300, "f2": 900}}}"#,
            male().phone(Vowel::Formants(VowelFormants::new(300.0, 900.0))),
        ),
        (r#""approach_for": null, "blend": "alone""#, male()),
    ] {
        let json = format!(r#"{{"singer": {{"base": "male"}}, {voice}}}"#);
        assert_eq!(read(&json), Instrument::Voice(expected), "{json}");
    }
    for voice in [
        "{}",
        r#"{"singer": {}}"#,
        r#"{"singer": {"base": "male", "kind": "male"}}"#,
        r#"{"singer": {"base": "male", "persona": "typical"}}"#,
        r#"{"singer": {"base": "male", "closing": 0.2}}"#,
        r#"{"singer": {"base": "male", "h1_boost_db": 1}}"#,
        r#"{"singer": {"base": "male", "persona": -1}}"#,
        r#"{"singer": {"base": "male"}, "phone": null}"#,
        r#"{"singer": {"base": "male"}, "phone": "a"}"#,
        r#"{"singer": {"base": "male"}, "phone": {"vowel": {"formants":
                {"f1": 300, "f2": 900, "f4": 3000}}}}"#,
        r#"{"singer": {"base": "male"}, "vowel_set": null}"#,
        r#"{"singer": {"base": "male"}, "vibrato": null}"#,
        r#"{"singer": {"base": "male"}, "blend": null}"#,
        r#"{"singer": {"base": "male"}, "preview": {"high_band": true}}"#,
        r#"{"singer": {"base": "male"}, "vowel": "a"}"#,
    ] {
        assert!(instrument(voice).is_err(), "{voice}");
    }
    for field in [
        "persona",
        "formant_scale",
        "f2_scale",
        "tilt_db",
        "vibrato_rate",
        "breath",
        "vibrato_depth",
        "attack",
    ] {
        let voice = format!(r#"{{"singer": {{"base": "male", "{field}": null}}}}"#);
        assert!(instrument(&voice).is_err(), "{voice}");
    }
}

#[test]
fn reads_a_phone_on_a_step_and_null_as_none() {
    let json = r#"{"run": {"instrument": {"voice": {"singer": {"base": "male"}}},
            "steps": [{"note": {"hz": 220, "length": 1, "phone": {"vowel": "i"}}},
                      {"note": {"hz": 247, "length": 1, "join": "slur", "phone": "hum"}},
                      {"note": {"hz": 262, "length": 1, "phone": null}}]}}"#;
    assert_eq!(
        parse(json).unwrap(),
        Sound::Run(Run::new(
            Instrument::Voice(Voice::new(Singer::male())),
            vec![
                Step::sung(220.0, Micros(1), Join::Auto, Vowel::I),
                Step::sung(247.0, Micros(1), Join::Slur, Phone::Hum),
                Step::note(262.0, Micros(1)),
            ],
        ))
    );
}

#[test]
fn reads_hz_bit_exactly() {
    let json = r#"{"note": {"instrument": {"plain_tone": {}}, "hz": 1018.7052305878885,
            "length": 1}}"#;
    let Sound::Note(note) = parse(json).unwrap() else {
        panic!("not a note");
    };
    assert_eq!(note.hz.to_bits(), 1_018.705_230_587_888_5_f64.to_bits());
}

#[test]
fn rejects_unknown_and_missing_fields() {
    for json in [
        r#"{"note": {"instrument": {"plain_tone": {}}, "hz": 440, "length": 1, "gain": 2}}"#,
        r#"{"note": {"instrument": {"plain_tone": {"x": 1}}, "hz": 440, "length": 1}}"#,
        r#"{"note": {"instrument": "plain_tone", "hz": 440, "length": 1}}"#,
        r#"{"note": {"instrument": {"plain_tone": {}}, "hz": 440}}"#,
        r#"{"note": {"instrument": {"plain_tone": {}}, "hz": 440, "length": 1.5}}"#,
        r#"{"note": {"instrument": {"flute": {}}, "hz": 440, "length": 1,
                "onset": {"tongued": {"attack_fraction": 0.5, "x": 1}}}}"#,
        r#"{"run": {"instrument": {"flute": {}}, "steps": [{"note": {"hz": 440,
                "length": 1, "join": {"onset": {"tongued": {"attack_fraction": 0.5,
                "x": 1}}}}}]}}"#,
        r#"{"Note": {"instrument": {"PlainTone": {}}, "hz": 440, "length": 1}}"#,
        r#"{"note": {"instrument": {"plain_tone": {}}, "hz": 440, "length": 1},
                "run": {"instrument": {"plain_tone": {}}, "steps": []}}"#,
        r#"{"note": {"instrument": {"flute": {"sound": null}}, "hz": 440, "length": 1}}"#,
        r#"{"hit": {"instrument": {"claves": {}}, "strength": null}}"#,
        r#"{"hit": {"instrument": {"claves": {}}, "seed": null}}"#,
        r#"{"hit": {"instrument": {"claves": {}}, "hz": 440}}"#,
        r#"{"hit": {}}"#,
        r#"{"note": {"instrument": {"harpsichord": {"registration": null}}, "hz": 440,
                "length": 1}}"#,
        r#"{"note": {"instrument": {"harpsichord": {"registration": ["back8"]}},
                "hz": 440, "length": 1}}"#,
        r#"{"note": {"instrument": {"organ": {"registration": null}}, "hz": 440,
                "length": 1}}"#,
        r#"{"note": {"instrument": {"organ": {"registration": ["principal8"]}},
                "hz": 440, "length": 1}}"#,
        r#"{"note": {"instrument": {"organ": {"touch": null}}, "hz": 440, "length": 1}}"#,
        r#"{"note": {"instrument": {"organ": {"swell": -1}}, "hz": 440, "length": 1}}"#,
        r#"{"note": {"instrument": {"organ": {"swell": 0.5}}, "hz": 440, "length": 1}}"#,
        r#"{"note": {"instrument": {"organ": {"stops": []}}, "hz": 440, "length": 1}}"#,
        "",
        "{",
    ] {
        assert!(parse(json).is_err(), "{json}");
    }
}
