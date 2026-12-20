//! The sound requested through the C interface, read from JSON.
//!
//! The JSON follows the Rust types of `chiff` in serde's default
//! representation: enums externally tagged (`{"Note": {..}}`, unit
//! variants as strings), fields named as in Rust, lengths and offsets in
//! whole microseconds. Fields a constructor takes are required; fields a
//! setter sets may be left out and take the setter's default. Unknown
//! fields are rejected.

use chiff::{
    Accent, Chord, Clarinet, Direction, Flute, FluteKind, FluteSound, Guitar, GuitarAttack,
    GuitarStrings, Harp, Harpsichord, Instrument, Join, Micros, Note, Onset, Piano, PlainTone, Run,
    Sound, Spread, Step,
};
use serde::Deserialize;

/// Reads a sound from its JSON request.
pub(crate) fn parse(json: &str) -> Result<Sound, serde_json::Error> {
    serde_json::from_str::<SoundJson>(json).map(Sound::from)
}

#[derive(Deserialize)]
enum SoundJson {
    Note(NoteJson),
    Run(RunJson),
    Chord(ChordJson),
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
struct AccentJson {
    index: usize,
    boost_db: f64,
}

#[derive(Deserialize, Default)]
enum DirectionJson {
    #[default]
    Rising,
    Falling,
}

#[derive(Deserialize, Default)]
enum SpreadJson {
    #[default]
    Natural,
    Offsets(Vec<i64>),
}

#[derive(Deserialize)]
enum InstrumentJson {
    PlainTone(Empty),
    Piano(Empty),
    Harp(Empty),
    Harpsichord(Empty),
    Guitar(GuitarJson),
    Flute(FluteJson),
    Clarinet(Empty),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FluteJson {
    #[serde(default)]
    sound: FluteSoundJson,
}

#[derive(Deserialize, Default)]
enum FluteSoundJson {
    #[default]
    Blend,
    Only(FluteKindJson),
}

#[derive(Deserialize)]
enum FluteKindJson {
    Bass,
    Alto,
    Concert,
    Piccolo,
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
enum GuitarStringsJson {
    #[default]
    Steel,
    Nylon,
}

#[derive(Deserialize)]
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
                Instrument::Flute(Flute::default().sound(match flute.sound {
                    FluteSoundJson::Blend => FluteSound::Blend,
                    FluteSoundJson::Only(kind) => FluteSound::Only(match kind {
                        FluteKindJson::Bass => FluteKind::Bass,
                        FluteKindJson::Alto => FluteKind::Alto,
                        FluteKindJson::Concert => FluteKind::Concert,
                        FluteKindJson::Piccolo => FluteKind::Piccolo,
                    }),
                }))
            }
            InstrumentJson::Clarinet(Empty {}) => Instrument::Clarinet(Clarinet::default()),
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
                r#"{"Note": {"instrument": {"PlainTone": {}}, "hz": 440.5, "length": 250000}}"#,
                Sound::Note(Note::new(
                    Instrument::PlainTone(PlainTone::default()),
                    440.5,
                    Micros(250_000),
                )),
            ),
            (
                r#"{"Note": {"instrument": {"Flute": {"sound": {"Only": "Alto"}}}, "hz": 0.1,
                    "length": 1, "seed": 18446744073709551615,
                    "onset": {"Tongued": {"attack_fraction": 0.3}}}}"#,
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
                r#"{"Run": {"instrument": {"Clarinet": {}}, "seed": 7, "steps": [
                    {"Note": {"hz": 220, "length": 100000}},
                    {"Rest": 20000},
                    {"Note": {"hz": 330, "length": 100000, "join": "Slur"}},
                    {"Note": {"hz": 440, "length": 100000,
                              "join": {"Onset": "Natural"}}}]}}"#,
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
                r#"{"Chord": {"instrument": {"Guitar": {"strings": "Nylon",
                    "attack": "Pick"}}, "hz": [110, 220], "length": 2000000,
                    "accent": {"index": 1, "boost_db": 3.5}, "direction": "Falling",
                    "spread": {"Offsets": [10000, 0]}, "seed": 3}}"#,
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
                r#"{"Chord": {"instrument": {"Harp": {}}, "hz": [], "length": 5}}"#,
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
                r#"{"Note": {"instrument": {"Piano": {}}, "hz": 440, "length": 1,
                    "onset": "Natural"}}"#,
                note(Instrument::Piano(Piano::default())),
            ),
            (
                r#"{"Note": {"instrument": {"Harpsichord": {}}, "hz": 440, "length": 1}}"#,
                note(Instrument::Harpsichord(Harpsichord::default())),
            ),
            (
                r#"{"Note": {"instrument": {"Flute": {}}, "hz": 440, "length": 1}}"#,
                note(Instrument::Flute(Flute::default())),
            ),
            (
                r#"{"Run": {"instrument": {"Flute": {"sound": "Blend"}}, "steps": [
                    {"Note": {"hz": 440, "length": 1,
                    "join": {"Onset": {"Tongued": {"attack_fraction": 0.5}}}}}]}}"#,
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
                r#"{"Chord": {"instrument": {"Guitar": {"strings": "Steel",
                    "attack": "Finger"}}, "hz": [440], "length": 1, "accent": null,
                    "direction": "Rising", "spread": "Natural"}}"#,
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
                r#"{"Chord": {"instrument": {"Guitar": {"attack": null}}, "hz": [440],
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
        for (name, kind) in [
            ("Bass", FluteKind::Bass),
            ("Concert", FluteKind::Concert),
            ("Piccolo", FluteKind::Piccolo),
        ] {
            let json = format!(
                r#"{{"Note": {{"instrument": {{"Flute": {{"sound": {{"Only": "{name}"}}}}}},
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
    fn reads_hz_bit_exactly() {
        let json = r#"{"Note": {"instrument": {"PlainTone": {}}, "hz": 1018.7052305878885,
            "length": 1}}"#;
        let Sound::Note(note) = parse(json).unwrap() else {
            panic!("not a note");
        };
        assert_eq!(note.hz.to_bits(), 1_018.705_230_587_888_5_f64.to_bits());
    }

    #[test]
    fn rejects_unknown_and_missing_fields() {
        for json in [
            r#"{"Note": {"instrument": {"PlainTone": {}}, "hz": 440, "length": 1, "gain": 2}}"#,
            r#"{"Note": {"instrument": {"PlainTone": {"x": 1}}, "hz": 440, "length": 1}}"#,
            r#"{"Note": {"instrument": "PlainTone", "hz": 440, "length": 1}}"#,
            r#"{"Note": {"instrument": {"PlainTone": {}}, "hz": 440}}"#,
            r#"{"Note": {"instrument": {"PlainTone": {}}, "hz": 440, "length": 1.5}}"#,
            r#"{"Note": {"instrument": {"Flute": {}}, "hz": 440, "length": 1,
                "onset": {"Tongued": {"attack_fraction": 0.5, "x": 1}}}}"#,
            r#"{"Run": {"instrument": {"Flute": {}}, "steps": [{"Note": {"hz": 440,
                "length": 1, "join": {"Onset": {"Tongued": {"attack_fraction": 0.5,
                "x": 1}}}}}]}}"#,
            r#"{"Note": {"instrument": {"Flute": {"sound": null}}, "hz": 440, "length": 1}}"#,
            "",
            "{",
        ] {
            assert!(parse(json).is_err(), "{json}");
        }
    }
}
