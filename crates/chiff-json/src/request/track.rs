//! Sessions and tracks read from JSON, in the shape doc/c-interface.md
//! gives ("The session and tracks"), by the rules of the request: the
//! Rust types in snake_case, externally tagged, unknown fields refused,
//! fields a constructor takes required, fields a setter sets defaulting
//! as the setter does.

use chiff::arrange::{Bars, OrnamentStyle, ornaments};
use chiff::{
    Accent, Data, Error, Event, Hand, Lead, Micros, NoteEnd, Ornament, Pitch, Session, Style,
    Track, TrackChord, TrackHit, TrackNote, Tuning, TuningTable, Variation,
    improvise::{self, RubatoStyle},
    play_ornaments, split_hands,
};
use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor, value::MapAccessDeserializer};

use super::arrange::{ArrangedJson, FullerJson};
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
    pedal: Vec<(i64, i64)>,
    #[serde(default)]
    right_hand: RightHandJson,
    #[serde(default)]
    left_hand: LeftHandJson,
    #[serde(default)]
    expression: ExpressionJson,
    #[serde(default)]
    ornaments: OrnamentsJson,
}

/// Whether [`chiff::arrange::right_hand`] adds notes under the melody of the track
/// as it is read, before a left hand is made up.
#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum RightHandJson {
    #[default]
    AsWritten,
    Improvised(FullerJson),
}

/// Whether [`split_hands`] finds or [`chiff::arrange::left_hand`] makes up the
/// left hand of the track as it is read, before its expression.
#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum LeftHandJson {
    #[default]
    AsWritten,
    Split,
    Improvised(ArrangedJson),
}

pub(super) fn division() -> u8 {
    2
}

/// Whether [`improvise::expression`] shapes the track as it is read.
#[derive(Default)]
enum ExpressionJson {
    #[default]
    AsWritten,
    /// At this strength.
    Improvised(f64),
}

/// `"improvised"` as an object, with more to choose.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum ChosenExpressionJson {
    Improvised(StyledJson),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StyledJson {
    #[serde(default = "expression_strength")]
    strength: f64,
}

fn expression_strength() -> f64 {
    0.5
}

impl<'de> Deserialize<'de> for ExpressionJson {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<ExpressionJson, D::Error> {
        struct Either;

        impl<'de> Visitor<'de> for Either {
            type Value = ExpressionJson;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("\"as_written\", \"improvised\" or {\"improvised\": ...}")
            }

            fn visit_str<E: serde::de::Error>(self, name: &str) -> Result<ExpressionJson, E> {
                match name {
                    "as_written" => Ok(ExpressionJson::AsWritten),
                    "improvised" => Ok(ExpressionJson::Improvised(expression_strength())),
                    _ => Err(E::unknown_variant(name, &["as_written", "improvised"])),
                }
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<ExpressionJson, A::Error> {
                ChosenExpressionJson::deserialize(MapAccessDeserializer::new(map)).map(
                    |ChosenExpressionJson::Improvised(style)| {
                        ExpressionJson::Improvised(style.strength)
                    },
                )
            }
        }

        from.deserialize_any(Either)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RubatoJson {
    strength: f64,
    #[serde(default = "slow_ending")]
    slow_ending: bool,
    #[serde(default)]
    melody_lead: Option<i64>,
}

fn slow_ending() -> bool {
    true
}

/// Reads how a rubato is played from its JSON.
pub(crate) fn parse_rubato_style(json: &str) -> Result<RubatoStyle, serde_json::Error> {
    let json: RubatoJson = serde_json::from_str(json)?;
    let style = RubatoStyle::new(json.strength).slow_ending(json.slow_ending);
    Ok(match json.melody_lead {
        Some(lead) => style.melody_lead(Micros(lead)),
        None => style,
    })
}

/// The ornaments [`play_ornaments`] plays on the track as it is read, after
/// its expression, and the scale it plays them in, if given.
#[derive(Default)]
struct OrnamentsJson {
    signs: SignsJson,
    scale: Option<[bool; 12]>,
}

/// None, those given, by the places of their events, or those [`ornaments`]
/// adds.
#[derive(Default)]
enum SignsJson {
    #[default]
    AsWritten,
    Given(Vec<(usize, OrnamentJson)>),
    Improvised(OrnamentedJson),
}

/// Ornaments as an object: one of `given` and `improvised`, and the scale.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlayedJson {
    #[serde(default)]
    given: Option<Vec<(usize, OrnamentJson)>>,
    #[serde(default)]
    improvised: Option<OrnamentedJson>,
    #[serde(default)]
    scale: Option<[bool; 12]>,
}

impl<'de> Deserialize<'de> for OrnamentsJson {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<OrnamentsJson, D::Error> {
        struct Either;

        impl<'de> Visitor<'de> for Either {
            type Value = OrnamentsJson;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("\"as_written\", {\"given\": ...} or {\"improvised\": ...}")
            }

            fn visit_str<E: serde::de::Error>(self, name: &str) -> Result<OrnamentsJson, E> {
                match name {
                    "as_written" => Ok(OrnamentsJson::default()),
                    _ => Err(E::unknown_variant(name, &["as_written"])),
                }
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<OrnamentsJson, A::Error> {
                let json = PlayedJson::deserialize(MapAccessDeserializer::new(map))?;
                let signs = match (json.given, json.improvised) {
                    (Some(given), None) => SignsJson::Given(given),
                    (None, Some(improvised)) => SignsJson::Improvised(improvised),
                    _ => {
                        let says = "ornaments need one of `given` and `improvised`";
                        return Err(serde::de::Error::custom(says));
                    }
                };
                Ok(OrnamentsJson {
                    signs,
                    scale: json.scale,
                })
            }
        }

        from.deserialize_any(Either)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum OrnamentJson {
    Trill,
    Mordent,
    Turn,
    Cut,
    Strike,
    Roll,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OrnamentedJson {
    bars: Vec<i64>,
    beats: u8,
    #[serde(default = "division")]
    division: u8,
    #[serde(default)]
    style: Option<OrnamentStyleJson>,
    #[serde(default = "amount")]
    amount: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum OrnamentStyleJson {
    Classical,
    Folk,
}

pub(super) fn amount() -> f64 {
    0.5
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum NoteEndJson {
    Fade,
    #[default]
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
    Equal,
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

fn track(json: TrackJson) -> Result<Track, ReadError> {
    let style = match json.style {
        StyleJson::Single => Style::Single,
        StyleJson::Melody => Style::Melody,
        StyleJson::Strums => Style::Strums,
        StyleJson::Hits => Style::Hits,
        StyleJson::Harmony(harmony) => Style::Harmony(match harmony.lead {
            LeadJson::Highest => Lead::Highest,
            LeadJson::NoLead => Lead::None,
            LeadJson::Equal => Lead::Equal,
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
        .pedal(
            json.pedal
                .into_iter()
                .map(|(from, to)| (Micros(from), Micros(to)))
                .collect(),
        );
    let track = match json.fade_out_at {
        Some(at) => track.fade_out_at(Micros(at)),
        None => track,
    };
    let alone = matches!(&json.left_hand, LeftHandJson::Improvised(json) if json.is_alone());
    // Hands and chords are found among the notes written, before any are added.
    let (track, left_hand) = match json.left_hand {
        LeftHandJson::AsWritten => (track, None),
        LeftHandJson::Split => (split_hands(track), None),
        LeftHandJson::Improvised(json) => {
            let hand = json.harmonize(&track).map_err(ReadError::Hand)?;
            (track, Some(hand))
        }
    };
    let track = match json.right_hand {
        RightHandJson::AsWritten => track,
        RightHandJson::Improvised(json) => json.play_with(track).map_err(ReadError::Hand)?,
    };
    let track = match left_hand {
        None => track,
        Some(hand) => hand.play_under(track).map_err(ReadError::Hand)?,
    };
    let track = match json.expression {
        ExpressionJson::AsWritten => track,
        ExpressionJson::Improvised(strength) => improvise::expression(track, strength),
    };
    let mut track = json.ornaments.play_on(track);
    if alone {
        let is_lower = |event: &Event| matches!(event, Event::Note(n) if n.hand == Hand::Lower);
        track.events.retain(is_lower);
    }
    Ok(track)
}

impl OrnamentsJson {
    fn play_on(self, track: Track) -> Track {
        let signs = match self.signs {
            SignsJson::AsWritten => return track,
            SignsJson::Given(given) => {
                let given = given.into_iter();
                given.map(|(at, ornament)| (at, ornament.into())).collect()
            }
            SignsJson::Improvised(json) => {
                let starts = json.bars.into_iter().map(Micros).collect();
                let bars = Bars::new(starts, json.beats).division(json.division);
                let style = match json.style {
                    None => OrnamentStyle::usual(&track.instrument),
                    Some(OrnamentStyleJson::Classical) => OrnamentStyle::Classical,
                    Some(OrnamentStyleJson::Folk) => OrnamentStyle::Folk,
                };
                ornaments(&track, &bars, style, json.amount)
            }
        };
        play_ornaments(track, &signs, self.scale)
    }
}

impl From<OrnamentJson> for Ornament {
    fn from(json: OrnamentJson) -> Ornament {
        match json {
            OrnamentJson::Trill => Ornament::Trill,
            OrnamentJson::Mordent => Ornament::Mordent,
            OrnamentJson::Turn => Ornament::Turn,
            OrnamentJson::Cut => Ornament::Cut,
            OrnamentJson::Strike => Ornament::Strike,
            OrnamentJson::Roll => Ornament::Roll,
        }
    }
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
    use chiff::arrange::{
        Chord, ChordKind, Figure, HandError, Harmony, Key, Mode, harmonize, left_hand, right_hand,
    };
    use chiff::{
        Direction, Flute, Guitar, Harp, Instrument, Join, Onset, Part, Phone, Piano, PlainTone,
        Singer, Spread, Voice, Vowel,
    };

    fn read(json: &str) -> Track {
        parse_track(json).unwrap_or_else(|e| panic!("{json}: {e}"))
    }

    /// The track as [`improvise::expression`] returns it, only where asked.
    #[test]
    fn improvises_an_expression_where_asked() {
        let read = |expression: &str| {
            let json = format!(
                r#"{{"instrument": {{"piano": {{}}}}, "style": "melody", "seed": 3{expression}, "events": [
                    {{"note": {{"pitch": {{"key": 60}}, "start": 0, "length": 9}}}},
                    {{"note": {{"pitch": {{"key": 72}}, "start": 9, "length": 9, "gain_db": 2}}}}]}}"#
            );
            track(serde_json::from_str(&json).unwrap()).unwrap_or_else(|_| panic!("{json}"))
        };
        let written = read("");
        assert_eq!(read(r#", "expression": "as_written""#), written);
        let improvised = read(r#", "expression": "improvised""#);
        assert_ne!(improvised, written);
        assert_eq!(improvised, improvise::expression(written.clone(), 0.5));
        let chosen =
            |style: &str| read(&format!(r#", "expression": {{"improvised": {{{style}}}}}"#));
        assert_eq!(chosen(""), improvised);
        assert_eq!(
            chosen(r#""strength": 0.9"#),
            improvise::expression(written, 0.9)
        );
    }

    #[test]
    fn refuses_an_expression_it_does_not_know() {
        for (expression, says) in [
            (r#""plain""#, "unknown variant `plain`"),
            (r#"{"improvised": {"much": 1}}"#, "unknown field `much`"),
            (r#"{"plain": {}}"#, "unknown variant `plain`"),
            ("0.5", "\"improvised\""),
        ] {
            let json = format!(
                r#"{{"instrument": {{"piano": {{}}}}, "style": "melody", "events": [], "expression": {expression}}}"#
            );
            let error = parse_track(&json).err().unwrap().to_string();
            assert!(error.contains(says), "{expression}: {error}");
        }
    }

    const C: &str = r#""key": {"tonic": 0, "mode": "major"}"#;

    fn found(track: &Track, bars: &Bars) -> Harmony {
        harmonize(track, bars, Key::new(0, Mode::Major)).unwrap()
    }

    /// The track as [`split_hands`] or [`chiff::arrange::left_hand`] returns it,
    /// before its expression.
    #[test]
    fn finds_or_makes_up_a_left_hand_where_asked() {
        let read = |more: &str| {
            read(&format!(
                r#"{{"instrument": {{"piano": {{}}}}, "style": {{"harmony": {{"lead": "highest"}}}}{more}, "events": [
                    {{"note": {{"pitch": {{"key": 72}}, "start": 0, "length": 1000000}}}},
                    {{"note": {{"pitch": {{"key": 40}}, "start": 0, "length": 1000000}}}},
                    {{"note": {{"pitch": {{"key": 74}}, "start": 1000000, "length": 1000000}}}}]}}"#
            ))
        };
        let written = read("");
        assert_eq!(read(r#", "left_hand": "as_written""#), written);
        let split = split_hands(written.clone());
        assert_ne!(split, written);
        assert_eq!(read(r#", "left_hand": "split""#), split);
        assert_eq!(
            read(r#", "expression": "improvised", "left_hand": "split""#),
            improvise::expression(split, 0.5)
        );
        let bars = Bars::new(vec![Micros(0), Micros(2_000_000)], 3);
        let under = |bars: &Bars, figure| {
            left_hand(written.clone(), bars, figure, &found(&written, bars)).unwrap()
        };
        let improvised = |more: &str| {
            let bars = r#""bars": [0, 2000000], "beats": 3"#;
            read(&format!(
                r#", "left_hand": {{"improvised": {{{bars}, {C}{more}}}}}"#
            ))
        };
        assert_ne!(improvised(""), written);
        assert_eq!(improvised(""), under(&bars, Figure::Broken));
        let bars = bars.division(3);
        for (name, figure) in [
            ("broken", Figure::Broken),
            ("bass_and_chords", Figure::BassAndChords),
            ("held", Figure::Held),
            ("hymn", Figure::Hymn),
            ("moving_bass", Figure::MovingBass),
            ("open_fifths", Figure::OpenFifths),
        ] {
            let read = improvised(&format!(r#", "division": 3, "figure": "{name}""#));
            assert_eq!(read, under(&bars, figure), "{name}");
        }
    }

    /// The track as [`chiff::arrange::right_hand`] returns it, before a left hand
    /// and the expression.
    #[test]
    fn makes_a_right_hand_fuller_where_asked() {
        let read = |more: &str| {
            read(&format!(
                r#"{{"instrument": {{"piano": {{}}}}, "style": "melody"{more}, "events": [
                    {{"note": {{"pitch": {{"key": 72}}, "start": 0, "length": 1000000}}}},
                    {{"note": {{"pitch": {{"key": 76}}, "start": 1000000, "length": 1000000}}}}]}}"#
            ))
        };
        let written = read("");
        assert_eq!(read(r#", "right_hand": "as_written""#), written);
        let bars = Bars::new(vec![Micros(0), Micros(2_000_000)], 3);
        let harmony = found(&written, &bars);
        let improvised_in = |key: &str, more: &str, others: &str| {
            let bars = r#""bars": [0, 2000000], "beats": 3"#;
            read(&format!(
                r#", "right_hand": {{"improvised": {{{bars}, {key}{more}}}}}{others}"#
            ))
        };
        let improvised = |others: &str| improvised_in(C, "", others);
        let fuller = right_hand(written.clone(), &bars, 0.5, &harmony).unwrap();
        assert_ne!(fuller, written);
        assert_eq!(improvised(""), fuller);
        let chord = Chord::new(9, ChordKind::Minor);
        let given = Harmony::new(Key::new(9, Mode::Dorian), vec![(Micros(0), chord)]);
        assert_eq!(
            improvised_in(
                r#""key": {"tonic": 9, "mode": "dorian"}"#,
                r#", "division": 3, "amount": 0.9, "chords": [[0, {"root": 9, "kind": "minor"}]]"#,
                ""
            ),
            right_hand(written.clone(), &bars.clone().division(3), 0.9, &given).unwrap()
        );
        // The left hand has the chords of the melody alone.
        let both = left_hand(fuller.clone(), &bars, Figure::Broken, &harmony).unwrap();
        assert_ne!(both, fuller);
        let left = |more: &str| {
            format!(
                r#", "left_hand": {{"improvised": {{"bars": [0, 2000000], "beats": 3, {C}{more}}}}}"#
            )
        };
        assert_eq!(improvised(&left("")), both);
        assert_eq!(
            improvised(&left(r#", "alone": true"#)).events,
            both.events[fuller.events.len()..]
        );
        assert_eq!(
            improvised(r#", "expression": "improvised""#),
            improvise::expression(fuller.clone(), 0.5)
        );
        // One line needs one hand, also with the notes added.
        assert_eq!(improvised(r#", "left_hand": "split""#), fuller);
    }

    /// The ornaments given or made up, after the expression.
    #[test]
    fn plays_ornaments_where_asked() {
        let read = |more: &str| {
            read(&format!(
                r#"{{"instrument": {{"harp": {{"kind": "folk"}}}}, "style": "melody", "seed": 4,
                    "expression": "improvised"{more}, "events": [
                    {{"note": {{"pitch": {{"key": 72}}, "start": 0, "length": 1000000}}}},
                    {{"note": {{"pitch": {{"key": 72}}, "start": 1000000, "length": 1000000}}}},
                    {{"note": {{"pitch": {{"key": 74}}, "start": 2000000, "length": 1000000}}}}]}}"#
            ))
        };
        let written = read("");
        assert_eq!(read(r#", "ornaments": "as_written""#), written);
        for (name, ornament) in [
            ("trill", Ornament::Trill),
            ("mordent", Ornament::Mordent),
            ("turn", Ornament::Turn),
            ("cut", Ornament::Cut),
            ("strike", Ornament::Strike),
            ("roll", Ornament::Roll),
        ] {
            let given = read(&format!(r#", "ornaments": {{"given": [[2, "{name}"]]}}"#));
            assert_ne!(given, written);
            assert_eq!(
                given,
                play_ornaments(written.clone(), &[(2, ornament)], None)
            );
        }
        let bars = Bars::new(vec![Micros(0), Micros(3_000_000)], 1).division(3);
        let improvised = |more: &str| {
            let bars = r#""bars": [0, 3000000], "beats": 1, "division": 3"#;
            read(&format!(
                r#", "ornaments": {{"improvised": {{{bars}{more}}}}}"#
            ))
        };
        let played = |style, amount| {
            let ornaments = ornaments(&written, &bars, style, amount);
            play_ornaments(written.clone(), &ornaments, None)
        };
        assert_eq!(improvised(""), played(OrnamentStyle::Folk, 0.5));
        for (name, style) in [
            ("folk", OrnamentStyle::Folk),
            ("classical", OrnamentStyle::Classical),
        ] {
            let read = improvised(&format!(r#", "style": "{name}", "amount": 1"#));
            assert_eq!(read, played(style, 1.0), "{name}");
        }
        assert_ne!(played(OrnamentStyle::Folk, 1.0), written);
        // In a scale given, here E flat minor's for the turn on D.
        let scale = Key::new(3, Mode::Minor).scale();
        let json = serde_json::to_string(&scale).unwrap();
        let turn = read(&format!(
            r#", "ornaments": {{"given": [[2, "turn"]], "scale": {json}}}"#
        ));
        let given = [(2, Ornament::Turn)];
        assert_eq!(turn, play_ornaments(written.clone(), &given, Some(scale)));
        assert_ne!(turn, play_ornaments(written.clone(), &given, None));
        let added = ornaments(&written, &bars, OrnamentStyle::Folk, 1.0);
        assert_eq!(
            read(&format!(
                r#", "ornaments": {{"scale": {json}, "improvised":
                    {{"bars": [0, 3000000], "beats": 1, "division": 3, "amount": 1}}}}"#
            )),
            play_ornaments(written.clone(), &added, Some(scale))
        );
    }

    #[test]
    fn refuses_ornaments_it_does_not_know() {
        for (ornaments, says) in [
            (r#""plain""#, "unknown variant `plain`"),
            ("{}", "need one of"),
            (r#"{"scale": null}"#, "need one of"),
            (
                r#"{"given": [], "improvised": {"bars": [0, 9], "beats": 1}}"#,
                "need one of",
            ),
            (r#"{"given": [], "scale": [true]}"#, "length 12"),
            (r#"{"given": [], "key": 1}"#, "unknown field `key`"),
        ] {
            let json = format!(
                r#"{{"instrument": {{"piano": {{}}}}, "style": "melody", "events": [], "ornaments": {ornaments}}}"#
            );
            let error = parse_track(&json).err().unwrap().to_string();
            assert!(error.contains(says), "{ornaments}: {error}");
        }
    }

    #[test]
    fn plays_the_usual_figure_of_an_instrument() {
        let read = |figure: &str| {
            read(&format!(
                r#"{{"instrument": {{"organ": {{}}}}, "style": "melody",
                    "left_hand": {{"improvised": {{"bars": [0, 9], "beats": 4, {C}{figure}}}}},
                    "events": [{{"note": {{"pitch": {{"key": 72}}, "start": 0, "length": 9}}}}]}}"#
            ))
        };
        let usual = read("");
        assert_eq!(usual, read(r#", "figure": "hymn""#));
        assert_ne!(usual, read(r#", "figure": "broken""#));
    }

    /// The track of the doc's example has both hands and an expression.
    #[test]
    fn reads_the_track_of_the_c_interface_doc() {
        let doc = include_str!("../../../../doc/c-interface.md");
        let (_, tracks) = doc.split_once("\n## Sessions and tracks\n").unwrap();
        let (_, json) = tracks.split_once("```json\n").unwrap();
        let track = read(json.split_once("```").unwrap().0);
        let is_lower = |event: &&Event| matches!(event, Event::Note(n) if n.hand == Hand::Lower);
        assert!(track.events.iter().filter(is_lower).count() > 3);
        assert_eq!(track.events.iter().filter(|e| !is_lower(e)).count(), 3);
        assert_eq!(track.style, Style::Harmony(Lead::Highest));
        Part::track(&Session::new(48_000).unwrap(), &track).unwrap();
    }

    /// The left hand without the melody, for a track of its own; silence
    /// without a chord.
    #[test]
    fn plays_a_left_hand_alone() {
        let read = |more: &str| {
            read(&format!(
                r#"{{"instrument": {{"harp": {{}}}}, "style": "melody", "expression": "improvised",
                    "left_hand": {{"improvised": {{"bars": [0, 2000000], "beats": 4, {C}{more}}}}},
                    "events": [{{"note": {{"pitch": {{"key": 72}}, "start": 0, "length": 2000000}}}}]}}"#
            ))
        };
        let both = read(r#", "alone": false"#);
        assert_eq!(both, read(""));
        let alone = read(r#", "alone": true"#);
        assert!(!alone.events.is_empty());
        assert_eq!(alone.events, both.events[1..]);
        let none = read(r#", "alone": true, "chords": []"#);
        assert_eq!(none.events, []);
        for track in [alone, none] {
            Part::track(&Session::new(48_000).unwrap(), &track).unwrap();
        }
    }

    #[test]
    fn refuses_a_hand_that_cannot_be_written() {
        let refused = |instrument: &str, hand: &str, bars: &str| {
            let json = format!(
                r#"{{"instrument": {{"{instrument}": {{}}}}, "style": "melody", "events": [],
                    "{hand}": {{"improvised": {{"bars": {bars}, "beats": 4, {C}}}}}}}"#
            );
            match parse_track(&json) {
                Err(ReadError::Hand(failure)) => (failure.hand, failure.error),
                other => panic!("{json}: {other:?}"),
            }
        };
        for hand in ["left_hand", "right_hand"] {
            let flute = refused("flute", hand, "[0, 9]");
            assert_eq!(flute, (hand, HandError::Instrument));
            assert_eq!(refused("piano", hand, "[]"), (hand, HandError::Bars));
        }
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
                    "note_end": "fade", "pedal": [[0, 5], [5, 90]], "events": [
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
                .note_end(NoteEnd::Fade)
                .pedal(vec![(Micros(0), Micros(5)), (Micros(5), Micros(90))]),
            ),
            (
                r#"{"instrument": {"guitar": {"kind": "classical"}}, "style": "single", "events": [
                    {"chord": {"pitches": [{"key": 52}, {"key": 59}], "start": 0, "length": 9,
                    "gain_db": -3, "weight": 1, "accent": {"index": 1, "boost_db": 2.5},
                    "direction": "falling", "spread": {"offsets": [0, 4000]}, "emphasis": [0.5, -1]}}]}"#,
                Track::new(
                    Instrument::Guitar(Guitar::default().kind(chiff::GuitarKind::Classical)),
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
                r#"{"instrument": {"plain_tone": {}}, "style": {"harmony": {"lead": "equal"}},
                    "events": []}"#,
                Track::new(
                    Instrument::PlainTone(PlainTone::default()),
                    Style::Harmony(Lead::Equal),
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
            (r#"{"instrument": {"harp": {}}, "style": "strums", "events": [], "expression": "plain"}"#.to_owned(), None),
            (r#"{"instrument": {"harp": {}}, "style": "melody", "events": [], "left_hand": "improvised"}"#.to_owned(), None),
            (r#"{"instrument": {"harp": {}}, "style": "melody", "events": [], "left_hand": {"improvised": {"bars": [0, 1]}}}"#.to_owned(), None),
            (r#"{"instrument": {"harp": {}}, "style": "melody", "events": [], "left_hand": {"improvised": {"bars": [0, 1], "beats": 256}}}"#.to_owned(), None),
            (r#"{"instrument": {"harp": {}}, "style": "melody", "events": [], "left_hand": {"improvised": {"bars": [0, 1], "beats": 4}}}"#.to_owned(), None),
            (r#"{"instrument": {"piano": {}}, "style": "melody", "events": [], "right_hand": "improvised"}"#.to_owned(), None),
            (r#"{"instrument": {"piano": {}}, "style": "melody", "events": [], "right_hand": {"improvised": {"bars": [0, 1], "beats": 4, "figure": "held"}}}"#.to_owned(), None),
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
