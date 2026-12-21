//! The sound requested through the C interface, read from JSON in the
//! shape doc/c-interface.md gives; keep the two in step (a test reads
//! the examples there).
//!
//! The JSON follows the Rust types of `chiff` in serde's externally
//! tagged representation, every name in snake_case: `{"note": {..}}`,
//! unit variants as strings, lengths and offsets in whole microseconds.
//! Fields a constructor takes are required; fields a setter sets may be
//! left out and take the setter's default. Unknown fields are refused.

use chiff::{
    Accent, Chord, Clarinet, Claves, Direction, Flute, FluteKind, FluteSound, Guitar, GuitarAttack,
    GuitarStrings, Harp, Harpsichord, Hit, Instrument, Join, Metronome, Micros, Note, Onset, Organ,
    OrganStop, OrganTouch, Piano, PlainTone, Registration, Run, Sound, Spread, Step, Strength,
};
use serde::Deserialize;

/// Reads a sound from its JSON request.
pub(crate) fn parse(json: &str) -> Result<Sound, serde_json::Error> {
    serde_json::from_str::<SoundJson>(json).map(Sound::from)
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum SoundJson {
    Note(NoteJson),
    Run(RunJson),
    Chord(ChordJson),
    Hit(HitJson),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoteJson {
    instrument: InstrumentJson,
    hz: f64,
    length: i64,
    #[serde(default)]
    seed: u64,
    #[serde(default)]
    onset: OnsetJson,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
enum OnsetJson {
    #[default]
    Natural,
    Tongued {
        attack_fraction: f64,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunJson {
    instrument: InstrumentJson,
    steps: Vec<StepJson>,
    #[serde(default)]
    seed: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum StepJson {
    Note(StepNoteJson),
    Rest(i64),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StepNoteJson {
    hz: f64,
    length: i64,
    #[serde(default)]
    join: JoinJson,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum JoinJson {
    #[default]
    Auto,
    Slur,
    Onset(OnsetJson),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChordJson {
    instrument: InstrumentJson,
    hz: Vec<f64>,
    length: i64,
    #[serde(default)]
    accent: Option<AccentJson>,
    #[serde(default)]
    direction: DirectionJson,
    #[serde(default)]
    spread: SpreadJson,
    #[serde(default)]
    seed: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HitJson {
    instrument: InstrumentJson,
    #[serde(default)]
    strength: StrengthJson,
    #[serde(default)]
    seed: u64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum StrengthJson {
    #[default]
    Plain,
    Accented,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AccentJson {
    index: usize,
    boost_db: f64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum DirectionJson {
    #[default]
    Rising,
    Falling,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum SpreadJson {
    #[default]
    Natural,
    Offsets(Vec<i64>),
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum InstrumentJson {
    PlainTone(Empty),
    Piano(Empty),
    Harp(Empty),
    Harpsichord(Empty),
    Guitar(GuitarJson),
    Flute(FluteJson),
    Clarinet(Empty),
    Organ(OrganJson),
    Claves(Empty),
    Metronome(Empty),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FluteJson {
    #[serde(default)]
    sound: FluteSoundJson,
    #[serde(default = "full_vibrato")]
    vibrato: f64,
}

fn full_vibrato() -> f64 {
    Flute::default().vibrato
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum FluteSoundJson {
    #[default]
    Blend,
    Only(FluteKindJson),
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum FluteKindJson {
    Bass,
    Alto,
    Concert,
    Piccolo,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OrganJson {
    #[serde(default)]
    registration: RegistrationJson,
    #[serde(default)]
    touch: OrganTouchJson,
}

#[derive(Deserialize)]
struct RegistrationJson(Vec<OrganStopJson>);

impl Default for RegistrationJson {
    fn default() -> RegistrationJson {
        RegistrationJson(vec![OrganStopJson::Principal8, OrganStopJson::Octave4])
    }
}

#[derive(Deserialize, Clone, Copy)]
enum OrganStopJson {
    #[serde(rename = "gedackt_8")]
    Gedackt8,
    #[serde(rename = "principal_8")]
    Principal8,
    #[serde(rename = "octave_4")]
    Octave4,
    #[serde(rename = "quint_2_2_3")]
    Quint2_2_3,
    #[serde(rename = "superoctave_2")]
    Superoctave2,
    #[serde(rename = "mixture_iv")]
    MixtureIV,
    #[serde(rename = "trumpet_8")]
    Trumpet8,
    #[serde(rename = "oboe_8")]
    Oboe8,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum OrganTouchJson {
    #[default]
    Legato,
    Detached,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GuitarJson {
    #[serde(default)]
    strings: GuitarStringsJson,
    #[serde(default)]
    attack: Option<GuitarAttackJson>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum GuitarStringsJson {
    #[default]
    Steel,
    Nylon,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum GuitarAttackJson {
    Pick,
    Finger,
}

impl From<SoundJson> for Sound {
    fn from(sound: SoundJson) -> Sound {
        match sound {
            SoundJson::Note(note) => Sound::Note(
                Note::new(note.instrument.into(), note.hz, Micros(note.length))
                    .seed(note.seed)
                    .onset(note.onset.into()),
            ),
            SoundJson::Run(run) => Sound::Run(
                Run::new(
                    run.instrument.into(),
                    run.steps.into_iter().map(Step::from).collect(),
                )
                .seed(run.seed),
            ),
            SoundJson::Chord(chord) => {
                let mut built = Chord::new(chord.instrument.into(), chord.hz, Micros(chord.length))
                    .direction(chord.direction.into())
                    .spread(chord.spread.into())
                    .seed(chord.seed);
                if let Some(accent) = chord.accent {
                    built = built.accent(Accent::new(accent.index, accent.boost_db));
                }
                Sound::Chord(built)
            }
            SoundJson::Hit(hit) => Sound::Hit(
                Hit::new(hit.instrument.into())
                    .strength(match hit.strength {
                        StrengthJson::Plain => Strength::Plain,
                        StrengthJson::Accented => Strength::Accented,
                    })
                    .seed(hit.seed),
            ),
        }
    }
}

impl From<OnsetJson> for Onset {
    fn from(onset: OnsetJson) -> Onset {
        match onset {
            OnsetJson::Natural => Onset::Natural,
            OnsetJson::Tongued { attack_fraction } => Onset::Tongued { attack_fraction },
        }
    }
}

impl From<StepJson> for Step {
    fn from(step: StepJson) -> Step {
        match step {
            StepJson::Note(note) => Step::joined(note.hz, Micros(note.length), note.join.into()),
            StepJson::Rest(length) => Step::rest(Micros(length)),
        }
    }
}

impl From<JoinJson> for Join {
    fn from(join: JoinJson) -> Join {
        match join {
            JoinJson::Auto => Join::Auto,
            JoinJson::Slur => Join::Slur,
            JoinJson::Onset(onset) => Join::Onset(onset.into()),
        }
    }
}

impl From<DirectionJson> for Direction {
    fn from(direction: DirectionJson) -> Direction {
        match direction {
            DirectionJson::Rising => Direction::Rising,
            DirectionJson::Falling => Direction::Falling,
        }
    }
}

impl From<SpreadJson> for Spread {
    fn from(spread: SpreadJson) -> Spread {
        match spread {
            SpreadJson::Natural => Spread::Natural,
            SpreadJson::Offsets(offsets) => {
                Spread::Offsets(offsets.into_iter().map(Micros).collect())
            }
        }
    }
}

impl From<InstrumentJson> for Instrument {
    fn from(instrument: InstrumentJson) -> Instrument {
        match instrument {
            InstrumentJson::PlainTone(Empty {}) => Instrument::PlainTone(PlainTone::default()),
            InstrumentJson::Piano(Empty {}) => Instrument::Piano(Piano::default()),
            InstrumentJson::Harp(Empty {}) => Instrument::Harp(Harp::default()),
            InstrumentJson::Harpsichord(Empty {}) => {
                Instrument::Harpsichord(Harpsichord::default())
            }
            InstrumentJson::Guitar(guitar) => {
                let mut built = Guitar::default().strings(match guitar.strings {
                    GuitarStringsJson::Steel => GuitarStrings::Steel,
                    GuitarStringsJson::Nylon => GuitarStrings::Nylon,
                });
                if let Some(attack) = guitar.attack {
                    built = built.attack(match attack {
                        GuitarAttackJson::Pick => GuitarAttack::Pick,
                        GuitarAttackJson::Finger => GuitarAttack::Finger,
                    });
                }
                Instrument::Guitar(built)
            }
            InstrumentJson::Flute(flute) => {
                let sound = match flute.sound {
                    FluteSoundJson::Blend => FluteSound::Blend,
                    FluteSoundJson::Only(kind) => FluteSound::Only(match kind {
                        FluteKindJson::Bass => FluteKind::Bass,
                        FluteKindJson::Alto => FluteKind::Alto,
                        FluteKindJson::Concert => FluteKind::Concert,
                        FluteKindJson::Piccolo => FluteKind::Piccolo,
                    }),
                };
                Instrument::Flute(Flute::default().sound(sound).vibrato(flute.vibrato))
            }
            InstrumentJson::Clarinet(Empty {}) => Instrument::Clarinet(Clarinet::default()),
            InstrumentJson::Organ(organ) => {
                let stops: Vec<OrganStop> = organ
                    .registration
                    .0
                    .iter()
                    .map(|&stop| match stop {
                        OrganStopJson::Gedackt8 => OrganStop::Gedackt8,
                        OrganStopJson::Principal8 => OrganStop::Principal8,
                        OrganStopJson::Octave4 => OrganStop::Octave4,
                        OrganStopJson::Quint2_2_3 => OrganStop::Quint2_2_3,
                        OrganStopJson::Superoctave2 => OrganStop::Superoctave2,
                        OrganStopJson::MixtureIV => OrganStop::MixtureIV,
                        OrganStopJson::Trumpet8 => OrganStop::Trumpet8,
                        OrganStopJson::Oboe8 => OrganStop::Oboe8,
                    })
                    .collect();
                Instrument::Organ(
                    Organ::default()
                        .registration(Registration::new(&stops))
                        .touch(match organ.touch {
                            OrganTouchJson::Legato => OrganTouch::Legato,
                            OrganTouchJson::Detached => OrganTouch::Detached,
                        }),
                )
            }
            InstrumentJson::Claves(Empty {}) => Instrument::Claves(Claves::default()),
            InstrumentJson::Metronome(Empty {}) => Instrument::Metronome(Metronome::default()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
                    "onset": {"tongued": {"attack_fraction": 0.3}}}}"#,
                Sound::Note(
                    Note::new(
                        Instrument::Flute(
                            Flute::default().sound(FluteSound::Only(FluteKind::Alto)),
                        ),
                        0.1,
                        Micros(1),
                    )
                    .seed(u64::MAX)
                    .onset(Onset::Tongued {
                        attack_fraction: 0.3,
                    }),
                ),
            ),
            (
                r#"{"run": {"instrument": {"clarinet": {}}, "seed": 7, "steps": [
                    {"note": {"hz": 220, "length": 100000}},
                    {"rest": 20000},
                    {"note": {"hz": 330, "length": 100000, "join": "slur"}},
                    {"note": {"hz": 440, "length": 100000,
                              "join": {"onset": "natural"}}}]}}"#,
                Sound::Run(
                    Run::new(
                        Instrument::Clarinet(Clarinet::default()),
                        vec![
                            Step::note(220.0, Micros(100_000)),
                            Step::rest(Micros(20_000)),
                            Step::joined(330.0, Micros(100_000), Join::Slur),
                            Step::joined(440.0, Micros(100_000), Join::Onset(Onset::Natural)),
                        ],
                    )
                    .seed(7),
                ),
            ),
            (
                r#"{"chord": {"instrument": {"guitar": {"strings": "nylon",
                    "attack": "pick"}}, "hz": [110, 220], "length": 2000000,
                    "accent": {"index": 1, "boost_db": 3.5}, "direction": "falling",
                    "spread": {"offsets": [10000, 0]}, "seed": 3}}"#,
                Sound::Chord(
                    Chord::new(
                        Instrument::Guitar(
                            Guitar::default()
                                .strings(GuitarStrings::Nylon)
                                .attack(GuitarAttack::Pick),
                        ),
                        vec![110.0, 220.0],
                        Micros(2_000_000),
                    )
                    .accent(Accent::new(1, 3.5))
                    .direction(Direction::Falling)
                    .spread(Spread::Offsets(vec![Micros(10_000), Micros(0)]))
                    .seed(3),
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
                Sound::Hit(
                    Hit::new(Instrument::Claves(Claves::default())).strength(Strength::Plain),
                ),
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
                r#"{"note": {"instrument": {"harpsichord": {}}, "hz": 440, "length": 1}}"#,
                note(Instrument::Harpsichord(Harpsichord::default())),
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
                r#"{"chord": {"instrument": {"guitar": {"strings": "steel",
                    "attack": "finger"}}, "hz": [440], "length": 1, "accent": null,
                    "direction": "rising", "spread": "natural"}}"#,
                Sound::Chord(Chord::new(
                    Instrument::Guitar(
                        Guitar::default()
                            .strings(GuitarStrings::Steel)
                            .attack(GuitarAttack::Finger),
                    ),
                    vec![440.0],
                    Micros(1),
                )),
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
    fn reads_the_examples_of_the_c_interface_doc() {
        let doc = include_str!("../../../doc/c-interface.md");
        let examples: Vec<Sound> = doc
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
                            .strings(GuitarStrings::Nylon)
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
            Sound::Hit(
                Hit::new(Instrument::Claves(Claves::default())).strength(Strength::Accented),
            ),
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
                    "superoctave_2", "mixture_iv", "trumpet_8", "oboe_8", "oboe_8"],
                    "touch": "detached""#
            ),
            Instrument::Organ(
                Organ::default()
                    .registration(Registration::new(&OrganStop::ALL))
                    .touch(OrganTouch::Detached)
            )
        );
        assert_eq!(
            organ(r#""registration": [], "touch": "legato""#),
            Instrument::Organ(Organ::default().registration(Registration::new(&[])))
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
            r#"{"note": {"instrument": {"organ": {"registration": null}}, "hz": 440,
                "length": 1}}"#,
            r#"{"note": {"instrument": {"organ": {"registration": ["principal8"]}},
                "hz": 440, "length": 1}}"#,
            r#"{"note": {"instrument": {"organ": {"touch": null}}, "hz": 440, "length": 1}}"#,
            r#"{"note": {"instrument": {"organ": {"stops": []}}, "hz": 440, "length": 1}}"#,
            "",
            "{",
        ] {
            assert!(parse(json).is_err(), "{json}");
        }
    }
}
