//! Ornaments: the notes a player adds to a melody's, and where one adds
//! them unasked.
//!
//! Where trills and mordents go is fitted to the signs in scores typeset by
//! the volunteers of the Mutopia Project (see `CREDITS.md`). How often Irish
//! players cut, strike and roll, and how short those notes are, follows
//! published counts of flute recordings (`doc/planner.md`); where they do is
//! by judgement.

use crate::instrument::{HarpKind, Instrument, InstrumentKind};
use crate::math;
use crate::plan::accent;
use crate::plan::expression::Reading;
use crate::plan::harmony::CHORD_SPREAD;
use crate::plan::left_hand::Bars;
use crate::plan::rules::{as_timed, key_of, sound_seed};
use crate::plan::track::{Event, Lead, Pitch, Style, Track, TrackNote};
use crate::random::Random;
use crate::time::Micros;

/// Notes played in the place of one ([`play_ornaments`]), of the note
/// itself, the one above it and the one below it in the key of the track.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ornament {
    /// The note above and the note in turn, starting above, for up to half
    /// the note's length, then the note held. On a short note the note, the
    /// one above and the note.
    Trill,
    /// The note, the one below and the note.
    Mordent,
    /// The one above, the note, the one below and the note.
    Turn,
    /// A very short note above, then the note, as Irish players part and
    /// stress notes. After that very note above, the short one is the next
    /// higher, so that it is not the same note struck twice.
    Cut,
    /// A very short note below, then the note.
    Strike,
    /// The note, a cut, the note, a strike and the note, all three as long.
    /// On a shorter note it starts with the cut, on a very short one it is a
    /// cut alone.
    Roll,
}

/// Which ornaments [`improvise_ornaments`] adds, and where.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum OrnamentStyle {
    /// Trills and mordents where composers of the 18th century wrote them:
    /// trills most on dotted and long notes that step down after.
    #[default]
    Classical,
    /// Cuts, strikes and rolls, as in Irish music: cuts most on beats and
    /// between notes of one pitch, rolls on notes of a beat or more.
    Folk,
}

impl OrnamentStyle {
    /// The style that suits `instrument`: folk on the folk harp, else
    /// classical.
    pub fn usual(instrument: &Instrument) -> OrnamentStyle {
        match instrument {
            Instrument::Harp(harp) if harp.kind == HarpKind::Folk => OrnamentStyle::Folk,
            _ => OrnamentStyle::Classical,
        }
    }
}

/// How long the short note of a cut or a strike is, and one of a trill, a
/// mordent or a turn; and each at least on a voice, which glides to it.
const GRACE: Micros = Micros(45_000);
const SHAKE: Micros = Micros(70_000);
const SUNG: Micros = Micros(90_000);

/// How long each is on the harp where the note is long enough: the finger
/// that plucked one comes back to stop it, which takes time.
const PLUCKED: Micros = Micros(100_000);

/// How much longer than what the planner takes for a chord they are at least.
const APART: i64 = 5_000;

/// The most times a trill goes up and back.
const MOST_SHAKES: i64 = 6;

/// How much softer the notes added are than the note, in dB, but for the
/// first of a trill and of a turn. A guess.
const ADDED_DB: f64 = -3.0;

/// How long the strings of a harp ring on past the short notes: until just
/// after the next string speaks, when the finger stops them.
const RINGS: Micros = Micros(30_000);

/// The longest note that is rolled unasked.
const LONGEST_ROLL: Micros = Micros(1_000_000);

/// `track` with `ornaments` played, each on the event at its place in
/// [`Track::events`]: to call after [`crate::improvise_expression`], which
/// would take the short notes for the melody's, and before
/// [`crate::Rubato::apply`], of a rubato made up before.
///
/// The notes of an ornament fill the time of the note, starting with it.
/// They have its hand, phone and emphasis, and its gain, 3 dB less for those
/// added. The last of them stays in the note's place in the events, the
/// others follow after all events. On the harp the strings of those added ring
/// on until the next has spoken, 30 ms, and they are longer, up to 100 ms
/// where the note leaves room. A given lead ([`Lead::Given`]) with the
/// note leads over all of them.
///
/// The notes above and below are a semitone or a tone away, whichever is
/// heard more in the track, so they fit any mode; pass a part in another key
/// as a track of its own.
///
/// Left as it is: an event that is not a note, a place there is none at, a
/// note too short (under 135 ms for a cut, a strike and a roll, 210 ms for a
/// trill and a mordent, 350 ms for a turn; longer on a voice and in a slow
/// harmony) or with a start before 0, and a track of another style than a
/// melody or a harmony. Of two ornaments on one event, the first is played.
pub fn play_ornaments(track: Track, ornaments: &[(usize, Ornament)]) -> Track {
    let mut track = track;
    let Some(speed) = Speed::of(&track) else {
        return track;
    };
    let heard = heard(&track);
    let by_time = accent::by_time(track.instrument.kind());
    let strings_ring = track.instrument.kind() == InstrumentKind::Harp;
    let mut done = vec![false; track.events.len()];
    for &(at, ornament) in ornaments {
        let Some(Event::Note(note)) = track.events.get(at) else {
            continue;
        };
        if done[at] || note.start.0 < 0 {
            continue;
        }
        let Some(parts) = parts(ornament, note.length, speed) else {
            continue;
        };
        done[at] = true;
        let note = note.clone();
        let mut higher = above(note.pitch, &heard);
        let cut = matches!(ornament, Ornament::Cut | Ornament::Roll);
        if cut && parts[0].step == Step::Above && sounds_before(&track, note.start, higher) {
            higher = above(higher, &heard);
        }
        let pitches = [below(note.pitch, &heard), note.pitch, higher];
        let mut played = Vec::with_capacity(parts.len());
        let mut start = note.start;
        for (i, part) in parts.iter().enumerate() {
            let mut next = TrackNote {
                pitch: match part.step {
                    Step::Below => pitches[0],
                    Step::Note => pitches[1],
                    Step::Above => pitches[2],
                },
                start,
                length: part.length,
                ..note.clone()
            };
            if part.soft {
                next.gain_db += ADDED_DB;
            }
            if strings_ring && i + 1 < parts.len() {
                let end = note.start.0.saturating_add(note.length.0);
                let left = end - start.0 - part.length.0;
                next.rings = Micros(left.min(RINGS.0));
            }
            if i > 0 {
                next.join = crate::sound::Join::Auto;
                // One note starts late on a downbeat, not each.
                if by_time {
                    next.weight = note.weight.map(|weight| weight.min(0.9));
                }
            }
            start = Micros(start.0.saturating_add(part.length.0));
            played.push(next);
        }
        if let Style::Harmony(Lead::Given(lead)) = &mut track.style {
            let spread = as_timed(CHORD_SPREAD, track.tempo_factor).0;
            let leads = lead.iter().any(|&(at, pitch)| {
                key_of(pitch) == key_of(note.pitch) && (at.0 - note.start.0).abs() < spread
            });
            if leads {
                lead.extend(played.iter().skip(1).map(|n| (n.start, n.pitch)));
                lead.push((note.start, played[0].pitch));
            }
        }
        if let Some(last) = played.pop() {
            track.events[at] = Event::Note(last);
        }
        track.events.extend(played.into_iter().map(Event::Note));
    }
    track
}

/// Ornaments a player adds unasked to the melody of `track`, by the place of
/// their notes in [`Track::events`], in the order they sound: to play with
/// [`play_ornaments`], or to look at or change first, or to print as signs.
///
/// `amount` is how many, from 0, none, to 1, many; more than 1 counts as 1,
/// less than 0 and NaN as 0. At a half in [`OrnamentStyle::Folk`] a dance tune
/// has about as many as Irish flute players add, a note in four. `bars` says
/// where the beats are; a note outside them gets no ornament, nor does one too
/// short for it, nor one right after another with one.
///
/// Each is drawn by how well it suits its place, from the track's
/// [`Track::seed`], the start and the pitch: the same track gives the same
/// ornaments, another seed others.
///
/// None for a track of another style than a melody or a harmony with a lead,
/// for one whose times the planner refuses, and where the bars are not as
/// [`Bars`] says. The melody of a harmony is its lead; its chord events
/// get none.
pub fn improvise_ornaments(
    track: &Track,
    bars: &Bars,
    style: OrnamentStyle,
    amount: f64,
) -> Vec<(usize, Ornament)> {
    if amount > 0.0 && bars.are_valid() {
        chosen(track, bars, style, amount.min(1.0)).unwrap_or_default()
    } else {
        Vec::new()
    }
}

fn chosen(
    track: &Track,
    bars: &Bars,
    style: OrnamentStyle,
    amount: f64,
) -> Option<Vec<(usize, Ornament)>> {
    let speed = Speed::of(track)?;
    let led = Reading::of(track, 0.0)?.led()?;
    let mut melody: Vec<(usize, &TrackNote)> = Vec::new();
    for (at, event) in track.events.iter().enumerate() {
        if let Event::Note(note) = event
            && led.contains(&(note.start, key_of(note.pitch)))
        {
            melody.push((at, note));
        }
    }
    melody.sort_by_key(|(_, note)| note.start);
    melody.dedup_by_key(|(_, note)| note.start);
    let mut chosen = Vec::new();
    let mut after_one = false;
    for (i, &(at, note)) in melody.iter().enumerate() {
        let before = i.checked_sub(1).map(|i| melody[i].1);
        let next = melody.get(i + 1).map(|next| next.1);
        let ornament = place(bars, before, note, next).and_then(|place| {
            let seed = sound_seed(track.seed, note.start, &[note.pitch]);
            let mut draw = Random::new(seed as i64).next_double();
            let options = match style {
                OrnamentStyle::Classical => classical(&place, amount),
                OrnamentStyle::Folk => folk(&place, note.length, amount),
            };
            let drawn = options.into_iter().find(|&(_, share)| {
                draw -= share;
                draw < 0.0
            });
            drawn.map(|(ornament, _)| ornament)
        });
        let ornament = ornament
            .filter(|&ornament| !after_one && parts(ornament, note.length, speed).is_some());
        after_one = ornament.is_some();
        chosen.extend(ornament.map(|ornament| (at, ornament)));
    }
    Some(chosen)
}

/// How long the short notes are on a track.
#[derive(Clone, Copy)]
struct Speed {
    /// At least.
    grace: i64,
    shake: i64,
    /// At most, where it is more.
    most: i64,
}

impl Speed {
    /// Of a melody or a harmony whose tempo factor the planner takes.
    fn of(track: &Track) -> Option<Speed> {
        let least = match track.style {
            Style::Melody => 0,
            Style::Harmony(_) if track.tempo_factor.is_finite() && track.tempo_factor > 0.0 => {
                as_timed(CHORD_SPREAD, track.tempo_factor)
                    .0
                    .saturating_add(APART)
            }
            _ => return None,
        };
        let sung = match track.instrument.kind() {
            InstrumentKind::Voice => SUNG.0,
            _ => 0,
        };
        Some(Speed {
            grace: GRACE.0.max(least).max(sung),
            shake: SHAKE.0.max(least).max(sung),
            most: match track.instrument.kind() {
                InstrumentKind::Harp => PLUCKED.0,
                _ => 0,
            },
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Below,
    Note,
    Above,
}

/// A note of an ornament.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Part {
    step: Step,
    length: Micros,
    /// Whether it is softer than the note.
    soft: bool,
}

/// The notes of `ornament` on a note `length` long; none where it is too
/// short.
fn parts(ornament: Ornament, length: Micros, speed: Speed) -> Option<Vec<Part>> {
    let lasts = length.0;
    let long = |times: i64, unit: i64| lasts >= unit.saturating_mul(times);
    // As long as leaves the note its share, between the least and the most.
    let share = |least: i64, times: i64| least.max(speed.most.min(lasts / times));
    let (grace, shake) = match ornament {
        Ornament::Roll if long(9, speed.grace) => (share(speed.grace, 9), speed.shake),
        Ornament::Roll if long(6, speed.grace) => (share(speed.grace, 6), speed.shake),
        Ornament::Trill | Ornament::Turn if long(5, speed.shake) => {
            (speed.grace, share(speed.shake, 5))
        }
        _ => (share(speed.grace, 3), share(speed.shake, 3)),
    };
    let part = |step, length, soft| Part {
        step,
        length: Micros(length),
        soft,
    };
    let mut parts = match ornament {
        Ornament::Trill if long(5, shake) => {
            let shakes = (lasts / 2 / (2 * shake)).clamp(2, MOST_SHAKES);
            let mut parts = Vec::new();
            for i in 0..shakes {
                parts.push(part(Step::Above, shake, i > 0));
                parts.push(part(Step::Note, shake, true));
            }
            parts.pop();
            parts
        }
        Ornament::Trill if long(3, shake) => vec![
            part(Step::Note, shake, false),
            part(Step::Above, shake, true),
        ],
        Ornament::Mordent if long(3, shake) => vec![
            part(Step::Note, shake, false),
            part(Step::Below, shake, true),
        ],
        Ornament::Turn if long(5, shake) => vec![
            part(Step::Above, shake, false),
            part(Step::Note, shake, true),
            part(Step::Below, shake, true),
        ],
        Ornament::Roll if long(9, grace) => {
            let third = lasts / 3;
            vec![
                part(Step::Note, third, false),
                part(Step::Above, grace, true),
                part(Step::Note, third - grace, false),
                part(Step::Below, grace, true),
            ]
        }
        Ornament::Roll if long(6, grace) => vec![
            part(Step::Above, grace, true),
            part(Step::Note, lasts / 2 - grace, false),
            part(Step::Below, grace, true),
        ],
        Ornament::Cut | Ornament::Roll if long(3, grace) => vec![part(Step::Above, grace, true)],
        Ornament::Strike if long(3, grace) => vec![part(Step::Below, grace, true)],
        _ => return None,
    };
    let before: i64 = parts.iter().map(|part| part.length.0).sum();
    parts.push(part(Step::Note, lasts - before, false));
    Some(parts)
}

/// Whether a note of `pitch` in `track` sounds up to `start`, or stops so
/// shortly before that it would be heard struck twice.
fn sounds_before(track: &Track, start: Micros, pitch: Pitch) -> bool {
    track.events.iter().any(|event| match event {
        Event::Note(note) => {
            let end = note.start.0.saturating_add(note.length.0);
            key_of(note.pitch) == key_of(pitch)
                && note.start < start
                && end.saturating_add(JUST_BEFORE.0) >= start.0
        }
        _ => false,
    })
}

/// How long the end of a note is still just before the next.
const JUST_BEFORE: Micros = Micros(100_000);

/// How long each pitch class sounds in `track`, in µs.
fn heard(track: &Track) -> [f64; 12] {
    let mut heard = [0.0; 12];
    let mut add = |pitch: Pitch, length: Micros| {
        heard[usize::from(key_of(pitch) % 12)] += length.0.max(0) as f64;
    };
    for event in &track.events {
        match event {
            Event::Note(note) => add(note.pitch, note.length),
            Event::Chord(chord) => chord.pitches.iter().for_each(|&p| add(p, chord.length)),
            Event::Hit(_) => {}
        }
    }
    heard
}

/// How well a pitch class goes with what is `heard`: by its own time and, for
/// one the tune leaves out, by its fifths'.
fn fits(key: u8, heard: &[f64; 12]) -> f64 {
    let class = usize::from(key % 12);
    heard[class] + 0.01 * (heard[(class + 5) % 12] + heard[(class + 7) % 12])
}

/// The note above, a tone where neither suits better.
fn above(pitch: Pitch, heard: &[f64; 12]) -> Pitch {
    let key = key_of(pitch);
    if key > 125 {
        return pitch;
    }
    let near = fits(key + 1, heard) > fits(key + 2, heard);
    moved(pitch, if near { key + 1 } else { key + 2 })
}

/// The note below, a semitone where neither suits better.
fn below(pitch: Pitch, heard: &[f64; 12]) -> Pitch {
    let key = key_of(pitch);
    if key < 2 {
        return pitch;
    }
    let far = fits(key - 2, heard) > fits(key - 1, heard);
    moved(pitch, if far { key - 2 } else { key - 1 })
}

fn moved(pitch: Pitch, key: u8) -> Pitch {
    match pitch {
        Pitch::Key(_) => Pitch::Key(key),
        Pitch::Exact { cents, .. } => Pitch::Exact { key, cents },
    }
}

/// Where a note stands in its melody: each an index into [`Odds`]' tables.
struct Place {
    length: usize,
    beat: usize,
    from: usize,
    to: usize,
}

/// On what a note starts.
const BAR: usize = 0;
const BEAT: usize = 1;
const HALF: usize = 2;
const FINE: usize = 3;

/// How the melody moves.
const REST: usize = 0;
const SAME: usize = 1;
const STEP_UP: usize = 2;
const STEP_DOWN: usize = 3;
const LEAP_UP: usize = 4;
const LEAP_DOWN: usize = 5;

/// The lengths told apart, in beats, each up to about the middle between it
/// and the next: a quarter or less, a third, a half, three quarters, one, one
/// and a half, two or more.
const LENGTHS: [f64; 6] = [0.29, 0.42, 0.62, 0.9, 1.25, 1.8];

/// The index of a whole beat in them.
const WHOLE: usize = 4;

/// How far from a beat, in beats, a note is still on it.
const ON_BEAT: f64 = 0.06;

/// How long at most before a bar one is still on it.
const EARLY: Micros = Micros(50_000);

/// The rest, in beats, that parts two notes of the melody.
const PARTED: f64 = 0.25;

/// The place of `note` in `bars`, if it starts in them.
fn place(
    bars: &Bars,
    before: Option<&TrackNote>,
    note: &TrackNote,
    next: Option<&TrackNote>,
) -> Option<Place> {
    // A note played a little early is on its bar.
    let first = bars.starts.first()?;
    let shortest = (bars.starts[1].0 - first.0) as f64 / f64::from(bars.beats);
    let early = (shortest * ON_BEAT).min(EARLY.0 as f64) as i64;
    let bar = bars
        .starts
        .partition_point(|start| start.0 <= note.start.0.saturating_add(early))
        .checked_sub(1)?;
    let (start, end) = (bars.starts[bar], *bars.starts.get(bar + 1)?);
    let beat = (end.0 - start.0) as f64 / f64::from(bars.beats);
    let at = (note.start.0 - start.0) as f64 / beat;
    let near = |x: f64| (x - x.round()).abs() <= ON_BEAT;
    let length = note.length.0 as f64 / beat;
    let moves = |from: &TrackNote, to: &TrackNote| {
        let rest = to.start.0 - from.start.0.saturating_add(from.length.0);
        if rest as f64 > PARTED * beat {
            return REST;
        }
        match i16::from(key_of(to.pitch)) - i16::from(key_of(from.pitch)) {
            0 => SAME,
            1 | 2 => STEP_UP,
            -2 | -1 => STEP_DOWN,
            up if up > 0 => LEAP_UP,
            _ => LEAP_DOWN,
        }
    };
    Some(Place {
        length: LENGTHS.iter().filter(|&&most| length >= most).count(),
        beat: if near(at) && at.round() == 0.0 {
            BAR
        } else if near(at) {
            BEAT
        } else if near(2.0 * at) {
            HALF
        } else {
            FINE
        },
        from: before.map_or(REST, |before| moves(before, note)),
        to: next.map_or(REST, |next| moves(note, next)),
    })
}

/// How likely an ornament is written on a note, in natural logarithms of the
/// odds: the sum of what its place gives.
struct Odds {
    base: f64,
    length: [f64; 7],
    beat: [f64; 4],
    /// From rest, the same note, a step up and down, a leap up and down.
    from: [f64; 6],
    to: [f64; 6],
}

impl Odds {
    fn of(&self, place: &Place) -> f64 {
        self.base
            + self.length[place.length]
            + self.beat[place.beat]
            + self.from[place.from]
            + self.to[place.to]
    }
}

const TRILL: Odds = Odds {
    base: -5.5,
    length: [-1.6, -0.5, -0.8, 1.7, -1.0, 1.6, 0.6],
    beat: [0.5, 0.9, 0.1, -1.5],
    from: [-0.3, 0.3, 0.2, 0.2, -0.7, 0.4],
    to: [0.2, -0.8, 0.6, 2.0, -1.1, -0.8],
};

const MORDENT: Odds = Odds {
    base: -8.2,
    length: [-1.4, -0.2, -0.1, 1.3, 0.9, -0.2, -0.3],
    beat: [0.5, 1.0, -0.2, -1.3],
    from: [-0.1, -1.0, 1.3, -0.8, 0.6, -0.1],
    to: [-0.2, 0.6, 1.3, -0.4, -1.0, -0.3],
};

/// How many times the odds of the scores an amount of 1 has: those count the
/// notes of all parts, and players added more than was written.
const MORE: f64 = 9.0;

/// The ornaments that may go on a note at `place`, and how likely each is.
fn classical(place: &Place, amount: f64) -> [(Ornament, f64); 3] {
    let share = |odds: &Odds| {
        let odds = MORE * amount * math::exp(odds.of(place));
        odds / (1.0 + odds)
    };
    let trill = share(&TRILL);
    [
        (Ornament::Trill, trill),
        (Ornament::Mordent, (1.0 - trill) * share(&MORDENT)),
        (Ornament::Roll, 0.0),
    ]
}

/// As [`classical`], in Irish music.
fn folk(place: &Place, length: Micros, amount: f64) -> [(Ornament, f64); 3] {
    let more = 2.0 * amount;
    let on_beat = matches!(place.beat, BAR | BEAT);
    let roll = if on_beat && place.length >= WHOLE && length <= LONGEST_ROLL {
        0.45
    } else {
        0.0
    };
    let cut = match (place.beat, place.from) {
        (_, SAME) => 0.45,
        (HALF | FINE, _) => 0.08,
        _ => 0.3,
    };
    let strike = match place.from {
        // It would be the note before again.
        STEP_UP => 0.0,
        SAME | STEP_DOWN | LEAP_DOWN => 0.09,
        _ => 0.05,
    };
    let left = 1.0 - (more * roll).min(1.0);
    [
        (Ornament::Roll, more * roll),
        (Ornament::Cut, left * more * cut),
        (Ornament::Strike, left * more * strike),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instrument::{Clarinet, Flute, Harp, Harpsichord, Organ, Piano, Voice};
    use crate::plan::track::{Hand, NoteEnd, TrackChord};
    use crate::{Session, improvise_expression, improvise_rubato};

    /// Notes of `keys` (0: a rest) and lengths in eighths of `eighth` µs.
    fn melody(instrument: Instrument, eighth: i64, notes: &[(u8, i64)]) -> Track {
        let mut at = 0;
        let mut events = Vec::new();
        for &(key, eighths) in notes {
            if key > 0 {
                let (start, length) = (Micros(at * eighth), Micros(eighths * eighth));
                events.push(Event::Note(TrackNote::new(Pitch::Key(key), start, length)));
            }
            at += eighths;
        }
        Track::new(instrument, Style::Melody, events)
    }

    /// The first half of The Irish Washerwoman, in G, without its upbeat.
    fn jig() -> Vec<(u8, i64)> {
        [
            71, 67, 67, 62, 67, 67, 71, 67, 71, 74, 72, 71, 72, 69, 69, 64, 69, 69, 72, 69, 72, 76,
            74, 72, 71, 67, 67, 62, 67, 67, 71, 67, 71, 74, 72, 71, 72, 71, 72, 69, 74, 72,
        ]
        .into_iter()
        .map(|key| (key, 1))
        .chain([(71, 1), (67, 1), (67, 1), (67, 3)])
        .collect()
    }

    /// Its short notes have one length.
    fn piano() -> Instrument {
        Instrument::Piano(Piano::default())
    }

    fn harp() -> Instrument {
        Instrument::Harp(Harp::default().kind(HarpKind::Folk))
    }

    /// Key, start and length in ms of the notes, by start.
    fn notes(track: &Track) -> Vec<(u8, i64, i64)> {
        let mut notes: Vec<_> = track
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Note(n) => Some((key_of(n.pitch), n.start.0 / 1000, n.length.0 / 1000)),
                _ => None,
            })
            .collect();
        notes.sort_by_key(|n| n.1);
        notes
    }

    #[test]
    fn plays_each_ornament() {
        // C major, so that E has F above it and D below, B below C.
        let scale: Vec<_> = [60, 62, 64, 65, 67, 69, 71, 72].map(|key| (key, 1)).into();
        let on = |at: usize, ornament, ms: i64| {
            let track = melody(piano(), ms * 1000, &scale);
            let played = play_ornaments(track, &[(at, ornament)]);
            let from = ms * at as i64;
            let within = notes(&played)
                .into_iter()
                .filter(|n| (from..from + ms).contains(&n.1));
            within.map(|n| (n.0, n.1 - from, n.2)).collect::<Vec<_>>()
        };
        assert_eq!(on(2, Ornament::Cut, 200), [(65, 0, 45), (64, 45, 155)]);
        assert_eq!(on(2, Ornament::Strike, 200), [(62, 0, 45), (64, 45, 155)]);
        assert_eq!(
            on(0, Ornament::Mordent, 300),
            [(60, 0, 70), (59, 70, 70), (60, 140, 160)]
        );
        assert_eq!(
            on(2, Ornament::Turn, 400),
            [(65, 0, 70), (64, 70, 70), (62, 140, 70), (64, 210, 190)]
        );
        assert_eq!(
            on(2, Ornament::Trill, 300),
            [(64, 0, 70), (65, 70, 70), (64, 140, 160)]
        );
        // Half the note, then held.
        let long = on(2, Ornament::Trill, 1000);
        assert_eq!(
            long.iter().map(|n| n.0).collect::<Vec<_>>(),
            [65, 64, 65, 64, 65, 64]
        );
        assert_eq!(long[5], (64, 350, 650));
        assert_eq!(
            on(2, Ornament::Roll, 600),
            [
                (64, 0, 200),
                (65, 200, 45),
                (64, 245, 155),
                (62, 400, 45),
                (64, 445, 155)
            ]
        );
        assert_eq!(
            on(2, Ornament::Roll, 300),
            [(65, 0, 45), (64, 45, 105), (62, 150, 45), (64, 195, 105)]
        );
        assert_eq!(on(2, Ornament::Roll, 200), on(2, Ornament::Cut, 200));
        // Too short.
        for ornament in [
            Ornament::Trill,
            Ornament::Mordent,
            Ornament::Turn,
            Ornament::Cut,
        ] {
            assert_eq!(on(2, ornament, 100), [(64, 0, 100)]);
        }
    }

    /// Stepping down, a cut is not the note before struck again.
    #[test]
    fn cuts_above_the_note_before() {
        // F E as in Greensleeves, in A minor.
        let tune = [
            (69, 2),
            (72, 2),
            (74, 2),
            (67, 2),
            (77, 1),
            (76, 2),
            (74, 2),
        ];
        let track = melody(harp(), 150_000, &tune);
        for ornament in [Ornament::Cut, Ornament::Roll] {
            let played = notes(&play_ornaments(track.clone(), &[(5, ornament)]));
            assert_eq!(played[4], (77, 1200, 150));
            assert_eq!((played[5].0, played[5].1, played[6].0), (79, 1350, 76));
        }
        // Not after a rest.
        let rested = [(77, 1), (0, 1), (76, 2)];
        let track = melody(harp(), 150_000, &rested);
        let played = notes(&play_ornaments(track, &[(1, Ornament::Cut)]));
        assert_eq!(played[1].0, 77);
    }

    /// On the harp the short notes are longer where there is room and ring on
    /// until the next has spoken, up to a new stroke on their string.
    #[test]
    fn plucks_the_short_notes_of_the_harp() {
        let session = Session::new(48_000).unwrap();
        // When each pluck starts and how long it sounds before it is let go,
        // in ms.
        let held = |instrument: Instrument, ms: i64, ornament, end| {
            let track = melody(instrument, ms * 1000, &[(64, 1)]).note_end(end);
            let plan = session.plan(&play_ornaments(track, &[(0, ornament)]));
            let plan = plan.unwrap();
            let plucks = plan.placements().iter().filter(|p| !p.release);
            plucks
                .map(|p| (p.at / 48, p.count / 48))
                .collect::<Vec<_>>()
        };
        let (release, fade) = (NoteEnd::Release, NoteEnd::Fade);
        let cut = Ornament::Cut;
        assert_eq!(held(harp(), 600, cut, release), [(0, 130), (100, 500)]);
        assert_eq!(held(harp(), 180, cut, release), [(0, 90), (60, 120)]);
        assert_eq!(held(harp(), 135, cut, release), [(0, 75), (45, 90)]);
        assert_eq!(held(piano(), 600, cut, release), [(0, 45), (45, 555)]);
        // 60 ms more, as every note that fades.
        assert_eq!(held(harp(), 600, cut, fade), [(0, 190), (100, 500)]);
        // Each string is left before it is plucked again.
        let trill = held(harp(), 1000, Ornament::Trill, release);
        assert_eq!(trill[..3], [(0, 130), (100, 130), (200, 130)]);
    }

    /// The event keeps its place and its fields, the notes added follow.
    #[test]
    fn keeps_the_events_and_what_they_say() {
        let mut track = melody(piano(), 200_000, &[(60, 2), (62, 2)]);
        let Event::Note(note) = &mut track.events[0] else {
            panic!()
        };
        (note.gain_db, note.weight, note.emphasis) = (2.0, Some(1.0), 0.5);
        let written = track.clone();
        // Places there are none at, and a second one on an event.
        let asked = [(0, Ornament::Cut), (9, Ornament::Cut), (0, Ornament::Roll)];
        let played = play_ornaments(track, &asked);
        assert_eq!(played.events.len(), 3);
        assert_eq!(played.events[1], written.events[1]);
        let (Event::Note(kept), Event::Note(cut)) = (&played.events[0], &played.events[2]) else {
            panic!()
        };
        assert_eq!((kept.start, kept.length), (Micros(45_000), Micros(355_000)));
        assert_eq!(
            (kept.gain_db, kept.weight, kept.emphasis),
            (2.0, Some(1.0), 0.5)
        );
        assert_eq!(
            (cut.gain_db, cut.weight, cut.emphasis),
            (-1.0, Some(1.0), 0.5)
        );
        // On the harpsichord one note alone comes late on a downbeat.
        let track = Track {
            instrument: Instrument::Harpsichord(Harpsichord::default()),
            ..written.clone()
        };
        let played = play_ornaments(track, &asked);
        let Event::Note(kept) = &played.events[0] else {
            panic!()
        };
        assert_eq!(kept.weight, Some(0.9));
    }

    /// A tune of five notes gets the two of its key it leaves out.
    #[test]
    fn finds_the_notes_of_the_key() {
        let heard = |keys: &[u8]| {
            let notes: Vec<_> = keys.iter().map(|&key| (key, 1)).collect();
            heard(&melody(harp(), 1, &notes))
        };
        let five = heard(&[60, 62, 64, 67, 69]);
        assert_eq!(above(Pitch::Key(64), &five), Pitch::Key(65));
        assert_eq!(below(Pitch::Key(60), &five), Pitch::Key(59));
        let dorian = heard(&[62, 64, 65, 67, 69, 71, 72]);
        assert_eq!(above(Pitch::Key(69), &dorian), Pitch::Key(71));
        assert_eq!(below(Pitch::Key(62), &dorian), Pitch::Key(60));
        let exact = Pitch::Exact {
            key: 64,
            cents: 3.0,
        };
        assert_eq!(
            above(exact, &dorian),
            Pitch::Exact {
                key: 65,
                cents: 3.0
            }
        );
        for key in [0, 1, 126, 127] {
            let _ = (above(Pitch::Key(key), &five), below(Pitch::Key(key), &five));
        }
    }

    /// About as many as counted in Irish flute playing at a half: 15 notes in
    /// 100 cut, 4 struck, and in tunes with longer notes 6 rolled.
    #[test]
    fn adds_about_as_many_as_irish_players() {
        let mut tune = jig();
        // Some long notes, as other jigs and reels have.
        for at in [36, 30, 24, 12, 6] {
            tune.splice(at..at + 3, [(tune[at].0, 3)]);
        }
        let bars = Bars::new((0..=8).map(|i| Micros(i * 1_080_000)).collect(), 2).division(3);
        let count = |amount: f64| {
            let mut count = [0.0; 3];
            for seed in 0..200 {
                let track = melody(harp(), 180_000, &tune).seed(seed);
                for (_, ornament) in improvise_ornaments(&track, &bars, OrnamentStyle::Folk, amount)
                {
                    count[match ornament {
                        Ornament::Cut => 0,
                        Ornament::Strike => 1,
                        Ornament::Roll => 2,
                        other => panic!("{other:?}"),
                    }] += 0.5 / tune.len() as f64;
                }
            }
            count
        };
        let [cuts, strikes, rolls] = count(0.5);
        eprintln!("{cuts} {strikes} {rolls}");
        assert!((12.0..18.0).contains(&cuts), "{cuts}");
        assert!((3.0..6.0).contains(&strikes), "{strikes}");
        assert!((4.0..8.0).contains(&rolls), "{rolls}");
        let sum = |amount| count(amount).iter().sum::<f64>();
        assert!(sum(0.2) < sum(0.5) && sum(0.5) < sum(1.0));
        assert_eq!(sum(0.0), 0.0);
    }

    /// Trills come where a melody steps down after a dotted note on a beat.
    #[test]
    fn trills_where_composers_do() {
        let mut tune = Vec::new();
        for _ in 0..4 {
            tune.extend([
                (67, 2),
                (72, 2),
                (74, 3),
                (72, 1),
                (71, 2),
                (67, 2),
                (69, 2),
                (74, 2),
            ]);
        }
        let bars = Bars::new((0..=8).map(|i| Micros(i * 2_000_000)).collect(), 4);
        let instrument = Instrument::Harpsichord(Harpsichord::default());
        assert_eq!(OrnamentStyle::usual(&instrument), OrnamentStyle::Classical);
        assert_eq!(OrnamentStyle::usual(&harp()), OrnamentStyle::Folk);
        let (mut dotted, mut all) = (0, 0);
        for seed in 0..50 {
            let track = melody(instrument.clone(), 250_000, &tune).seed(seed);
            let chosen = improvise_ornaments(&track, &bars, OrnamentStyle::Classical, 0.5);
            all += chosen.len();
            dotted += chosen.iter().filter(|(at, _)| at % 8 == 2).count();
            assert!(chosen.windows(2).all(|pair| pair[0].0 + 1 < pair[1].0));
            let again = improvise_ornaments(&track, &bars, OrnamentStyle::Classical, 0.5);
            assert_eq!(chosen, again);
        }
        assert!(dotted > 100 && 2 * dotted > all, "{dotted} of {all}");
    }

    /// What it plays, the planner takes, on every instrument and in both
    /// styles, over a left hand, with an expression and a rubato.
    #[test]
    fn is_planned_on_every_instrument() {
        let bars = Bars::new((0..=8).map(|i| Micros(i * 1_800_000)).collect(), 2).division(3);
        for instrument in [
            harp(),
            Instrument::Piano(Piano::default()),
            Instrument::Harpsichord(Harpsichord::default()),
            Instrument::Organ(Organ::default()),
            Instrument::Flute(Flute::default()),
            Instrument::Clarinet(Clarinet::default()),
            Instrument::Voice(Voice::new(crate::Singer::male())),
        ] {
            for harmony in [false, true] {
                let kind = instrument.kind();
                if harmony && kind == InstrumentKind::Voice {
                    continue;
                }
                let mut track = melody(instrument.clone(), 300_000, &jig());
                if harmony {
                    track.style = Style::Harmony(Lead::Highest);
                    track.tempo_factor = 0.6;
                    let low = TrackNote::new(Pitch::Key(50), Micros(0), Micros(900_000));
                    track.events.push(Event::Note(low.hand(Hand::Lower)));
                }
                let rubato = improvise_rubato(&track, 0.5);
                for style in [OrnamentStyle::Classical, OrnamentStyle::Folk] {
                    let chosen = improvise_ornaments(&track, &bars, style, 1.0);
                    assert!(!chosen.is_empty() && chosen.iter().all(|&(at, _)| at < 46));
                    let played = play_ornaments(improvise_expression(track.clone(), 0.5), &chosen);
                    assert!(played.events.len() > track.events.len());
                    let session = Session::new(48_000).unwrap();
                    let plan = session.plan(&rubato.apply(played));
                    match plan {
                        Ok(plan) => assert!(plan.samples() > 48_000 * 10),
                        // Its data is not here.
                        Err(crate::Error::MissingData(_)) => {}
                        Err(error) => panic!("{kind:?} {style:?}: {error}"),
                    }
                }
            }
        }
    }

    /// A given lead leads over the notes of its ornaments, too.
    #[test]
    fn leads_over_the_ornaments_of_a_lead() {
        let mut track = melody(piano(), 400_000, &[(64, 1), (62, 1)]);
        track.style = Style::Harmony(Lead::Given(vec![(Micros(0), Pitch::Key(64))]));
        let played = play_ornaments(track, &[(0, Ornament::Cut), (1, Ornament::Cut)]);
        let Style::Harmony(Lead::Given(lead)) = &played.style else {
            panic!()
        };
        assert_eq!(lead.len(), 3);
        assert_eq!(lead[1], (Micros(45_000), Pitch::Key(64)));
        assert!(matches!(lead[2], (Micros(0), Pitch::Key(65 | 66))));
    }

    #[test]
    fn leaves_what_it_cannot_ornament() {
        let good = Bars::new(vec![Micros(0), Micros(2_000_000)], 4);
        let tune = melody(harp(), 500_000, &[(64, 1), (64, 1), (62, 2)]);
        let none = |track: &Track, bars: &Bars, amount| {
            assert_eq!(
                improvise_ornaments(track, bars, OrnamentStyle::Folk, amount),
                []
            );
        };
        assert!(!improvise_ornaments(&tune, &good, OrnamentStyle::Folk, 9.0).is_empty());
        for amount in [0.0, -1.0, f64::NAN] {
            none(&tune, &good, amount);
        }
        none(&tune, &Bars::new(vec![Micros(0)], 4), 1.0);
        let outside = Bars::new(vec![Micros(9_000_000), Micros(i64::MAX)], 4);
        none(&tune, &outside, 1.0);
        let asked = [(0, Ornament::Roll), (usize::MAX, Ornament::Roll)];
        let mut early = tune.clone();
        early.events.truncate(1);
        let Event::Note(note) = &mut early.events[0] else {
            panic!()
        };
        note.start = Micros(-1);
        let single = Track {
            style: Style::Single,
            ..tune.clone()
        };
        let chord = TrackChord::new(vec![Pitch::Key(60)], Micros(0), Micros(900_000));
        let chord = Track::new(harp(), Style::Melody, vec![Event::Chord(chord)]);
        let slow = Track {
            style: Style::Harmony(Lead::Highest),
            tempo_factor: 1e-300,
            ..tune.clone()
        };
        let broken = Track {
            style: Style::Harmony(Lead::Highest),
            tempo_factor: f64::NAN,
            ..tune
        };
        for track in [early, single, chord, slow, broken] {
            none(&track, &good, 1.0);
            assert_eq!(play_ornaments(track.clone(), &asked).events, track.events);
        }
    }
}
