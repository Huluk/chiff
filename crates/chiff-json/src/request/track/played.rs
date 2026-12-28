//! What is played beside the notes written: an expression, a rubato and
//! ornaments.

use chiff::arrange::{Bars, Harmony, Key, Mode, OrnamentStyle, ornaments, track_chords, track_key};
use chiff::improvise::RubatoStyle;
use chiff::{Event, Micros, Ornament, Pitch, Track, play_ornaments};
use serde::de::{Deserializer, MapAccess, Visitor, value::MapAccessDeserializer};
use serde::{Deserialize, Serialize};

use super::{amount, division};
use crate::request::arrange::HarmonyJson;

/// Whether [`improvise::expression`] shapes the track as it is read.
#[derive(Default)]
pub(super) enum ExpressionJson {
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
pub(super) struct OrnamentsJson {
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

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum OrnamentJson {
    Trill,
    ClosedTrill,
    Mordent,
    Turn,
    Cut,
    Strike,
    Roll,
    Shake,
    ShortShake,
    StrikeUp,
    LeanAbove,
    LeanBelow,
    PortDeVoix,
    Run { notes: u8, parts: u8 },
    SecondVoice(u8),
    RolledChord([u8; 3]),
    FallingChord([u8; 3]),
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
    #[serde(default)]
    amount: Option<f64>,
    #[serde(default)]
    harmony: Option<HarmonyJson>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum OrnamentStyleJson {
    Classical,
    Folk,
    Galant,
    Hymn,
    Coloured,
    Harp,
    Harpsichord,
}

/// The amount of a harpist's ornaments without one given, as
/// [`OrnamentStyle::Harp`] recommends.
const HARP_AMOUNT: f64 = 0.33;

impl OrnamentsJson {
    /// Over the `chords` of a left hand made up, unless others are given.
    pub(super) fn play_on(self, track: Track, chords: Option<Harmony>) -> Track {
        if let SignsJson::AsWritten = self.signs {
            return track;
        }
        let scale = self.scale;
        let signs = self.signs_on(&track, chords);
        play_ornaments(track, &signs, scale)
    }

    /// What [`Self::play_on`] plays, each with the place of its event.
    pub(super) fn signs_on(self, track: &Track, chords: Option<Harmony>) -> Vec<(usize, Ornament)> {
        match self.signs {
            SignsJson::AsWritten => Vec::new(),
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
                    Some(OrnamentStyleJson::Galant) => OrnamentStyle::Galant,
                    Some(OrnamentStyleJson::Hymn) => OrnamentStyle::Hymn,
                    Some(OrnamentStyleJson::Coloured) => OrnamentStyle::Coloured,
                    Some(OrnamentStyleJson::Harp) => OrnamentStyle::Harp,
                    Some(OrnamentStyleJson::Harpsichord) => OrnamentStyle::Harpsichord,
                };
                let amount = json.amount.unwrap_or_else(|| match style {
                    OrnamentStyle::Harp => HARP_AMOUNT,
                    _ => amount(),
                });
                let given = json.harmony.and_then(|given| given.of(track, &bars));
                let found = || match style {
                    OrnamentStyle::Harp => found_in(self.scale?, track, &bars),
                    _ => None,
                };
                let harmony = given.or(chords).or_else(found);
                ornaments(track, &bars, style, amount, harmony.as_ref())
            }
        }
    }
}

/// Chords for `track` in a key of `scale`: the one guessed if it is of it, as
/// a phrase alone hardly tells its key, else the one the last note is the tonic
/// of, else major. None where no mode has the scale.
fn found_in(scale: [bool; 12], track: &Track, bars: &Bars) -> Option<Harmony> {
    let modes = [Mode::Major, Mode::Minor, Mode::Dorian, Mode::Mixolydian];
    let keys = modes
        .into_iter()
        .flat_map(|mode| (0..12).map(move |tonic| Key::new(tonic, mode)));
    let keys: Vec<Key> = keys.filter(|key| key.scale() == scale).collect();
    let last = track.events.iter().rev().find_map(|event| match event {
        Event::Note(note) => match note.pitch {
            Pitch::Key(key) | Pitch::Exact { key, .. } => Some(key % 12),
            _ => None,
        },
        _ => None,
    });
    let guessed = track_key(track, bars).ok()??;
    let key = keys.iter().find(|&&key| key == guessed);
    let key = key.or_else(|| keys.iter().find(|key| Some(key.tonic) == last));
    let key = *key.or(keys.first())?;
    Some(Harmony::new(key, track_chords(track, bars, key).ok()?))
}

impl From<Ornament> for OrnamentJson {
    fn from(ornament: Ornament) -> OrnamentJson {
        match ornament {
            Ornament::Trill => OrnamentJson::Trill,
            Ornament::ClosedTrill => OrnamentJson::ClosedTrill,
            Ornament::Mordent => OrnamentJson::Mordent,
            Ornament::Turn => OrnamentJson::Turn,
            Ornament::Cut => OrnamentJson::Cut,
            Ornament::Strike => OrnamentJson::Strike,
            Ornament::Roll => OrnamentJson::Roll,
            Ornament::Shake => OrnamentJson::Shake,
            Ornament::ShortShake => OrnamentJson::ShortShake,
            Ornament::StrikeUp => OrnamentJson::StrikeUp,
            Ornament::LeanAbove => OrnamentJson::LeanAbove,
            Ornament::LeanBelow => OrnamentJson::LeanBelow,
            Ornament::PortDeVoix => OrnamentJson::PortDeVoix,
            Ornament::Run { notes, parts } => OrnamentJson::Run { notes, parts },
            Ornament::SecondVoice(below) => OrnamentJson::SecondVoice(below),
            Ornament::RolledChord(below) => OrnamentJson::RolledChord(below),
            Ornament::FallingChord(below) => OrnamentJson::FallingChord(below),
            other => unreachable!("chiff::arrange chooses no {other:?}"),
        }
    }
}

impl From<OrnamentJson> for Ornament {
    fn from(json: OrnamentJson) -> Ornament {
        match json {
            OrnamentJson::Trill => Ornament::Trill,
            OrnamentJson::ClosedTrill => Ornament::ClosedTrill,
            OrnamentJson::Mordent => Ornament::Mordent,
            OrnamentJson::Turn => Ornament::Turn,
            OrnamentJson::Cut => Ornament::Cut,
            OrnamentJson::Strike => Ornament::Strike,
            OrnamentJson::Roll => Ornament::Roll,
            OrnamentJson::Shake => Ornament::Shake,
            OrnamentJson::ShortShake => Ornament::ShortShake,
            OrnamentJson::StrikeUp => Ornament::StrikeUp,
            OrnamentJson::LeanAbove => Ornament::LeanAbove,
            OrnamentJson::LeanBelow => Ornament::LeanBelow,
            OrnamentJson::PortDeVoix => Ornament::PortDeVoix,
            OrnamentJson::Run { notes, parts } => Ornament::Run { notes, parts },
            OrnamentJson::SecondVoice(below) => Ornament::SecondVoice(below),
            OrnamentJson::RolledChord(below) => Ornament::RolledChord(below),
            OrnamentJson::FallingChord(below) => Ornament::FallingChord(below),
        }
    }
}
