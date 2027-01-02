//! Ornaments: the notes a player adds to one of a melody or of a left hand.
//!
//! How short those of Irish music are follows published measurements of flute
//! recordings (`doc/dev/arranging.md`). The shakes, striking up, leaning and the
//! mordent of the harp follow the advice of the harpist Andrew Lawrence-King
//! (`CREDITS.md`).

use crate::instrument::InstrumentKind;
use crate::instrument::cello::SLUR_LIMIT;
use crate::instrument::harp::roll::{self, Gaps};
use crate::plan::accent;
use crate::plan::bowed::TURNED;
use crate::plan::harmony::{CHORD_SPREAD, articulation, level_under_lead, polyphonic};
use crate::plan::rules::{as_timed, key_of, roll_seed, sound_seed};
use crate::plan::runs;
use crate::plan::track::{Event, Lead, Pitch, Style, Track, TrackNote};
use crate::random::hash;
use crate::signal::amplitude_db;
use crate::sound::{Join, MAX_BOOST_DB, Onset};
use crate::time::Micros;

/// Notes played in the place of one ([`play_ornaments`]), of the note
/// itself, the one above it and the one below it in the scale given, or in the
/// key of the track as heard.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ornament {
    /// The note above and the note in turn, starting above, for up to half
    /// the note's length, then the note held. On a short note the note, the
    /// one above and the note.
    Trill,
    /// The note above, held, then the note and the one above in turn, evenly, and
    /// at the end the one below and the note, which lead into the next. It fills
    /// the note, and closes a phrase.
    ClosedTrill,
    /// The note, the one below and the note; on the harp from loud to soft and
    /// from slow to fast.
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
    /// The note, the one above, the note, the one above and the note, held:
    /// from loud to soft and from slow to fast, slower on a longer note.
    Shake,
    /// As a shake, once up and back.
    ShortShake,
    /// The one below, the note, the one below and the note, as a shake.
    StrikeUp,
    /// The one above for half the note's length, two thirds of a dotted one's but on
    /// the cello, then the note, much softer. It is dotted where it lasts 1.5, 3 or 6
    /// times as long as the note before. The one above is the note before, where that
    /// is a semitone or a tone above.
    LeanAbove,
    /// As from above, from the one below.
    LeanBelow,
    /// The one below for half the note's length, at most half a second, then a mordent on
    /// the note: how French harpsichordists lean on a note from below. The one below is
    /// the note before, as in [`Ornament::LeanBelow`].
    PortDeVoix,
    /// The note, then a run into the next one of its hand: the time up to that is
    /// divided into so many `parts`, and the last of them are the run's `notes`, all
    /// as long. It goes mostly by step, in the scale, over the notes that sound with it;
    /// which way, the track's seed decides.
    Run {
        /// How many notes the run has, from 1.
        notes: u8,
        /// Into how many parts the time is divided, more than `notes`.
        parts: u8,
    },
    /// With the note, a softer one so many semitones below it. Several at once
    /// play on an instrument that can, else the note is left as it is.
    SecondVoice(u8),
    /// Up to three softer notes, each so many semitones below the note, 0 for
    /// none, plucked one after another from the lowest up just before the note,
    /// which stays in time. Where the track has no time before it, the note
    /// comes later.
    RolledChord([u8; 3]),
    /// The note, then such softer notes from the highest down.
    FallingChord([u8; 3]),
}

/// How long the short note of a cut or a strike is, and one of a trill, a
/// mordent or a turn; and each at least on a voice, which glides to it.
const GRACE: Micros = Micros(45_000);
const SHAKE: Micros = Micros(70_000);
const SUNG: Micros = Micros(90_000);

/// How long one of a trill, a mordent or a turn is on the organ where the note is long
/// enough: its pipes take up to 110 ms to speak in full, and Quantz (IX, 2) asks for a slower trill
/// where a room resounds.
const SPOKEN: Micros = Micros(125_000);

/// How long each is on the harp where the note is long enough: the finger
/// that plucked one comes back to stop it, which takes time.
const PLUCKED: Micros = Micros(100_000);

/// How long each is at least on the cello, whose fingers fall on a long and thick
/// string: B. Romberg has its trills slower than a violin's. By judgement.
const FINGERED: Micros = Micros(85_000);

/// How much longer than what the planner takes for a chord they are at least.
const APART: i64 = 5_000;

/// How long each note of a closing trill is on a note of a [`PULSE`] or more:
/// eight to the pulse, 80 a minute, as Quantz counts (1752); on a shorter one,
/// [`SHAKE`], as his ten to twelve in quick pieces.
const PULSE: Micros = Micros(750_000);
const EVEN: Micros = Micros(PULSE.0 / 8);

/// The share of a closing trill's note, about, that its first note is held.
const PREPARED: i64 = 4;

/// The level of the others. By judgement.
const EVEN_DB: f64 = -1.5;

/// The most times a trill goes up and back.
const MOST_SHAKES: i64 = 6;

/// The least weight of a note that is held for its length on an instrument that accents by
/// time ([`accent::stops`]).
const HELD: f64 = 0.5;

/// How far apart the notes of a rolled and of a falling chord start.
const ROLLED: Micros = Micros(22_000);
const FALLING: Micros = Micros(45_000);

/// How much softer those of a second voice and of a rolled chord are than the
/// note, and those of a falling chord, one after another, in dB.
const UNDER_DB: f64 = -5.0;
const FALLING_DB: [f64; 3] = [-4.0, -4.5, -5.0];

/// The length of a note whose shakes have the times given; the others' are as
/// much longer or shorter as they are, within bounds.
const SHAKEN: f64 = 900_000.0;
const SLOWER: (f64, f64) = (0.8, 1.5);

/// How much softer the notes added are than the note, in dB, but for the
/// first of a trill and of a turn. A guess; on the harp they are as loud, as
/// harpists play them.
const ADDED_DB: f64 = -3.0;

/// `track` with `ornaments` played, each on the event at its place in
/// [`Track::events`]: to call after [`crate::improvise::expression()`], which
/// would take the short notes for the melody's, and before
/// [`crate::improvise::Rubato::apply`], of a rubato made up before.
///
/// The notes of an ornament fill the time of the note, starting with it; a
/// rolled chord starts before.
/// They have its hand, phone and emphasis, and its gain, 3 dB less for those
/// added but on the harp, and falling from the first on in a shake and those
/// like it; on the organ and the harpsichord all have its own. A flute and a clarinet tongue the
/// first where they would the note, a cello turns its bow on it, but not a cut, a strike or a roll, and slur
/// the others; an organ plays them legato whatever its touch. A guitar slurs them on the
/// string, with no gain of their own, and plucks again where it has faded. The last of them stays in the note's place in the events, the
/// others follow after all events. On the harp those added
/// are longer, up to 100 ms where the note leaves room. A given lead ([`Lead::Given`]) with the
/// note leads over all of them. With a second voice or a chord a
/// [`Style::Melody`] becomes a [`Style::Harmony`] of [`Lead::Equal`].
///
/// The notes above and below are the next of `scale`, which says of each pitch
/// class, from C to B, whether it belongs to the key; without one, or with
/// one of no notes, they are a semitone or a tone away, whichever is
/// heard more in the track, so they fit any mode. Pass a part in another key
/// as a track of its own. A note leaned on from the note before, a semitone or a tone
/// away, repeats that one, whatever the scale.
///
/// Left as it is: an event that is not a note, a place there is none at, a run with no
/// next note to lead to, a note too short (under 135 ms for a cut, a strike and a roll,
/// 210 ms for a trill and a mordent, 350 ms for a turn, 400 ms for a shake;
/// `doc/arranging.md` has the others; longer on a voice, on the cello and in a slow harmony) or with a
/// start before 0, and a track of another style than a melody or a harmony. Of two
/// ornaments on one event, the first is played.
pub fn play_ornaments(
    track: Track,
    ornaments: &[(usize, Ornament)],
    scale: Option<[bool; 12]>,
) -> Track {
    let mut track = track;
    let together = ornaments.iter().any(|(_, ornament)| ornament.is_chord());
    let Some(speed) = Speed::of(&track, together) else {
        return track;
    };
    let neighbours = match scale {
        Some(scale) if scale.contains(&true) => Neighbours::Scale(scale),
        _ => Neighbours::Heard(heard(&track)),
    };
    let by_time = accent::by_time(track.instrument.kind());
    let strung = track.instrument.kind() == InstrumentKind::Guitar;
    let mut done = vec![false; track.events.len()];
    // As written: by the notes before any of them is played with an ornament.
    let dotted = |&(at, ornament): &(usize, Ornament)| is_leaned(ornament) && is_dotted(&track, at);
    let dotted: Vec<bool> = ornaments.iter().map(dotted).collect();
    let before = |&(at, ornament): &(usize, Ornament)| {
        let before = is_leaned(ornament).then(|| note_before(&track, at));
        before.flatten().map(|note| note.pitch)
    };
    let before: Vec<Option<Pitch>> = ornaments.iter().map(before).collect();
    // Notes from which length on start anew, and how: on a wind as quick as a
    // short note's.
    let anew = match articulation(&track.instrument) {
        Some(a) => {
            let attack_fraction = a.tongued_shares[0];
            Some((
                a.slur_limit,
                Join::Onset(Onset::Tongued { attack_fraction }),
            ))
        }
        None if track.instrument.kind() == InstrumentKind::Cello => Some((SLUR_LIMIT, TURNED)),
        None => None,
    };
    // Irish players part notes by a cut or a strike, not by the tongue.
    let tongued = |&(at, ornament): &(usize, Ornament)| {
        !is_irish(ornament) && anew.is_some_and(|(limit, _)| is_tongued(&track, at, limit))
    };
    let tongued: Vec<bool> = ornaments.iter().map(tongued).collect();
    let known = dotted.into_iter().zip(before).zip(tongued);
    for (&(at, ornament), ((dotted, before), tongued)) in ornaments.iter().zip(known) {
        let Some(Event::Note(note)) = track.events.get(at) else {
            continue;
        };
        if done[at] || note.start.0 < 0 {
            continue;
        }
        if ornament.is_chord() {
            let note = note.clone();
            if let Some(chord) = chord(&track, ornament, &note, speed) {
                done[at] = true;
                strike_together(&mut track, at, &note, chord);
            }
            continue;
        }
        let run = match ornament {
            Ornament::Run { notes, parts } => {
                run(&track, note, (notes, parts), speed, Some(&neighbours))
            }
            _ => None,
        };
        let (parts, keys) = match run {
            Some((parts, keys)) => (parts, keys),
            None => match parts(ornament, note.length, dotted, speed) {
                Some(parts) => (parts, Vec::new()),
                None => continue,
            },
        };
        // A longer one the planner tongues by itself.
        let tongue = anew
            .filter(|&(limit, _)| tongued && parts[0].length < limit)
            .map(|(_, tongue)| tongue);
        done[at] = true;
        let note = note.clone();
        let mut higher = neighbours.above(note.pitch);
        let irish = is_irish(ornament);
        let cut = matches!(ornament, Ornament::Cut | Ornament::Roll);
        if cut && parts[0].step == Step::Above && sounds_before(&track, note.start, higher) {
            higher = neighbours.above(higher);
        }
        let mut lower = neighbours.below(note.pitch);
        if let Some(before) = before.map(key_of) {
            let key = key_of(note.pitch);
            if (1..=2).contains(&key.saturating_sub(before)) {
                lower = moved(note.pitch, before);
            } else if (1..=2).contains(&before.saturating_sub(key)) {
                higher = moved(note.pitch, before);
            }
        }
        let pitches = [lower, note.pitch, higher];
        let mut played = Vec::with_capacity(parts.len());
        let mut start = note.start;
        let slurred = if strung && keys.is_empty() {
            slurred(&parts, ornament)
        } else {
            Vec::new()
        };
        let (mut slurs_since, mut slurred_db) = (0, 0.0);
        for (i, part) in parts.iter().enumerate() {
            let mut next = TrackNote {
                pitch: match part.step {
                    _ if i > 0 && !keys.is_empty() => moved(note.pitch, keys[i - 1]),
                    Step::Below => pitches[0],
                    Step::Note => pitches[1],
                    Step::Above => pitches[2],
                },
                start,
                length: part.length,
                ..note.clone()
            };
            let slurs = slurred.get(i) == Some(&true);
            let up = i > 0 && part.step as u8 > parts[i - 1].step as u8;
            if !slurs {
                (slurs_since, slurred_db) = (0, 0.0);
            } else {
                slurs_since += 1;
                if slurs_since <= MOST_SLURS {
                    slurred_db += if up { HAMMERED_DB } else { PULLED_DB };
                }
            }
            // An organ's keys cannot play softer, a harpsichord's hardly.
            if !by_time {
                let room = (MAX_BOOST_DB - next.gain_db).max(0.0);
                let passing = slurs_since == 1 && up && i + 1 < parts.len();
                let passing_db = if passing { PASSING_DB } else { 0.0 };
                next.gain_db += (part.db + slurred_db + passing_db).min(room);
            }
            // Below its weight may change for its time alone.
            if by_time {
                next.loud_as = note.loud_as.or(note.weight);
            }
            next.goes_on = i + 1 < parts.len();
            next.ornaments = Some(note.pitch);
            next.stands_for = (!irish && !next.goes_on && keys.is_empty()).then_some(note.length);
            if let Some(tongue) = tongue.filter(|_| i == 0) {
                next.join = tongue;
            } else if i > 0 {
                next.join = if slurs { Join::Slur } else { Join::Auto };
                // One note starts late on a downbeat, not each.
                if by_time {
                    next.weight = note.weight.map(|weight| weight.min(0.9));
                }
            }
            // On a weak beat the last note alone is held short, not each.
            if next.goes_on && track.instrument.kind() == InstrumentKind::Harpsichord {
                next.weight = next.weight.map(|weight| weight.max(HELD));
            }
            start = Micros(start.0.saturating_add(part.length.0));
            played.push(next);
        }
        let mut starts: Vec<_> = played.iter().map(|n| (n.start, n.pitch)).collect();
        starts.rotate_left(1);
        lead_on(&mut track, &note, &starts);
        if let Some(last) = played.pop() {
            track.events[at] = Event::Note(last);
        }
        track.events.extend(played.into_iter().map(Event::Note));
    }
    track
}

/// Lets the notes at `starts`, played in the place of `note`, lead where it
/// does by a given lead.
fn lead_on(track: &mut Track, note: &TrackNote, starts: &[(Micros, Pitch)]) {
    let Style::Harmony(Lead::Given(lead)) = &mut track.style else {
        return;
    };
    let spread = as_timed(CHORD_SPREAD, track.tempo_factor).0;
    let leads = lead.iter().any(|&(at, pitch)| {
        key_of(pitch) == key_of(note.pitch) && (at.0 - note.start.0).abs() < spread
    });
    if leads {
        lead.extend(starts);
    }
}

/// A note with others: how much later it starts, and how much later than it is
/// written, or earlier below 0, each of the others does, its key and its level
/// against the note, in dB.
struct Chord {
    late: i64,
    others: Vec<(i64, u8, f64)>,
}

/// The chord of `ornament` on `note` of `track`; none where the instrument
/// plays one note at a time, the note is too short or a key too low.
fn chord(track: &Track, ornament: Ornament, note: &TrackNote, speed: Speed) -> Option<Chord> {
    if !polyphonic(track.instrument.kind()) {
        return None;
    }
    let below = |semitones: u8| key_of(note.pitch).checked_sub(semitones);
    // From the highest down.
    let all = |mut semitones: [u8; 3]| {
        semitones.sort_unstable();
        let keys = semitones.into_iter().filter(|&s| s > 0).map(below);
        keys.collect::<Option<Vec<u8>>>()
            .filter(|keys| !keys.is_empty())
    };
    // The planner plays the notes under a lead softer by itself.
    let under = |count: usize| match track.style {
        Style::Harmony(Lead::Highest | Lead::Given(_)) => {
            UNDER_DB - amplitude_db(level_under_lead(count + 1))
        }
        _ => UNDER_DB,
    };
    // As a harpist rolls each anew.
    let own = |keys: &[u8]| {
        let pitches: Vec<Pitch> = keys.iter().map(|&key| Pitch::Key(key)).collect();
        roll_seed(track, note.start, &pitches)
    };
    let chord = match ornament {
        Ornament::SecondVoice(semitones) if semitones > 0 => Chord {
            late: 0,
            others: vec![(0, below(semitones)?, under(1))],
        },
        Ornament::RolledChord(semitones) => {
            let mut keys = all(semitones)?;
            keys.reverse();
            let step = ROLLED.0.min(speed.spread);
            let db = under(keys.len());
            let gaps = Gaps {
                quickest: step / 2,
                slowest: step,
                least: step / 4,
                most: speed.spread,
            };
            // The note itself is the last.
            let seed = own(&keys);
            let starts = roll::placed(keys.len() + 1, step, gaps, seed);
            let levels = roll::levels_db(&vec![1.0; keys.len()], seed);
            let lasts = starts[keys.len()];
            // Before the note, but not before the track.
            let early = lasts.min(note.start.0);
            let others = starts.into_iter().zip(&keys).zip(levels);
            let others = others.map(|((start, &key), own)| (start - early, key, db + own));
            Chord {
                late: lasts - early,
                others: others.collect(),
            }
        }
        Ornament::FallingChord(semitones) => {
            // Each a note alone to the planner.
            let step = FALLING.0.max(speed.grace);
            let keys = all(semitones)?;
            let least = speed.spread.saturating_add(APART);
            let gaps = Gaps {
                quickest: least,
                slowest: step,
                least,
                most: step * 4 / 3,
            };
            let seed = own(&keys);
            let starts = roll::placed(keys.len() + 1, step, gaps, seed);
            let levels = roll::levels_db(&vec![1.0; keys.len()], seed);
            let starts = starts.into_iter().skip(1);
            let others = starts.zip(keys).zip(FALLING_DB.into_iter().zip(levels));
            Chord {
                late: 0,
                others: others
                    .map(|((start, key), (db, own))| (start, key, db + own))
                    .collect(),
            }
        }
        _ => return None,
    };
    let latest = chord.others.iter().map(|other| other.0).max()?;
    leaves_a_third(latest.max(chord.late), note.length).then_some(chord)
}

/// Whether a note of `length` that starts `late` still lasts a third of it.
fn leaves_a_third(late: i64, length: Micros) -> bool {
    late <= length.0 - length.0 / 3
}

/// Plays `chord` on `note`, the event of `track` at the place `at`.
fn strike_together(track: &mut Track, at: usize, note: &TrackNote, chord: Chord) {
    if track.style == Style::Melody {
        track.style = Style::Harmony(Lead::Equal);
    }
    let later = |by: i64| TrackNote {
        start: Micros(note.start.0.saturating_add(by)),
        length: Micros(note.length.0 - by),
        ..note.clone()
    };
    let others = chord.others.into_iter().map(|(by, key, db)| TrackNote {
        pitch: moved(note.pitch, key),
        gain_db: note.gain_db + db,
        join: Join::Auto,
        ..later(by)
    });
    track.events.extend(others.map(Event::Note));
    let played = later(chord.late);
    if chord.late > 0 {
        lead_on(track, note, &[(played.start, played.pitch)]);
    }
    track.events[at] = Event::Note(played);
}

/// Whether [`play_ornaments`] plays `ornament` on the event of `track` at the
/// place `at` in [`Track::events`]: a note, in a style that takes ornaments,
/// long enough for it.
#[cfg(any(feature = "arrange", test))]
pub(crate) fn fits_ornament(track: &Track, at: usize, ornament: Ornament) -> bool {
    let speed = Speed::of(track, ornament.is_chord());
    let (Some(speed), Some(Event::Note(note))) = (speed, track.events.get(at)) else {
        return false;
    };
    let fits = if ornament.is_chord() {
        chord(track, ornament, note, speed).is_some()
    } else if let Ornament::Run { notes, parts } = ornament {
        run(track, note, (notes, parts), speed, None).is_some()
    } else {
        // Dotted or not, a note fits the same.
        parts(ornament, note.length, false, speed).is_some()
    };
    note.start.0 >= 0 && fits
}

impl Ornament {
    /// Whether it adds notes that sound with the note.
    fn is_chord(self) -> bool {
        matches!(
            self,
            Ornament::SecondVoice(_) | Ornament::RolledChord(_) | Ornament::FallingChord(_)
        )
    }
}

/// How long the short notes are on a track.
#[derive(Clone, Copy)]
struct Speed {
    /// At least.
    grace: i64,
    shake: i64,
    /// At most, where it is more.
    most: i64,
    /// How far apart the notes of a chord are at most.
    spread: i64,
    /// How much softer than the note those added are, in dB.
    added: f64,
    plucked: bool,
    /// On the cello.
    fingered: bool,
    /// Whether a shake and a closing trill are as quick on a long note as on a short one.
    quick: bool,
}

impl Speed {
    /// Of a melody or a harmony whose tempo factor the planner takes, or one
    /// that a melody becomes as notes sound `together`.
    fn of(track: &Track, together: bool) -> Option<Speed> {
        let spread = match track.style {
            Style::Melody if !together => None,
            Style::Melody | Style::Harmony(_)
                if track.tempo_factor.is_finite() && track.tempo_factor > 0.0 =>
            {
                Some(as_timed(CHORD_SPREAD, track.tempo_factor).0)
            }
            _ => return None,
        };
        let least = spread.map_or(0, |spread| spread.saturating_add(APART));
        let plucked = track.instrument.kind() == InstrumentKind::Harp;
        let sung = match track.instrument.kind() {
            InstrumentKind::Voice => SUNG.0,
            _ => 0,
        };
        let fingered = track.instrument.kind() == InstrumentKind::Cello;
        let most = match track.instrument.kind() {
            InstrumentKind::Harp => PLUCKED.0,
            InstrumentKind::Organ => SPOKEN.0,
            _ => 0,
        };
        Some(Speed {
            grace: GRACE.0.max(least).max(sung),
            shake: if fingered { FINGERED } else { SHAKE }
                .0
                .max(least)
                .max(sung),
            most,
            spread: spread.unwrap_or(CHORD_SPREAD.0),
            added: if plucked { 0.0 } else { ADDED_DB },
            plucked,
            fingered,
            // C. P. E. Bach prefers a quick trill to a slow one (1753, II, iii, 7), and
            // has a half trill so quick that the note seems to lose nothing (32).
            quick: track.instrument.kind() == InstrumentKind::Harpsichord,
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
#[derive(Debug, Clone, Copy, PartialEq)]
struct Part {
    step: Step,
    length: Micros,
    /// Its level against the note, in dB.
    db: f64,
}

/// The notes of an ornament from loud to soft and from slow to fast, each with
/// its time in ms on a note of [`SHAKEN`] and its level, and the level of the
/// note then held. The first is on the beat, as loud as the note. Set by
/// judgement and by ear.
type Shaded = (&'static [(Step, f64, f64)], f64);

const SHAKES: Shaded = (
    &[
        (Step::Note, 115.0, 0.0),
        (Step::Above, 85.0, -2.0),
        (Step::Note, 70.0, -3.0),
        (Step::Above, 60.0, -4.5),
    ],
    -4.0,
);
const SHORT_SHAKE: Shaded = (&[(Step::Note, 90.0, 0.0), (Step::Above, 65.0, -2.5)], -3.0);
const STRIKE_UP: Shaded = (
    &[
        (Step::Below, 95.0, 0.0),
        (Step::Note, 75.0, -1.5),
        (Step::Below, 60.0, -3.0),
    ],
    -2.0,
);
const MORDENT: Shaded = (&[(Step::Note, 90.0, 0.0), (Step::Below, 65.0, -2.5)], -3.0);

/// The level of a note leaned on. Set by ear.
const LEANED_DB: f64 = -5.0;

/// The notes of a `shaded` ornament on a note `length` long.
fn shaded((notes, held): Shaded, length: Micros, speed: Speed) -> Option<Vec<Part>> {
    let slower = if speed.quick {
        SLOWER.0
    } else {
        (length.0 as f64 / SHAKEN).clamp(SLOWER.0, SLOWER.1)
    };
    let least = if speed.fingered {
        speed.shake
    } else {
        speed.grace
    };
    let mut parts: Vec<Part> = Vec::new();
    for &(step, ms, db) in notes {
        let length = Micros(((ms * 1000.0 * slower) as i64).max(least));
        parts.push(Part { step, length, db });
    }
    hold(parts, length, held)
}

/// `parts`, then the note held at `db` for the rest of its `length`; none where
/// that is less than a third.
fn hold(mut parts: Vec<Part>, length: Micros, db: f64) -> Option<Vec<Part>> {
    let before: i64 = parts.iter().map(|part| part.length.0).sum();
    parts.push(Part {
        step: Step::Note,
        length: Micros(length.0 - before),
        db,
    });
    leaves_a_third(before, length).then_some(parts)
}

/// The notes of a run of so many of so many parts from `note`, and the keys of those
/// after the first, none without `neighbours`; none at all where there is nothing to
/// lead to or its notes are too short.
fn run(
    track: &Track,
    note: &TrackNote,
    (notes, parts): (u8, u8),
    speed: Speed,
    neighbours: Option<&Neighbours>,
) -> Option<(Vec<Part>, Vec<u8>)> {
    let next = runs::next(track, note)?;
    let lasts = next.start.0 - note.start.0;
    let each = lasts / i64::from(parts.max(1));
    if notes == 0 || notes >= parts || each < speed.shake {
        return None;
    }
    let count = usize::from(notes);
    let held = lasts - count as i64 * each;
    let part = |length, db| Part {
        step: Step::Note,
        length: Micros(length),
        db,
    };
    let mut played = vec![part(held, 0.0)];
    played.resize(count + 1, part(each, EVEN_DB));
    let Some(neighbours) = neighbours else {
        return Some((played, Vec::new()));
    };
    let from = note.start.0.saturating_add(held);
    let seed = hash(sound_seed(track.seed, note.start, &[note.pitch]));
    let scale = neighbours.scale(note.pitch);
    let scale = |key: u8| belongs(key, &scale);
    let keys = runs::lead(track, note, next, (from, each, count), scale, seed)?;
    Some((played, keys))
}

/// How many notes the shortest closing trill lasts.
const CLOSED: i64 = 6;

/// How a closing trill goes on the cello: the share of the note that its first note
/// is held at least; how many times as long as the quickest the first and the
/// second one after it are, as the trill gathers pace, and the two that lead on;
/// how many times it goes up and back at least; and how much softer all are than
/// the first, in dB. By judgement.
const HELD_FIRST: i64 = 4;
const GATHERS: [f64; 2] = [1.4, 1.2];
const LEADS_ON: f64 = 1.1;
const LEAST_TURNS: i64 = 2;
const FINGERED_DB: f64 = -2.5;

/// The notes of a closing trill of the cello on a note `length` long.
fn fingered_trill(length: Micros, speed: Speed) -> Option<Vec<Part>> {
    let each = |times: f64| Micros(speed.shake).times(times).0;
    let around = GATHERS.map(each).iter().sum::<i64>() + 2 * each(LEADS_ON);
    // Up and back again and again, after the first note and the one of the note
    // itself, of which the first note back is counted among those that gather pace.
    let left = length.0 - length.0 / HELD_FIRST - around;
    let turns = (left / speed.shake + 1) / 2;
    if turns < LEAST_TURNS {
        return None;
    }
    let shakes = 2 * turns - 1;
    let first = length.0 - around - shakes * speed.shake;
    let lengths = GATHERS
        .map(each)
        .into_iter()
        .chain((0..shakes).map(|_| speed.shake))
        .chain([each(LEADS_ON); 2]);
    let count = shakes as usize + GATHERS.len();
    let mut parts = vec![Part {
        step: Step::Above,
        length: Micros(first),
        db: 0.0,
    }];
    parts.extend(lengths.enumerate().map(|(i, length)| Part {
        step: match i {
            _ if i == count => Step::Below,
            _ if i < count && i % 2 == 1 => Step::Above,
            _ => Step::Note,
        },
        length: Micros(length),
        db: FINGERED_DB,
    }));
    Some(parts)
}

/// The notes of a closing trill on a note `length` long.
fn closed_trill(length: Micros, speed: Speed) -> Option<Vec<Part>> {
    if speed.fingered {
        return fingered_trill(length, speed);
    }
    let least = if length < PULSE || speed.quick {
        SHAKE
    } else {
        EVEN
    };
    let each = least
        .0
        .max(speed.shake)
        .max(speed.most.min(length.0 / CLOSED));
    // After the first note one of the note itself, the turns and the last two.
    let turns = ((length.0 - length.0 / PREPARED) / each - 3) / 2;
    let turns = turns.max(1);
    let first = length.0 - (2 * turns + 3) * each;
    let part = |step| Part {
        step,
        length: Micros(each),
        db: EVEN_DB,
    };
    let mut parts = vec![
        Part {
            step: Step::Above,
            length: Micros(first),
            db: 0.0,
        },
        part(Step::Note),
    ];
    for _ in 0..turns {
        parts.extend([part(Step::Above), part(Step::Note)]);
    }
    parts.extend([part(Step::Below), part(Step::Note)]);
    (first >= each).then_some(parts)
}

/// How many times as long as a note of its mordent what is left of a note leaned on with
/// one is at least: so the note is held twice as long.
const BITTEN: i64 = 4;

/// How long the note below is held at most before a mordent: Couperin writes it as an
/// eighth even before a long last note, and held for half of that it sounds like a wrong one.
const LEANED_MOST: Micros = Micros(500_000);

/// The note below, held, and a mordent, on a note `length` long.
fn port_de_voix(length: Micros, speed: Speed) -> Option<Vec<Part>> {
    let least = BITTEN * speed.shake;
    let left = length.0 - (length.0 - length.0 / 2).min(LEANED_MOST.0);
    let each = speed.shake.max(speed.most.min(left / BITTEN));
    let part = |step, length, db| Part {
        step,
        length: Micros(length),
        db,
    };
    (left >= least).then(|| {
        vec![
            part(Step::Below, length.0 - left, 0.0),
            part(Step::Note, each, LEANED_DB),
            part(Step::Below, each, LEANED_DB),
            part(Step::Note, left - 2 * each, LEANED_DB),
        ]
    })
}

/// The note before the one of `track` at the place `at`, of the same hand.
fn note_before(track: &Track, at: usize) -> Option<&TrackNote> {
    let Some(Event::Note(note)) = track.events.get(at) else {
        return None;
    };
    let before = track.events.iter().filter_map(|event| match event {
        Event::Note(other) if other.hand == note.hand && other.start < note.start => Some(other),
        _ => None,
    });
    before.max_by_key(|other| other.start)
}

/// Whether the note of `track` at the place `at` is a dotted one, by the note of
/// its hand before it.
fn is_dotted(track: &Track, at: usize) -> bool {
    let Some(Event::Note(note)) = track.events.get(at) else {
        return false;
    };
    note_before(track, at).is_some_and(|other| {
        let times = note.length.0 as f64 / other.length.0 as f64;
        [1.5, 3.0, 6.0]
            .iter()
            .any(|dotted| (times / dotted - 1.0).abs() < 0.1)
    })
}

/// Whether `ornament` leans on the note for a part of its length.
fn is_leaned(ornament: Ornament) -> bool {
    matches!(
        ornament,
        Ornament::LeanAbove | Ornament::LeanBelow | Ornament::PortDeVoix
    )
}

/// Whether `ornament` is one that parts notes without the tongue.
fn is_irish(ornament: Ornament) -> bool {
    matches!(ornament, Ornament::Cut | Ornament::Strike | Ornament::Roll)
}

/// Whether the note of `track` at the place `at` starts anew by itself right
/// after another of its hand, on an instrument that slurs notes under `limit`.
fn is_tongued(track: &Track, at: usize, limit: Micros) -> bool {
    let Some(Event::Note(note)) = track.events.get(at) else {
        return false;
    };
    let mut before = track.events.iter().filter_map(|event| match event {
        Event::Note(other) if other.hand == note.hand && other.start < note.start => Some(other),
        _ => None,
    });
    let ends = |other: &TrackNote| other.start.0.saturating_add(other.length.0);
    note.join == Join::Auto
        && note.length >= limit
        && before.any(|other| {
            (ends(other) - note.start.0).abs() < CHORD_SPREAD.0
                && (other.length >= limit || key_of(other.pitch) == key_of(note.pitch))
        })
}

/// The notes of `ornament` on a note `length` long, `dotted` or not; none where
/// it is too short.
fn parts(ornament: Ornament, length: Micros, dotted: bool, speed: Speed) -> Option<Vec<Part>> {
    let lasts = length.0;
    let lean = |step| {
        // Romberg leans for half of any note, or a dotted one would come too late.
        let two_thirds = dotted && !speed.fingered;
        let length = Micros(if two_thirds { lasts / 3 * 2 } else { lasts / 2 });
        (length.0 >= speed.grace).then(|| {
            vec![Part {
                step,
                length,
                db: 0.0,
            }]
        })
    };
    match ornament {
        Ornament::Shake => return shaded(SHAKES, length, speed),
        Ornament::ShortShake => return shaded(SHORT_SHAKE, length, speed),
        Ornament::StrikeUp => return shaded(STRIKE_UP, length, speed),
        Ornament::ClosedTrill => return closed_trill(length, speed),
        Ornament::Mordent if speed.plucked => return shaded(MORDENT, length, speed),
        Ornament::LeanAbove => return hold(lean(Step::Above)?, length, LEANED_DB),
        Ornament::LeanBelow => return hold(lean(Step::Below)?, length, LEANED_DB),
        Ornament::PortDeVoix => return port_de_voix(length, speed),
        _ => {}
    }
    let long = |times: i64, unit: i64| lasts >= unit.saturating_mul(times);
    // As long as leaves the note its share, between the least and the most.
    let share = |least: i64, times: i64| least.max(speed.most.min(lasts / times));
    // An organist's cut stays short.
    let short = |times| {
        if speed.plucked {
            share(speed.grace, times)
        } else {
            speed.grace
        }
    };
    let (grace, shake) = match ornament {
        Ornament::Roll if long(9, speed.grace) => (short(9), speed.shake),
        Ornament::Roll if long(6, speed.grace) => (short(6), speed.shake),
        Ornament::Trill | Ornament::Turn if long(5, speed.shake) => {
            (speed.grace, share(speed.shake, 5))
        }
        _ => (short(3), share(speed.shake, 3)),
    };
    let part = |step, length, soft| Part {
        step,
        length: Micros(length),
        db: if soft { speed.added } else { 0.0 },
    };
    let mut parts = match ornament {
        Ornament::Trill if long(5, shake) => {
            let shakes = (lasts / 2 / (2 * shake)).clamp(2, MOST_SHAKES);
            let mut parts = Vec::new();
            for i in 0..shakes {
                // On the cello the first is leaned on a little.
                let leaned = i == 0 && speed.fingered;
                let length = if leaned { shake * 3 / 2 } else { shake };
                parts.push(part(Step::Above, length, i > 0));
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

/// How long after its pluck a guitar's string still sounds enough for another slur.
/// By judgement, as [`PULLED_DB`].
const SOUNDS_ON: i64 = 300_000;

/// The most slurs after which a note that is held is not plucked anew: after more the
/// tune would lose it.
const MOST_SLURS: usize = 2;

/// How much a note of an ornament is raised for each slur since its string was plucked, for
/// the first [`MOST_SLURS`], by whether a finger hammers it on or pulls it off: about what
/// the slur takes from it. Unraised, the tune drops out where an ornament ends.
const HAMMERED_DB: f64 = 4.0;
const PULLED_DB: f64 = 7.0;

/// How much more a note hammered on right after the pluck is raised where the ornament goes
/// on: the finger gives it no attack, and a trill whose middle note is hardly heard
/// stumbles. Of two versions of the last trill of Greensleeves, Lars heard the one with
/// this as the better (2027-01-01), if not for certain.
const PASSING_DB: f64 = 4.0;

/// Which of the `parts` of `ornament` a guitarist slurs to the one before, on its string.
fn slurred(parts: &[Part], ornament: Ornament) -> Vec<bool> {
    let mut since = 0;
    let mut slurs = 0;
    let mut slurred = Vec::with_capacity(parts.len());
    for (i, part) in parts.iter().enumerate() {
        let last = i + 1 == parts.len();
        // A roll is plucked on each of its short notes.
        let parted = ornament == Ornament::Roll && part.step != Step::Note;
        // In a trill it is the upper note that is plucked anew.
        let anew = since >= SOUNDS_ON && (last || part.step != Step::Note || i == 1);
        let slurs_on = i > 0 && !parted && !anew && !(last && slurs >= MOST_SLURS);
        (since, slurs) = if slurs_on { (since, slurs + 1) } else { (0, 0) };
        since += part.length.0;
        slurred.push(slurs_on);
    }
    slurred
}

/// How well a pitch class goes with what is `heard`: by its own time and, for
/// one the tune leaves out, by its fifths'.
fn fits(key: u8, heard: &[f64; 12]) -> f64 {
    let class = usize::from(key % 12);
    heard[class] + 0.01 * (heard[(class + 5) % 12] + heard[(class + 7) % 12])
}

/// What tells the notes above and below another.
enum Neighbours {
    /// The pitch classes of a scale, at least one.
    Scale([bool; 12]),
    /// How long each pitch class sounds in the track.
    Heard([f64; 12]),
}

impl Neighbours {
    /// The note above: the next of the scale, or as heard, a tone where
    /// neither suits better.
    fn above(&self, pitch: Pitch) -> Pitch {
        let key = key_of(pitch);
        match self {
            Neighbours::Scale(scale) => {
                let next = (key.saturating_add(1)..=127).find(|&key| belongs(key, scale));
                next.map_or(pitch, |key| moved(pitch, key))
            }
            Neighbours::Heard(_) if key > 125 => pitch,
            Neighbours::Heard(heard) => {
                let near = fits(key + 1, heard) > fits(key + 2, heard);
                moved(pitch, if near { key + 1 } else { key + 2 })
            }
        }
    }

    /// The scale they are of: as heard, by the notes above and below from `pitch` on,
    /// an octave up.
    fn scale(&self, pitch: Pitch) -> [bool; 12] {
        if let Neighbours::Scale(scale) = self {
            return *scale;
        }
        let mut scale = [false; 12];
        let mut pitch = pitch;
        for _ in 0..12 {
            let class = usize::from(key_of(pitch) % 12);
            if scale[class] {
                break;
            }
            scale[class] = true;
            pitch = self.above(pitch);
        }
        scale
    }

    /// The note below: the next of the scale, or as heard, a semitone where
    /// neither suits better.
    fn below(&self, pitch: Pitch) -> Pitch {
        let key = key_of(pitch);
        match self {
            Neighbours::Scale(scale) => {
                let next = (0..key).rev().find(|&key| belongs(key, scale));
                next.map_or(pitch, |key| moved(pitch, key))
            }
            Neighbours::Heard(_) if key < 2 => pitch,
            Neighbours::Heard(heard) => {
                let far = fits(key - 2, heard) > fits(key - 1, heard);
                moved(pitch, if far { key - 2 } else { key - 1 })
            }
        }
    }
}

fn belongs(key: u8, scale: &[bool; 12]) -> bool {
    scale[usize::from(key % 12)]
}

fn moved(pitch: Pitch, key: u8) -> Pitch {
    match pitch {
        Pitch::Key(_) => Pitch::Key(key),
        Pitch::Exact { cents, .. } => Pitch::Exact { key, cents },
    }
}

#[cfg(test)]
mod tests {
    use super::{play_ornaments as play_in, *};
    use crate::Session;
    use crate::instrument::{Harp, HarpKind, Harpsichord, Instrument, Piano};
    use crate::plan::track::NoteEnd;

    fn above(pitch: Pitch, heard: &[f64; 12]) -> Pitch {
        Neighbours::Heard(*heard).above(pitch)
    }

    fn below(pitch: Pitch, heard: &[f64; 12]) -> Pitch {
        Neighbours::Heard(*heard).below(pitch)
    }

    /// In no given scale.
    fn play_ornaments(track: Track, ornaments: &[(usize, Ornament)]) -> Track {
        play_in(track, ornaments, None)
    }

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
        // Held above, in turn, and the two notes that lead on.
        assert_eq!(
            on(2, Ornament::ClosedTrill, 420),
            [
                (65, 0, 70),
                (64, 70, 70),
                (65, 140, 70),
                (64, 210, 70),
                (62, 280, 70),
                (64, 350, 70)
            ]
        );
        assert_eq!(on(2, Ornament::ClosedTrill, 410), [(64, 0, 410)]);
        // Eight to the pulse.
        let slow = on(2, Ornament::ClosedTrill, 1500);
        let keys: Vec<u8> = slow.iter().map(|n| n.0).collect();
        assert_eq!(keys, [65, 64, 65, 64, 65, 64, 65, 64, 65, 64, 62, 64]);
        assert_eq!(slow[0].2, 468);
        assert!(slow[1..].iter().all(|n| n.2 == 93));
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

    /// From loud to soft and from slow to fast, slower on longer notes.
    #[test]
    fn shades_the_notes_of_a_shake() {
        let on = |instrument, ornament, ms: i64| {
            let track = melody(instrument, ms * 1000, &[(60, 1), (62, 1), (64, 1), (65, 1)]);
            let played = play_ornaments(track, &[(2, ornament)]);
            let mut notes: Vec<_> = played.events.iter().collect();
            notes.sort_by_key(|event| match event {
                Event::Note(note) => note.start,
                _ => panic!(),
            });
            let of = |event: &&Event| match event {
                Event::Note(n) => (key_of(n.pitch), n.length.0 / 1000, n.gain_db),
                _ => panic!(),
            };
            notes[2..notes.len() - 1].iter().map(of).collect::<Vec<_>>()
        };
        let long = on(harp(), Ornament::Shake, 900);
        assert_eq!(
            long,
            [
                (64, 115, 0.0),
                (65, 85, -2.0),
                (64, 70, -3.0),
                (65, 60, -4.5),
                (64, 570, -4.0)
            ]
        );
        assert_eq!(on(harp(), Ornament::Shake, 1800)[0].1, 172);
        assert_eq!(on(harp(), Ornament::Shake, 400).len(), 5);
        assert_eq!(on(harp(), Ornament::Shake, 390).len(), 1);
        assert_eq!(
            on(harp(), Ornament::ShortShake, 900),
            [(64, 90, 0.0), (65, 65, -2.5), (64, 745, -3.0)]
        );
        assert_eq!(
            on(harp(), Ornament::StrikeUp, 900),
            [
                (62, 95, 0.0),
                (64, 75, -1.5),
                (62, 60, -3.0),
                (64, 670, -2.0)
            ]
        );
        assert_eq!(
            on(harp(), Ornament::Mordent, 900),
            [(64, 90, 0.0), (62, 65, -2.5), (64, 745, -3.0)]
        );
        for (ornament, key) in [(Ornament::LeanAbove, 65), (Ornament::LeanBelow, 62)] {
            let leaned = [(key, 450, 0.0), (64, 450, -5.0)];
            assert_eq!(on(harp(), ornament, 900), leaned);
            assert_eq!(on(harp(), ornament, 85).len(), 1);
        }
    }

    /// The note held, then even notes of the scale that arrive beside the next note, over
    /// a rest too; another seed takes other ways.
    #[test]
    fn runs_into_the_next_note() {
        let c_major = [0, 2, 4, 5, 7, 9, 11];
        let scale = std::array::from_fn(|class| c_major.contains(&class));
        let run = |notes, parts| Ornament::Run { notes, parts };
        let on = |tune: &[(u8, i64)], sign, seed| {
            let track = melody(piano(), 500_000, tune).seed(seed);
            notes(&play_in(track, &[(0, sign)], Some(scale)))
        };
        let mut ways = std::collections::BTreeSet::new();
        for (next, rest) in [(60, 0), (62, 0), (65, 0), (72, 0), (55, 1)] {
            for seed in 0..20 {
                let tune = [(60, 4 - rest), (0, rest), (next, 4)];
                let tune = tune.into_iter().filter(|note| note.1 > 0);
                let played = on(&tune.collect::<Vec<_>>(), run(4, 8), seed);
                let times: Vec<_> = played.iter().map(|n| (n.1, n.2)).collect();
                let run = [(1000, 250), (1250, 250), (1500, 250), (1750, 250)];
                assert_eq!(times[0], (0, 1000));
                assert_eq!(times[1..5], run);
                assert_eq!((played.len(), played[5].0), (6, next));
                let keys: Vec<u8> = played.iter().map(|n| n.0).collect();
                assert!(keys.iter().all(|key| scale[usize::from(key % 12)]));
                assert!(keys[4].abs_diff(next) <= 5, "{keys:?}");
                ways.insert(keys);
            }
        }
        assert!(ways.len() > 10, "{}", ways.len());
        // Nothing to lead to, no time for it, or no run.
        let written = [(60, 0, 2000)];
        assert_eq!(on(&[(60, 4)], run(4, 8), 0), written);
        for sign in [run(4, 30), run(4, 4), run(0, 4), run(1, 0), run(255, 255)] {
            assert_eq!(on(&[(60, 4), (62, 4)], sign, 0)[0], written[0]);
        }
    }

    /// The cello's closing trill gathers pace and fits only a long note; and it leans
    /// for half of a dotted note too.
    #[test]
    fn trills_slowly_on_the_cello() {
        let on = |ms: i64, ornament| {
            let cello = Instrument::Cello(crate::Cello::default());
            let track = melody(cello, 1_000, &[(62, 300), (64, ms), (62, 900)]);
            let scale = [0, 2, 4, 5, 7, 9, 11];
            let scale = core::array::from_fn(|class| scale.contains(&class));
            let mut played = notes(&play_in(track, &[(1, ornament)], Some(scale)));
            played.pop();
            played.remove(0);
            played.iter().map(|n| (n.0, n.2)).collect::<Vec<_>>()
        };
        let closed = [
            (65, 237),
            (64, 119),
            (65, 102),
            (64, 85),
            (65, 85),
            (64, 85),
            (62, 93),
            (64, 93),
        ];
        assert_eq!(on(900, Ornament::ClosedTrill), closed);
        assert_eq!(on(880, Ornament::ClosedTrill), [(64, 880)]);
        for ms in (890..3_000).step_by(35) {
            let trill = on(ms, Ornament::ClosedTrill);
            assert!((4 * trill[0].1 - ms).abs() < 4 * 171 + 8, "{ms} {trill:?}");
            assert!(4 * trill[0].1 >= ms - 8, "{ms} {trill:?}");
            assert!(trill.len() % 2 == 0);
            assert_eq!(trill[trill.len() - 2].0, 62);
        }
        assert_eq!(
            on(450, Ornament::Trill),
            [(65, 127), (64, 85), (65, 85), (64, 152)]
        );
        assert_eq!(on(450, Ornament::LeanAbove), [(65, 225), (64, 225)]);
    }

    /// Slower on the organ, whose pipes take time to speak, where there is room.
    #[test]
    fn lets_an_organ_speak() {
        let organ = || Instrument::Organ(crate::Organ::default());
        let first = |instrument, length, ornament| {
            let track = melody(instrument, 1_000, &[(72, length), (74, length)]);
            let played = notes(&play_in(track, &[(0, ornament)], None));
            played.iter().map(|n| n.2).min().unwrap()
        };
        for ornament in [Ornament::Mordent, Ornament::Turn, Ornament::Trill] {
            assert_eq!(first(piano(), 900, ornament), 70);
            assert_eq!(first(organ(), 900, ornament), 125);
            assert_eq!(
                first(organ(), 350, ornament),
                if ornament == Ornament::Mordent {
                    116
                } else {
                    70
                }
            );
        }
        assert_eq!(first(organ(), 900, Ornament::ClosedTrill), 125);
        assert_eq!(first(organ(), 900, Ornament::Cut), 45);
    }

    /// Every note is as loud on a harpsichord, accented as the note written, and each but
    /// the last held for its length on a weak beat too; its trills stay quick.
    #[test]
    fn plays_a_harpsichords_ornaments_evenly() {
        let harpsichord = || Instrument::Harpsichord(Harpsichord::default());
        for ornament in [
            Ornament::Trill,
            Ornament::ClosedTrill,
            Ornament::ShortShake,
            Ornament::LeanAbove,
            Ornament::PortDeVoix,
        ] {
            let mut track = melody(harpsichord(), 900_000, &[(60, 1), (62, 1)]);
            let Event::Note(note) = &mut track.events[1] else {
                panic!("not a note")
            };
            note.weight = Some(0.3);
            let played = play_ornaments(track, &[(1, ornament)]);
            let mut notes: Vec<_> = played.events[1..].iter().collect();
            notes.rotate_left(1);
            let of = |event: &&Event| match event {
                Event::Note(note) => {
                    assert_eq!(note.loud_as, Some(0.3));
                    (note.gain_db, note.weight)
                }
                _ => panic!("not a note"),
            };
            let (last, others) = notes.split_last().unwrap();
            assert_eq!(of(last), (0.0, Some(0.3)));
            assert!(others.iter().all(|note| of(note) == (0.0, Some(0.5))));
        }
        let quickest = |ornament| {
            let track = melody(harpsichord(), 1_800_000, &[(60, 1), (62, 1)]);
            let played = notes(&play_ornaments(track, &[(1, ornament)]));
            played.iter().map(|n| n.2).min()
        };
        assert_eq!(quickest(Ornament::ClosedTrill), Some(70));
        assert_eq!(quickest(Ornament::ShortShake), Some(52));
    }

    /// Leaned on from below for half the note, at most half a second, then a mordent, and
    /// the note held twice as long as each of that.
    #[test]
    fn bites_after_leaning_from_below() {
        let on = |first: i64, ms: i64| {
            let track = Track::new(
                Instrument::Harpsichord(Harpsichord::default()),
                Style::Melody,
                [(59, 0, first), (60, first, ms)]
                    .map(|(key, start, length)| {
                        let (start, length) = (Micros(start * 1000), Micros(length * 1000));
                        Event::Note(TrackNote::new(Pitch::Key(key), start, length))
                    })
                    .into(),
            );
            let scale = std::array::from_fn(|class| [0, 2, 4, 5, 7, 9, 11].contains(&class));
            let played = play_in(track, &[(1, Ornament::PortDeVoix)], Some(scale));
            let mut played = notes(&played).split_off(1);
            played.iter_mut().for_each(|note| note.1 -= first);
            played
        };
        let bitten = [(59, 0, 500), (60, 500, 70), (59, 570, 70), (60, 640, 360)];
        assert_eq!(on(500, 1000), bitten);
        let long = [(59, 0, 500), (60, 500, 70), (59, 570, 70), (60, 640, 1160)];
        assert_eq!(on(300, 1800), long);
        assert_eq!(on(400, 600)[0], (59, 0, 300));
        assert_eq!(on(500, 559), [(60, 0, 559)]);
    }

    /// The note before, though the scale has another there.
    #[test]
    fn leans_from_the_note_before() {
        let a_minor = std::array::from_fn(|class| [0, 2, 4, 5, 7, 9, 11].contains(&class));
        for (before, ornament, leaned) in [
            (68, Ornament::PortDeVoix, 68),
            (68, Ornament::LeanBelow, 68),
            (70, Ornament::LeanAbove, 70),
            (64, Ornament::PortDeVoix, 67),
            (68, Ornament::LeanAbove, 71),
        ] {
            let track = melody(
                Instrument::Harpsichord(Harpsichord::default()),
                600_000,
                &[(before, 1), (69, 2)],
            );
            let played = play_in(track, &[(1, ornament)], Some(a_minor));
            let mut played = notes(&played).split_off(1);
            played.sort_by_key(|note| note.1);
            assert_eq!(played[0].0, leaned, "{ornament:?} after {before}");
            assert!(played.iter().all(|note| [69, leaned].contains(&note.0)));
        }
    }

    /// Over the notes that sound with it, and with the leading note where that does.
    #[test]
    fn runs_with_the_notes_that_sound() {
        let a_minor = [0, 2, 4, 5, 7, 9, 11];
        let scale = std::array::from_fn(|class| a_minor.contains(&class));
        for seed in 0..50 {
            let mut track = melody(piano(), 500_000, &[(71, 4), (69, 4)]).seed(seed);
            track.style = Style::Harmony(Lead::Highest);
            for key in [52, 68] {
                let low = TrackNote::new(Pitch::Key(key), Micros(0), Micros(2_000_000));
                track.events.push(Event::Note(low.hand(crate::Hand::Lower)));
            }
            let sign = Ornament::Run { notes: 6, parts: 8 };
            let played = notes(&play_in(track, &[(0, sign)], Some(scale)));
            let run = played.iter().filter(|n| n.1 > 0 && n.1 < 2000);
            assert!(run.clone().count() == 6);
            assert!(run.clone().all(|n| n.0 > 68 && n.0 % 12 != 7), "{played:?}");
        }
    }

    /// Two thirds of a dotted note, by the note written before it, though that
    /// has an ornament too.
    #[test]
    fn leans_longer_on_a_dotted_note() {
        for (beats, leaned) in [(1, 150), (2, 300), (3, 600), (4, 600), (6, 1200)] {
            let track = melody(harp(), 300_000, &[(62, 1), (60, beats)]);
            let signs = [(0, Ornament::ShortShake), (1, Ornament::LeanAbove)];
            let played = play_ornaments(track, &signs);
            let start = |note: &TrackNote| note.pitch == Pitch::Key(60) && note.start.0 >= 300_000;
            let held = played.events.iter().find_map(|event| match event {
                Event::Note(note) if start(note) => Some(note),
                _ => None,
            });
            let held = held.unwrap();
            assert_eq!((held.start.0 / 1000 - 300, held.gain_db), (leaned, -5.0));
        }
    }

    /// Notes with the note, where the instrument plays several.
    #[test]
    fn plays_notes_under_the_note() {
        let track = melody(harp(), 900_000, &[(60, 1), (62, 1)]);
        let on = |track: &Track, ornament| play_ornaments(track.clone(), &[(1, ornament)]);
        let second = on(&track, Ornament::SecondVoice(3));
        assert_eq!(second.style, Style::Harmony(Lead::Equal));
        assert_eq!(
            notes(&second),
            [(60, 0, 900), (62, 900, 900), (59, 900, 900)]
        );
        let rolled = on(&track, Ornament::RolledChord([3, 7, 0]));
        let low = [(55, 856, 944), (59, 878, 922), (62, 900, 900)];
        assert_eq!(notes(&rolled)[1..], low);
        // The first note of a track waits for its chord.
        let first = play_ornaments(track.clone(), &[(0, Ornament::RolledChord([3, 7, 0]))]);
        let low = [(53, 0, 900), (57, 22, 878), (60, 44, 856)];
        assert_eq!(notes(&first)[..3], low);
        let falling = on(&track, Ornament::FallingChord([7, 3, 12]));
        let down = [
            (62, 900, 900),
            (59, 945, 855),
            (55, 990, 810),
            (50, 1035, 765),
        ];
        assert_eq!(notes(&falling)[1..], down);
        let session = Session::new(48_000).unwrap();
        for played in [&second, &rolled, &falling] {
            // The tune as loud as without.
            let plan = session.plan(played).unwrap();
            let struck = plan.placements().iter().filter(|p| !p.release);
            let loudest = struck.map(|p| p.gain * p.level);
            assert_eq!(loudest.fold(0.0, f64::max), 1.0);
        }
        // Under a lead the planner has its own levels: the same come out.
        for (ornament, count) in [
            (Ornament::SecondVoice(3), 1),
            (Ornament::RolledChord([3, 7, 12]), 3),
        ] {
            let gains = |style: Style| {
                let mut track = track.clone();
                track.style = style;
                let plan = session.plan(&on(&track, ornament)).unwrap();
                let struck = plan.placements().iter().filter(|p| !p.release);
                let mut gains: Vec<f64> = struck.map(|p| p.gain * p.level).collect();
                gains.sort_by(f64::total_cmp);
                gains
            };
            let given = Lead::Given(vec![
                (Micros(0), Pitch::Key(60)),
                (Micros(900_000), Pitch::Key(62)),
            ]);
            for lead in [Lead::Highest, given] {
                let (led, equal) = (gains(Style::Harmony(lead)), gains(Style::Melody));
                assert_eq!(led.len(), 2 + count);
                let near = |(a, b): (&f64, &f64)| (a - b).abs() < 1e-9;
                assert!(led.iter().zip(&equal).all(near), "{led:?} {equal:?}");
            }
        }
        // One note at a time, no note under it, none below key 0, too short.
        let mut flute = track.clone();
        flute.instrument = Instrument::Flute(crate::Flute::default());
        assert_eq!(on(&flute, Ornament::SecondVoice(3)), flute);
        let short = melody(harp(), 60_000, &[(60, 1), (62, 1)]);
        assert_eq!(on(&short, Ornament::FallingChord([3, 7, 12])), short);
        for ornament in [
            Ornament::SecondVoice(0),
            Ornament::SecondVoice(63),
            Ornament::RolledChord([0; 3]),
            Ornament::FallingChord([3, 63, 0]),
        ] {
            assert_eq!(on(&track, ornament), track);
        }
    }

    /// Another seed rolls them anew on the harp, each time in the time they have
    /// without, the note itself in time and as loud; other instruments play as before.
    #[test]
    fn rolls_a_harps_chords_by_seed() {
        for sign in [
            Ornament::RolledChord([3, 7, 12]),
            Ornament::FallingChord([3, 7, 12]),
        ] {
            let play = |instrument, seed| {
                let track = melody(instrument, 900_000, &[(60, 1), (62, 1)]).seed(seed);
                play_ornaments(track.variation(crate::Variation::PerSound), &[(1, sign)])
            };
            // Alone the variation gives seed 0 a roll of its own.
            let track = melody(harp(), 900_000, &[(60, 1), (62, 1)]);
            let plain = notes(&play_ornaments(track, &[(1, sign)]));
            let span = |notes: &[(u8, i64, i64)]| {
                let starts = notes[1..].iter().map(|note| note.1);
                (starts.clone().min(), starts.max())
            };
            let (first, last) = span(&plain);
            let mut rolls = Vec::new();
            for seed in 1..40 {
                let track = play(harp(), seed);
                let played = notes(&track);
                assert_eq!(played.len(), plain.len());
                let (from, to) = span(&played);
                assert!(from >= first && to <= last, "{sign:?} {seed}");
                let tune = track.events.iter().find_map(|event| match event {
                    Event::Note(note) if note.pitch == Pitch::Key(62) => Some(note),
                    _ => None,
                });
                let tune = tune.unwrap();
                assert_eq!((tune.start, tune.gain_db), (Micros(900_000), 0.0));
                let gap = |w: &[(u8, i64, i64)]| w[1].1 - w[0].1;
                let gaps: Vec<i64> = played[1..].windows(2).map(gap).collect();
                let falls = matches!(sign, Ornament::FallingChord(_));
                let within = if falls { 34..=60 } else { 5..=30 };
                assert!(gaps.iter().all(|gap| within.contains(gap)), "{gaps:?}");
                rolls.push(gaps);
            }
            rolls.sort();
            rolls.dedup();
            assert!(rolls.len() > 25, "{sign:?} {}", rolls.len());
            assert_eq!(notes(&play(piano(), 1)), notes(&play(piano(), 2)));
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

    /// On the harp the short notes are longer where there is room.
    #[test]
    fn plucks_the_short_notes_of_the_harp() {
        let session = Session::new(48_000).unwrap().__heard_at_once();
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
        // Each is let go as the next speaks.
        assert_eq!(held(harp(), 600, cut, release), [(0, 117), (100, 517)]);
        assert_eq!(held(harp(), 180, cut, release), [(0, 77), (60, 137)]);
        assert_eq!(held(harp(), 135, cut, release), [(0, 62), (45, 107)]);
        assert_eq!(held(piano(), 600, cut, release), [(0, 45), (45, 555)]);
        // 60 ms more, as every note that fades.
        assert_eq!(held(harp(), 600, cut, fade), [(0, 160), (100, 500)]);
        let trill = held(harp(), 1000, Ornament::Trill, release);
        assert_eq!(trill[..3], [(0, 117), (100, 117), (200, 117)]);
        // As loud as the note, elsewhere softer.
        for (instrument, softer) in [(harp(), 0.0), (piano(), 3.0)] {
            let track = melody(instrument, 600_000, &[(64, 1)]);
            let Event::Note(short) = play_ornaments(track, &[(0, cut)]).events.pop().unwrap()
            else {
                panic!("not a note");
            };
            assert_eq!(short.gain_db, -softer);
        }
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

    /// A wind tongues the first note of an ornament where it would the note
    /// written, and slurs the others to it.
    #[test]
    fn tongues_an_ornamented_note_once() {
        let session = Session::new(48_000).unwrap().__heard_at_once();
        for instrument in [
            Instrument::Flute(crate::Flute::default()),
            Instrument::Clarinet(crate::Clarinet::default()),
        ] {
            let harmony = |mut track: Track| {
                track.style = Style::Harmony(Lead::Highest);
                track
            };
            // Whether each note is tongued: it does not fade in.
            let starts = |track: Track| {
                let plan = session.plan(&track).unwrap();
                let struck = plan.placements().iter().filter(|p| !p.release);
                let mut starts: Vec<_> = struck.map(|p| (p.at, p.glides.is_empty())).collect();
                starts.sort_unstable();
                starts.into_iter().map(|(_, new)| new).collect::<Vec<_>>()
            };
            let on = |notes: &[(u8, i64)], ornament| {
                let track = melody(instrument.clone(), 100_000, notes);
                let track = play_ornaments(track, &[(1, ornament)]);
                let alone = starts(track.clone());
                assert_eq!(starts(harmony(track)), alone, "{ornament:?}");
                alone
            };
            let long = [(69, 6), (74, 6)];
            assert_eq!(on(&long, Ornament::Mordent), [true, true, false, false]);
            assert_eq!(on(&long, Ornament::ShortShake), [true, true, false, false]);
            assert_eq!(on(&long, Ornament::Trill)[..3], [true, true, false]);
            // Long notes slurred too.
            assert_eq!(on(&long, Ornament::LeanAbove), [true, true, false]);
            // Parted by the cut alone, as in Irish music.
            assert_eq!(on(&long, Ornament::Cut), [true, false, false]);
            // The note after is tongued as after the note written, however short
            // the last note of the ornament.
            let on_first = |ornament, ms: i64| {
                let track = melody(instrument.clone(), ms * 1000, &[(69, 1), (74, 1)]);
                let track = play_ornaments(track, &[(0, ornament)]);
                let alone = starts(track.clone());
                assert_eq!(starts(harmony(track)), alone, "{ornament:?}");
                alone.last().copied()
            };
            assert_eq!(on_first(Ornament::Mordent, 220), Some(true));
            assert_eq!(on_first(Ornament::ClosedTrill, 600), Some(true));
            assert_eq!(on_first(Ornament::Cut, 160), Some(false));
            // Slurred as written.
            let short = [(69, 1), (74, 6)];
            assert_eq!(on(&short, Ornament::Mordent), [true, false, false, false]);
            let repeated = [(74, 1), (74, 6)];
            assert_eq!(on(&repeated, Ornament::Trill)[..3], [true, true, false]);
        }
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

    /// The notes above and below are the next of the scale given, whatever is
    /// heard, over a gap too; a scale of no notes is none.
    #[test]
    fn plays_in_the_scale_given() {
        let scale: Vec<_> = [60, 62, 64, 65, 67, 69, 71, 72].map(|key| (key, 1)).into();
        let track = melody(piano(), 400_000, &scale);
        let classes = |classes: &[usize]| {
            let mut scale = [false; 12];
            classes.iter().for_each(|&class| scale[class] = true);
            Some(scale)
        };
        let turn = |at: usize, scale| {
            let played = play_in(track.clone(), &[(at, Ornament::Turn)], scale);
            let from = 400 * at as i64;
            let within = notes(&played)
                .into_iter()
                .filter(|n| (from..from + 400).contains(&n.1));
            within.map(|n| n.0).collect::<Vec<_>>()
        };
        assert_eq!(turn(4, None), [69, 67, 65, 67]);
        assert_eq!(turn(4, Some([false; 12])), turn(4, None));
        // G in C minor, and of the pentatonic scale D E G A B.
        assert_eq!(turn(4, classes(&[0, 2, 3, 5, 7, 8, 10])), [68, 67, 65, 67]);
        assert_eq!(turn(4, classes(&[2, 4, 7, 9, 11])), [69, 67, 64, 67]);
        // F sharp's own neighbours, itself not of the scale.
        assert_eq!(turn(3, classes(&[4, 6])), [66, 65, 64, 65]);
        // At the ends of the keys there is none beyond.
        let ends = melody(piano(), 400_000, &[(0, 1), (127, 1), (1, 1)]);
        for at in 0..2 {
            let played = play_in(ends.clone(), &[(at, Ornament::Turn)], classes(&[7]));
            assert!(notes(&played).iter().all(|n| n.0 <= 127));
        }
        // A cut after its very note above takes the next of the scale.
        let falling = melody(piano(), 400_000, &[(69, 1), (67, 1)]);
        let played = play_in(falling, &[(1, Ornament::Cut)], classes(&[0, 7, 9]));
        assert!(notes(&played).iter().any(|n| n.0 == 72));
    }

    /// It is played exactly where it fits.
    #[test]
    fn tells_where_an_ornament_fits() {
        let mut tracks = Vec::new();
        for instrument in [piano(), harp()] {
            let lengths = [(60, 1), (62, 2), (64, 3), (65, 5), (67, 8), (69, 12)];
            let track = melody(instrument, 45_000, &lengths);
            let mut slow = track.clone();
            slow.style = Style::Harmony(Lead::Highest);
            slow.tempo_factor = 0.3;
            let mut single = track.clone();
            single.style = Style::Single;
            let mut early = track.clone();
            if let Event::Note(note) = &mut early.events[5] {
                note.start = Micros(-1);
            }
            tracks.extend([track, slow, single, early]);
        }
        let mut fitting = 0;
        for track in tracks {
            for ornament in [
                Ornament::Trill,
                Ornament::Mordent,
                Ornament::Turn,
                Ornament::Cut,
                Ornament::Strike,
                Ornament::Roll,
                Ornament::PortDeVoix,
            ] {
                for at in 0..=track.events.len() {
                    let played = play_ornaments(track.clone(), &[(at, ornament)]);
                    let fits = fits_ornament(&track, at, ornament);
                    assert_eq!(fits, played != track, "{ornament:?} {at}");
                    fitting += usize::from(fits);
                }
            }
        }
        assert!(fitting > 30);
    }
}
