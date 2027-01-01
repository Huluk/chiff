//! Sessions and tracks read from JSON, in the shape doc/dev/json.md
//! gives ("The session and tracks"), by the rules of the request: the
//! Rust types in snake_case, externally tagged, unknown fields refused,
//! fields a constructor takes required, fields a setter sets defaulting
//! as the setter does.

use chiff::arrange::Harmony;
use chiff::{
    Accent, Event, Hand, Lead, Micros, NoteEnd, PalmMute, PianoPedal, Pitch, Style, Swell, Track,
    TrackChord, TrackHit, TrackNote, Variation, improvise, split_hands,
};
use serde::Deserialize;

use super::arrange::{ArrangedJson, FingerstyleJson, FullerJson};
use super::{
    AccentJson, DirectionJson, InstrumentJson, JoinJson, OnBeatJson, PhoneJson, ReadError,
    SpreadJson, StrengthJson, narrow,
};
use played::{ExpressionJson, OrnamentJson, OrnamentsJson};

mod played;
mod session;
#[cfg(test)]
mod tests;

pub(crate) use played::parse_rubato_style;
pub(crate) use session::{SessionError, TuningJson, session, table};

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
    /// How far down from each time on, in per cent.
    pedal: Vec<(i64, u8)>,
    #[serde(default)]
    right_hand: RightHandJson,
    #[serde(default)]
    left_hand: LeftHandJson,
    #[serde(default)]
    fingerstyle: FingerstyleModeJson,
    #[serde(default)]
    expression: ExpressionJson,
    #[serde(default)]
    ornaments: OrnamentsJson,
    /// The strength of [`improvise::unevenness`], after the ornaments.
    #[serde(default)]
    unevenness: f64,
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

/// Whether [`chiff::arrange::fingerstyle`] has a guitar accompany the tune of the
/// track as it is read, before its expression.
#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum FingerstyleModeJson {
    #[default]
    AsWritten,
    Improvised(FingerstyleJson),
}

pub(super) fn division() -> u8 {
    2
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
    /// In per cent.
    #[serde(default)]
    palm_mute: u8,
    /// Per cent open.
    #[serde(default = "super::open")]
    swell: u8,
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
    on_beat: OnBeatJson,
    #[serde(default)]
    emphasis: Vec<f64>,
    /// In per cent.
    #[serde(default)]
    palm_mute: u8,
    /// Per cent open.
    #[serde(default = "super::open")]
    swell: u8,
}

/// Reads one track from its JSON.
pub(crate) fn parse_track(json: &str) -> Result<Track, ReadError> {
    let plain = plain(serde_json::from_str(json).map_err(ReadError::Json)?)?;
    let track = plain.ornaments.play_on(plain.track, plain.chords);
    // With the melody there, so that a left hand alone moves as it would under it.
    let mut track = improvise::unevenness(track, plain.unevenness);
    if plain.alone {
        let is_lower = |event: &Event| matches!(event, Event::Note(n) if n.hand == Hand::Lower);
        track.events.retain(is_lower);
    }
    Ok(track)
}

/// Reads one track from its JSON for the ornaments it is played with, each
/// with the place of its event.
pub(crate) fn parse_signs(json: &str) -> Result<Vec<(usize, OrnamentJson)>, ReadError> {
    let plain = plain(serde_json::from_str(json).map_err(ReadError::Json)?)?;
    let signs = plain.ornaments.signs_on(&plain.track, plain.chords);
    Ok(signs.into_iter().map(|(at, on)| (at, on.into())).collect())
}

/// A track with its hands and its expression, but not yet its ornaments.
struct Plain {
    track: Track,
    ornaments: OrnamentsJson,
    unevenness: f64,
    /// Those of a left hand or a guitar's accompaniment made up.
    chords: Option<Harmony>,
    /// Whether that left hand is all that is played.
    alone: bool,
}

fn plain(json: TrackJson) -> Result<Plain, ReadError> {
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
                .map(|(at, pedal)| (Micros(at), PianoPedal::percent(pedal)))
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
    let chords = left_hand.as_ref().map(|hand| hand.harmony().clone());
    let track = match left_hand {
        None => track,
        Some(hand) => hand.play_under(track).map_err(ReadError::Hand)?,
    };
    // No instrument takes both this and a hand.
    let (track, chords) = match json.fingerstyle {
        FingerstyleModeJson::AsWritten => (track, chords),
        FingerstyleModeJson::Improvised(json) => {
            let (track, harmony) = json.play_with(track).map_err(ReadError::Hand)?;
            (track, Some(harmony))
        }
    };
    let track = match json.expression {
        ExpressionJson::AsWritten => track,
        ExpressionJson::Improvised(strength) => improvise::expression(track, strength),
    };
    Ok(Plain {
        track,
        ornaments: json.ornaments,
        unevenness: json.unevenness,
        chords,
        alone,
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
                .palm_mute(PalmMute::percent(note.palm_mute))
                .swell(Swell::percent(note.swell))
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
                    .on_beat(chord.on_beat.into())
                    .emphasis(chord.emphasis)
                    .palm_mute(PalmMute::percent(chord.palm_mute))
                    .swell(Swell::percent(chord.swell));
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
