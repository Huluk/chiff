//! What the interfaces return as JSON: plans, and notes `chiff-score` wrote,
//! in the shape doc/c-interface.md gives.

use chiff::{Event, Hand, Pitch, Plan, Skip, Track, TrackNote};
use serde::Serialize;

use crate::failure::{CHIFF_ERROR_OTHER, Failure};
use crate::request::score::{parse_fuller, parse_scored};

#[derive(Serialize)]
struct PlanJson<'a> {
    sample_rate: u32,
    samples: u64,
    held: u64,
    clips: Vec<ClipJson<'a>>,
    placements: Vec<PlacementJson>,
    fade_out: Option<FadeJson>,
    /// Null where nothing sounds.
    loudness: Option<f64>,
}

#[derive(Serialize)]
struct ClipJson<'a> {
    id: &'a str,
    samples: usize,
    keep: bool,
}

#[derive(Serialize)]
struct PlacementJson {
    clip: usize,
    at: u64,
    skip: SkipJson,
    count: usize,
    gain: f64,
    level: f64,
    glides: Vec<GlideJson>,
    fade_out: usize,
    goes_on: Option<GoesOnJson>,
    release: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum SkipJson {
    At(usize),
    RisingFrom { from: usize, within: usize },
}

#[derive(Serialize)]
struct GlideJson {
    at: i64,
    over: usize,
    to: f64,
}

#[derive(Serialize)]
struct GoesOnJson {
    clip: usize,
    from: usize,
    over: usize,
}

#[derive(Serialize)]
struct FadeJson {
    from: u64,
    over: u64,
}

/// `plans` as a JSON array, numbers shortest round-trip.
pub fn plans_json(plans: &[Plan]) -> Result<String, Failure> {
    let other = |what: &str| Failure::new(CHIFF_ERROR_OTHER, format!("{what} not written as JSON"));
    let plans = plans
        .iter()
        .map(|plan| {
            let placements = plan
                .placements()
                .iter()
                .map(|p| {
                    let skip = match p.skip {
                        Skip::At(at) => SkipJson::At(at),
                        Skip::RisingFrom { from, within } => SkipJson::RisingFrom { from, within },
                        _ => return Err(other("a skip")),
                    };
                    Ok(PlacementJson {
                        clip: p.clip,
                        at: p.at,
                        skip,
                        count: p.count,
                        gain: p.gain,
                        level: p.level,
                        glides: p
                            .glides
                            .iter()
                            .map(|g| GlideJson {
                                at: g.at,
                                over: g.over,
                                to: g.to,
                            })
                            .collect(),
                        fade_out: p.fade_out,
                        goes_on: p.goes_on.map(|on| GoesOnJson {
                            clip: on.clip,
                            from: on.from,
                            over: on.over,
                        }),
                        release: p.release,
                    })
                })
                .collect::<Result<_, _>>()?;
            Ok(PlanJson {
                sample_rate: plan.sample_rate(),
                samples: plan.samples(),
                held: plan.held(),
                clips: plan
                    .clips()
                    .iter()
                    .map(|clip| ClipJson {
                        id: clip.id().as_str(),
                        samples: clip.samples(),
                        keep: clip.keep(),
                    })
                    .collect(),
                placements,
                fade_out: plan.fade_out().map(|fade| FadeJson {
                    from: fade.from,
                    over: fade.over,
                }),
                loudness: Some(plan.loudness()).filter(|loudness| loudness.is_finite()),
            })
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    serde_json::to_string(&plans).map_err(|e| other(&e.to_string()))
}

/// The left hand `left_hand` describes, written under the track `track`
/// describes: its notes as a JSON array of events, in order of start, then
/// of pitch; empty where none can be made up. A failure to read the track
/// is in track 0.
pub fn left_hand_json(track: &str, left_hand: &str) -> Result<String, Failure> {
    let left_hand =
        parse_scored(left_hand).map_err(|e| Failure::bad_json(format!("left_hand: {e}")))?;
    added_json(crate::track(track)?, |track| left_hand.play_under(track))
}

/// The notes for the right hand `right_hand` describes, written under the
/// melody of the track `track` describes, as [`left_hand_json`] returns them.
pub fn right_hand_json(track: &str, right_hand: &str) -> Result<String, Failure> {
    let right_hand =
        parse_fuller(right_hand).map_err(|e| Failure::bad_json(format!("right_hand: {e}")))?;
    added_json(crate::track(track)?, |track| right_hand.play_with(track))
}

/// The notes `write` adds after the events of `track`.
fn added_json(track: Track, write: impl FnOnce(Track) -> Track) -> Result<String, Failure> {
    let written = track.events.len();
    let added = write(track).events.split_off(written);
    let mut notes: Vec<NoteOut> = added.iter().map(NoteOut::of).collect();
    notes.sort_by_key(|note| (note.start, note.pitch));
    let events: Vec<EventOut> = notes.into_iter().map(EventOut::Note).collect();
    serde_json::to_string(&events).map_err(|e| Failure::new(CHIFF_ERROR_OTHER, e.to_string()))
}

/// An event of a track, as `request::track` reads it.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum EventOut {
    Note(NoteOut),
}

#[derive(Serialize)]
struct NoteOut {
    pitch: PitchOut,
    start: i64,
    length: i64,
    gain_db: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    weight: Option<f64>,
    hand: &'static str,
    #[serde(skip_serializing_if = "is_zero")]
    emphasis: f64,
}

fn is_zero(number: &f64) -> bool {
    *number == 0.0
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
enum PitchOut {
    Key(u8),
}

impl NoteOut {
    fn of(event: &Event) -> NoteOut {
        let Event::Note(TrackNote {
            pitch: Pitch::Key(key),
            start,
            length,
            gain_db,
            weight,
            hand,
            emphasis,
            ..
        }) = *event
        else {
            unreachable!("a hand is written as notes on keys");
        };
        NoteOut {
            pitch: PitchOut::Key(key),
            start: start.0,
            length: length.0,
            gain_db,
            weight,
            hand: match hand {
                Hand::Upper => "upper",
                Hand::Lower => "lower",
                _ => unreachable!("chiff-score writes for two hands"),
            },
            emphasis,
        }
    }
}
