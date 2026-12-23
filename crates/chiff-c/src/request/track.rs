//! Sessions and tracks read from JSON, in the shape doc/c-interface.md
//! gives ("The session and tracks"), by the rules of the request: the
//! Rust types in snake_case, externally tagged, unknown fields refused,
//! fields a constructor takes required, fields a setter sets defaulting
//! as the setter does.

use chiff::{
    Accent, Data, Error, Event, Expression, Hand, Lead, Micros, NoteEnd, Pedal, Pitch, Session,
    Style, Track, TrackChord, TrackHit, TrackNote, Tuning, TuningTable, Variation,
};
use serde::Deserialize;

use super::{
    AccentJson, DirectionJson, InstrumentJson, JoinJson, PhoneJson, ReadError, SpreadJson,
    StrengthJson, narrow,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SessionJson {
    sample_rate: u32,
    #[serde(default = "a4_hz")]
    a4_hz: f64,
    #[serde(default)]
    tuning: Option<TuningJson>,
}

fn a4_hz() -> f64 {
    440.0
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum TuningJson {
    Table(TableJson),
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum TableJson {
    Equal,
    Twelve([f64; 12]),
    Scala(ScalaJson),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScalaJson {
    scl: String,
    #[serde(default)]
    kbm: Option<String>,
}

/// Why a session could not be made: JSON not of its shape, or an error
/// of `chiff` (its rate, its Scala text).
pub(crate) enum SessionError {
    Json(serde_json::Error),
    Chiff(Error),
}

/// The session `json` describes, given `data`.
pub(crate) fn session(json: &str, data: Data) -> Result<Session, SessionError> {
    let json: SessionJson = serde_json::from_str(json).map_err(SessionError::Json)?;
    let tuning = match json.tuning {
        None | Some(TuningJson::Table(TableJson::Equal)) => TuningTable::equal(),
        Some(TuningJson::Table(TableJson::Twelve(offsets))) => TuningTable::twelve(offsets),
        Some(TuningJson::Table(TableJson::Scala(scala))) => {
            TuningTable::scala(&scala.scl, scala.kbm.as_deref()).map_err(SessionError::Chiff)?
        }
    };
    Ok(Session::new(json.sample_rate)
        .map_err(SessionError::Chiff)?
        .a4(json.a4_hz)
        .tuning(Tuning::Table(tuning))
        .with_data(data))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TrackJson {
    instrument: InstrumentJson,
    style: StyleJson,
    events: Vec<EventJson>,
    #[serde(default)]
    seed: u64,
    #[serde(default)]
    variation: VariationJson,
    #[serde(default)]
    gain_db: f64,
    #[serde(default = "tempo_factor")]
    tempo_factor: f64,
    #[serde(default)]
    sections: Vec<i64>,
    #[serde(default)]
    fade_out_at: Option<i64>,
    #[serde(default)]
    note_end: NoteEndJson,
    #[serde(default)]
    expression: ExpressionJson,
    #[serde(default)]
    pedal: PedalJson,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum ExpressionJson {
    #[default]
    Plain,
    Improvised,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum PedalJson {
    #[default]
    None,
    Improvised,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum NoteEndJson {
    #[default]
    Fade,
    Release,
}

fn tempo_factor() -> f64 {
    1.0
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum StyleJson {
    Single,
    Melody,
    Harmony(HarmonyJson),
    Strums,
    Hits,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HarmonyJson {
    lead: LeadJson,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum LeadJson {
    Highest,
    Given(Vec<(i64, PitchJson)>),
    #[serde(rename = "none")]
    NoLead,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum VariationJson {
    #[default]
    Same,
    PerSound,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum PitchJson {
    Key(i64),
    Exact(ExactJson),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExactJson {
    key: i64,
    cents: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum EventJson {
    Note(NoteEventJson),
    Chord(ChordEventJson),
    Hit(HitEventJson),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HitEventJson {
    start: i64,
    #[serde(default)]
    strength: StrengthJson,
    #[serde(default)]
    gain_db: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoteEventJson {
    pitch: PitchJson,
    start: i64,
    length: i64,
    #[serde(default)]
    gain_db: f64,
    #[serde(default)]
    weight: Option<f64>,
    #[serde(default)]
    join: JoinJson,
    #[serde(default)]
    phone: Option<PhoneJson>,
    #[serde(default)]
    hand: HandJson,
    #[serde(default)]
    emphasis: f64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum HandJson {
    #[default]
    Upper,
    Lower,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChordEventJson {
    pitches: Vec<PitchJson>,
    start: i64,
    length: i64,
    #[serde(default)]
    gain_db: f64,
    #[serde(default)]
    weight: Option<f64>,
    #[serde(default)]
    accent: Option<AccentJson>,
    #[serde(default)]
    direction: DirectionJson,
    #[serde(default)]
    spread: SpreadJson,
    #[serde(default)]
    emphasis: Vec<f64>,
}

/// Reads one track from its JSON.
pub(crate) fn parse_track(json: &str) -> Result<Track, ReadError> {
    track(serde_json::from_str(json).map_err(ReadError::Json)?)
}

/// Reads the tracks of a piece from their JSON array; a key's error
/// names its track.
pub(crate) fn parse_tracks(json: &str) -> Result<Vec<Track>, (Option<usize>, ReadError)> {
    let tracks: Vec<TrackJson> =
        serde_json::from_str(json).map_err(|e| (None, ReadError::Json(e)))?;
    tracks
        .into_iter()
        .enumerate()
        .map(|(i, json)| track(json).map_err(|e| (Some(i), e)))
        .collect()
}

fn track(json: TrackJson) -> Result<Track, ReadError> {
    let style = match json.style {
        StyleJson::Single => Style::Single,
        StyleJson::Melody => Style::Melody,
        StyleJson::Strums => Style::Strums,
        StyleJson::Hits => Style::Hits,
        StyleJson::Harmony(harmony) => Style::Harmony(match harmony.lead {
            LeadJson::Highest => Lead::Highest,
            LeadJson::NoLead => Lead::None,
            LeadJson::Given(notes) => Lead::Given(
                notes
                    .into_iter()
                    .map(|(at, pitch)| Ok((Micros(at), pitch.read(None)?)))
                    .collect::<Result<_, ReadError>>()?,
            ),
        }),
    };
    let events = json
        .events
        .into_iter()
        .enumerate()
        .map(|(at, event)| event.read(at))
        .collect::<Result<_, _>>()?;
    let track = Track::new(json.instrument.into(), style, events)
        .seed(json.seed)
        .variation(match json.variation {
            VariationJson::Same => Variation::Same,
            VariationJson::PerSound => Variation::PerSound,
        })
        .gain_db(json.gain_db)
        .tempo_factor(json.tempo_factor)
        .sections(json.sections.into_iter().map(Micros).collect())
        .note_end(match json.note_end {
            NoteEndJson::Fade => NoteEnd::Fade,
            NoteEndJson::Release => NoteEnd::Release,
        })
        .expression(match json.expression {
            ExpressionJson::Plain => Expression::Plain,
            ExpressionJson::Improvised => Expression::Improvised,
        })
        .pedal(match json.pedal {
            PedalJson::None => Pedal::None,
            PedalJson::Improvised => Pedal::Improvised,
        });
    Ok(match json.fade_out_at {
        Some(at) => track.fade_out_at(Micros(at)),
        None => track,
    })
}

impl PitchJson {
    fn read(self, at: Option<usize>) -> Result<Pitch, ReadError> {
        let key = |key| narrow(Some(key), at).map(|key| key.unwrap_or_default());
        Ok(match self {
            PitchJson::Key(k) => Pitch::Key(key(k)?),
            PitchJson::Exact(exact) => Pitch::Exact {
                key: key(exact.key)?,
                cents: exact.cents,
            },
        })
    }
}

impl EventJson {
    fn read(self, at: usize) -> Result<Event, ReadError> {
        Ok(match self {
            EventJson::Note(note) => {
                let built = TrackNote::new(
                    note.pitch.read(Some(at))?,
                    Micros(note.start),
                    Micros(note.length),
                )
                .gain_db(note.gain_db)
                .emphasis(note.emphasis)
                .join(note.join.into())
                .hand(match note.hand {
                    HandJson::Upper => Hand::Upper,
                    HandJson::Lower => Hand::Lower,
                });
                let built = match note.phone {
                    Some(phone) => built.phone(phone),
                    None => built,
                };
                Event::Note(match note.weight {
                    Some(weight) => built.weight(weight),
                    None => built,
                })
            }
            EventJson::Hit(hit) => Event::Hit(
                TrackHit::new(Micros(hit.start))
                    .strength(hit.strength.into())
                    .gain_db(hit.gain_db),
            ),
            EventJson::Chord(chord) => {
                let pitches = chord
                    .pitches
                    .into_iter()
                    .map(|pitch| pitch.read(Some(at)))
                    .collect::<Result<_, _>>()?;
                let built = TrackChord::new(pitches, Micros(chord.start), Micros(chord.length))
                    .gain_db(chord.gain_db)
                    .direction(chord.direction.into())
                    .spread(chord.spread.into())
                    .emphasis(chord.emphasis);
                let built = match chord.weight {
                    Some(weight) => built.weight(weight),
                    None => built,
                };
                Event::Chord(match chord.accent {
                    Some(accent) => built.accent(Accent::new(accent.index, accent.boost_db)),
                    None => built,
                })
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chiff::{
        Direction, Flute, Guitar, Harp, Instrument, Join, Onset, Phone, Piano, PlainTone, Singer,
        Spread, Voice, Vowel,
    };

    fn read(json: &str) -> Track {
        parse_track(json).unwrap_or_else(|e| panic!("{json}: {e}"))
    }

    #[test]
    fn reads_every_field_of_a_track_and_the_builders_defaults() {
        let c4 = |start, length| {
            Event::Note(TrackNote::new(
                Pitch::Key(60),
                Micros(start),
                Micros(length),
            ))
        };
        let cases = [
            (
                r#"{"instrument": {"harp": {}}, "style": "strums", "events": [
                    {"note": {"pitch": {"key": 60}, "start": 0, "length": 500000}}]}"#,
                Track::new(
                    Instrument::Harp(Harp::default()),
                    Style::Strums,
                    vec![c4(0, 500_000)],
                ),
            ),
            (
                r#"{"instrument": {"flute": {}}, "style": "melody", "seed": 18446744073709551615,
                    "variation": "per_sound", "gain_db": -6.5, "tempo_factor": 0.5,
                    "sections": [0, 2000000], "fade_out_at": -1,
                    "note_end": "release", "expression": "improvised",
                    "pedal": "improvised", "events": [
                    {"note": {"pitch": {"exact": {"key": 69, "cents": -13.7}}, "start": 7,
                    "length": 8, "gain_db": 1.5, "weight": 0.25, "emphasis": -0.5,
                    "join": {"onset": {"tongued": {"attack_fraction": 0.45}}}}}]}"#,
                Track::new(
                    Instrument::Flute(Flute::default()),
                    Style::Melody,
                    vec![Event::Note(
                        TrackNote::new(
                            Pitch::Exact {
                                key: 69,
                                cents: -13.7,
                            },
                            Micros(7),
                            Micros(8),
                        )
                        .gain_db(1.5)
                        .weight(0.25)
                        .emphasis(-0.5)
                        .join(Join::Onset(Onset::Tongued {
                            attack_fraction: 0.45,
                        })),
                    )],
                )
                .seed(u64::MAX)
                .variation(Variation::PerSound)
                .gain_db(-6.5)
                .tempo_factor(0.5)
                .sections(vec![Micros(0), Micros(2_000_000)])
                .fade_out_at(Micros(-1))
                .note_end(NoteEnd::Release)
                .expression(Expression::Improvised)
                .pedal(Pedal::Improvised),
            ),
            (
                r#"{"instrument": {"guitar": {"strings": "nylon"}}, "style": "single", "events": [
                    {"chord": {"pitches": [{"key": 52}, {"key": 59}], "start": 0, "length": 9,
                    "gain_db": -3, "weight": 1, "accent": {"index": 1, "boost_db": 2.5},
                    "direction": "falling", "spread": {"offsets": [0, 4000]}, "emphasis": [0.5, -1]}}]}"#,
                Track::new(
                    Instrument::Guitar(Guitar::default().strings(chiff::GuitarStrings::Nylon)),
                    Style::Single,
                    vec![Event::Chord(
                        TrackChord::new(vec![Pitch::Key(52), Pitch::Key(59)], Micros(0), Micros(9))
                            .gain_db(-3.0)
                            .weight(1.0)
                            .accent(Accent::new(1, 2.5))
                            .direction(Direction::Falling)
                            .spread(Spread::Offsets(vec![Micros(0), Micros(4_000)]))
                            .emphasis(vec![0.5, -1.0]),
                    )],
                ),
            ),
            (
                r#"{"instrument": {"piano": {}}, "style": {"harmony": {"lead": "highest"}},
                    "events": [{"chord": {"pitches": [], "start": 0, "length": 1}},
                    {"note": {"pitch": {"key": 48}, "start": 0, "length": 1, "hand": "lower"}},
                    {"note": {"pitch": {"key": 72}, "start": 0, "length": 1, "hand": "upper"}}]}"#,
                Track::new(
                    Instrument::Piano(Piano::default()),
                    Style::Harmony(Lead::Highest),
                    vec![
                        Event::Chord(TrackChord::new(vec![], Micros(0), Micros(1))),
                        Event::Note(
                            TrackNote::new(Pitch::Key(48), Micros(0), Micros(1)).hand(Hand::Lower),
                        ),
                        Event::Note(TrackNote::new(Pitch::Key(72), Micros(0), Micros(1))),
                    ],
                ),
            ),
            (
                r#"{"instrument": {"voice": {"singer": {"base": "male"}}}, "style": "melody",
                    "events": [
                    {"note": {"pitch": {"key": 60}, "start": 0, "length": 1,
                    "phone": {"vowel": "o"}}},
                    {"note": {"pitch": {"key": 60}, "start": 1, "length": 1, "phone": "hum"}},
                    {"note": {"pitch": {"key": 60}, "start": 2, "length": 1, "phone": null}}]}"#,
                Track::new(
                    Instrument::Voice(Voice::new(Singer::male())),
                    Style::Melody,
                    vec![
                        Event::Note(
                            TrackNote::new(Pitch::Key(60), Micros(0), Micros(1)).phone(Vowel::O),
                        ),
                        Event::Note(
                            TrackNote::new(Pitch::Key(60), Micros(1), Micros(1)).phone(Phone::Hum),
                        ),
                        c4(2, 1),
                    ],
                ),
            ),
            (
                r#"{"instrument": {"claves": {}}, "style": "hits", "events": [
                    {"hit": {"start": 0, "strength": "accented", "gain_db": -3}},
                    {"hit": {"start": 500000}}]}"#,
                Track::new(
                    Instrument::Claves(chiff::Claves::default()),
                    Style::Hits,
                    vec![
                        Event::Hit(
                            TrackHit::new(Micros(0))
                                .strength(chiff::Strength::Accented)
                                .gain_db(-3.0),
                        ),
                        Event::Hit(TrackHit::new(Micros(500_000))),
                    ],
                ),
            ),
            (
                r#"{"instrument": {"plain_tone": {}}, "style": {"harmony": {"lead": "none"}},
                    "events": []}"#,
                Track::new(
                    Instrument::PlainTone(PlainTone::default()),
                    Style::Harmony(Lead::None),
                    vec![],
                ),
            ),
            (
                r#"{"instrument": {"plain_tone": {}}, "style": {"harmony": {"lead": {"given":
                    [[0, {"key": 72}], [500000, {"exact": {"key": 74, "cents": 0.5}}]]}}},
                    "events": []}"#,
                Track::new(
                    Instrument::PlainTone(PlainTone::default()),
                    Style::Harmony(Lead::Given(vec![
                        (Micros(0), Pitch::Key(72)),
                        (
                            Micros(500_000),
                            Pitch::Exact {
                                key: 74,
                                cents: 0.5,
                            },
                        ),
                    ])),
                    vec![],
                ),
            ),
        ];
        for (json, track) in cases {
            assert_eq!(read(json), track, "{json}");
        }
    }

    #[test]
    fn refuses_a_track_not_of_its_shape_and_a_key_outside_0_to_127() {
        let track = |event: &str| {
            format!(r#"{{"instrument": {{"harp": {{}}}}, "style": "strums", "events": [{{}}, {event}]}}"#)
                .replace("{}, ", r#"{"note": {"pitch": {"key": 60}, "start": 0, "length": 1}}, "#)
        };
        let cases = [
            (r#"{"instrument": {"harp": {}}, "style": "strums"}"#.to_owned(), None),
            (r#"{"instrument": {"harp": {}}, "style": "arpeggio", "events": []}"#.to_owned(), None),
            (r#"{"instrument": {"harp": {}}, "style": "strums", "events": [], "tempo": 1}"#.to_owned(), None),
            (r#"{"instrument": {"harp": {}}, "style": "strums", "events": [], "note_end": null}"#.to_owned(), None),
            (track(r#"{"hit": {"start": 0, "length": 1}}"#), None),
            (track(r#"{"hit": {"start": 0, "strength": null}}"#), None),
            (track(r#"{"note": {"pitch": {"key": 60}, "start": 0}}"#), None),
            (track(r#"{"note": {"pitch": {"key": 1.5}, "start": 0, "length": 1}}"#), None),
            (track(r#"{"note": {"pitch": {"key": 60}, "start": 0, "length": 1, "hand": "left"}}"#), None),
            (track(r#"{"note": {"pitch": {"key": 128}, "start": 0, "length": 1}}"#), Some((128, Some(1)))),
            (track(r#"{"chord": {"pitches": [{"key": 60}, {"exact": {"key": -1, "cents": 0}}], "start": 0, "length": 1}}"#), Some((-1, Some(1)))),
            (r#"{"instrument": {"harp": {}}, "style": {"harmony": {"lead": {"given": [[0, {"key": 300}]]}}}, "events": []}"#.to_owned(), Some((300, None))),
        ];
        for (json, key) in cases {
            match (parse_track(&json), key) {
                (Err(ReadError::Json(_)), None) => {}
                (Err(ReadError::Key { key, at }), Some(expected)) => {
                    assert_eq!((key, at), expected, "{json}")
                }
                (other, _) => panic!("{json}: {:?}", other.map(|_| ())),
            }
        }
    }

    #[test]
    fn reads_a_session_and_its_tuning() {
        let scl = "! x.scl\nx\n 2\n 700.0\n 2/1\n";
        let cases = [
            (
                r#"{"sample_rate": 48000}"#.to_owned(),
                Session::new(48_000).unwrap(),
            ),
            (
                r#"{"sample_rate": 24000, "a4_hz": 415.3, "tuning": {"table": "equal"}}"#
                    .to_owned(),
                Session::new(24_000).unwrap().a4(415.3),
            ),
            (
                r#"{"sample_rate": 44100, "tuning": {"table": {"twelve":
                    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, -11.5]}}}"#
                    .to_owned(),
                Session::new(44_100)
                    .unwrap()
                    .tuning(Tuning::Table(TuningTable::twelve([
                        0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, -11.5,
                    ]))),
            ),
            (
                format!(
                    r#"{{"sample_rate": 8000, "tuning": {{"table": {{"scala": {{"scl": {scl:?}}}}}}}}}"#
                ),
                Session::new(8_000)
                    .unwrap()
                    .tuning(Tuning::Table(TuningTable::scala(scl, None).unwrap())),
            ),
        ];
        for (json, expected) in cases {
            match session(&json, Data::default()) {
                Ok(got) => assert_eq!(got, expected, "{json}"),
                Err(_) => panic!("{json}"),
            }
        }
        assert!(matches!(
            session(r#"{"sample_rate": 48000, "a4": 440}"#, Data::default()),
            Err(SessionError::Json(_))
        ));
    }
}
