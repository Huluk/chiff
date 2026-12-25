//! Expression a player adds unasked, from the notes of a track alone: how
//! loud each is and, where the instrument has an emphasis, how strongly it
//! is played.
//!
//! The rules are of the kind of the KTH rules for musical performance
//! (Friberg, Bresin and Sundberg 2006: phrase arches, high notes louder),
//! phrases found by the boundary strengths of Cambouropoulos (2001). The
//! amounts are set by judgement, [`Manner`] by instrument; the voice's after
//! the singers of the Choral Singing Dataset, version 3, and of Cantoría
//! (`CREDITS.md`), about as theirs at a strength of 0.5. Long notes are not
//! louder and a phrase played again is no echo: pianists do neither as a rule.
//! No note is moved: that is `rubato.rs`, apart.

use std::collections::BTreeSet;

use crate::instrument::{Capability, InstrumentKind};
use crate::math;
use crate::plan::accent;
use crate::plan::harmony::{CHORD_SPREAD, PHRASE_GAP};
use crate::plan::rules::{as_timed, key_of, sound_seed};
use crate::plan::track::{Event, Hand, Lead, Pitch, Style, Track};
use crate::random::Random;
use crate::sound::MAX_BOOST_DB;
use crate::time::Micros;

/// Phrases longer than this are split at their strongest boundary, and into
/// parts that last at most this.
const LONGEST_PHRASE: Micros = Micros(9_000_000);
const LONGEST_PART: Micros = Micros(4_500_000);

/// The least notes of a phrase split off, and of one that has an arch.
const PHRASE_NOTES: usize = 4;

/// What players of an instrument do more or less of than others.
#[derive(Clone, Copy)]
struct Manner {
    /// The share of [`HIGH_DB`] and the other boosts of high notes.
    high: f64,
    /// The level of a phrase's start, peak and end, in dB, as the other
    /// amounts at a strength of 1.
    arch: (f64, f64, f64),
    /// The same of its parts, on top.
    part_arch: (f64, f64, f64),
}

impl Manner {
    const PIANIST: Manner = Manner {
        high: 1.0,
        arch: (-1.0, 0.5, -1.5),
        part_arch: (-2.5, 1.0, -2.0),
    };

    /// A phrase starts as loud as it goes on and falls away at its end.
    const LEVEL: Manner = Manner {
        high: 0.0,
        arch: (0.0, 0.0, -1.0),
        part_arch: (0.0, 0.0, -2.0),
    };

    fn of(kind: InstrumentKind) -> Manner {
        match kind {
            InstrumentKind::Voice => Manner {
                high: 5.0,
                arch: (0.0, 0.0, -2.0),
                part_arch: (0.0, 0.0, 0.0),
            },
            InstrumentKind::Flute => Manner {
                high: 0.5,
                ..Manner::LEVEL
            },
            InstrumentKind::Clarinet => Manner {
                high: 0.3,
                ..Manner::LEVEL
            },
            InstrumentKind::Guitar | InstrumentKind::Harp => Manner::LEVEL,
            _ => Manner::PIANIST,
        }
    }
}

/// Where in a phrase its peak lies, as a share of its time: at its highest
/// note, held to this.
const PEAK_AT: (f64, f64) = (0.4, 0.75);

/// The boost of a melody note an octave above the notes around it, in dB, and
/// the most a note is raised or lowered so.
const HIGH_DB: f64 = 4.0;
const MOST_HIGH_DB: f64 = 3.0;

/// How far a note is raised or lowered at random at most, in dB.
const CHANCE_DB: f64 = 1.0;

/// The level of the lower hand under a melody, besides the levels the
/// planner gives its chords, in dB.
const LOWER_HAND_DB: f64 = -4.5;

/// The boost of a note of the lower hand an octave above those within
/// [`LOWER_AROUND`] of it, in dB, and the most one is raised or lowered so.
const LOWER_HIGH_DB: f64 = 2.5;
const MOST_LOWER_HIGH_DB: f64 = 2.5;
const LOWER_AROUND: Micros = Micros(2_000_000);

/// The other notes swell with the melody within this of them.
const MELODY_AROUND: Micros = Micros(1_500_000);

/// The share of the planner's accents by metric weight taken back, as
/// pianists play a downbeat hardly louder.
const ACCENTS_TAKEN_BACK: f64 = 0.85;

/// The steps in which a note's emphasis is chosen, so that a piece needs
/// few clips: at most nine to a key and seed.
const EMPHASIS_STEP: f64 = 0.25;

/// How much softer than 0 dB a note of emphasis -1 is, and how much louder
/// one of 1, in dB.
const SOFTEST_DB: f64 = 9.5;
const LOUDEST_DB: f64 = 6.0;

/// A note of a melody line: when it starts and is let go, and its key.
#[derive(Clone, Copy)]
pub(super) struct LineNote {
    pub(super) start: Micros,
    pub(super) end: Micros,
    key: u8,
}

/// What a note is to the music around it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    /// Of the melody.
    Melody,
    /// Of a chord under the melody, in the same hand.
    Chord,
    /// Of the lower hand.
    Lower,
}

/// How a melody line is phrased.
pub(super) struct Phrasing {
    /// The share of the rules' amounts, 0 to 1.
    strength: f64,
    manner: Manner,
    pub(super) line: Vec<LineNote>,
    /// The mean key of the line.
    mean_key: f64,
    pub(super) phrases: Vec<Phrase>,
    /// The phrases split further.
    parts: Vec<Phrase>,
    /// The boost in dB of each note of the line for its pitch.
    highs: Around,
    /// The keys of the lower hand.
    lower: Around,
}

/// Values at times, for their mean around one.
struct Around {
    times: Vec<Micros>,
    /// The sums of the values before each and of all.
    sums: Vec<f64>,
}

impl Around {
    fn of(mut values: Vec<(Micros, f64)>) -> Around {
        values.sort_by_key(|(at, _)| *at);
        let mut sums = vec![0.0];
        for (_, value) in &values {
            sums.push(sums[sums.len() - 1] + value);
        }
        Around {
            times: values.into_iter().map(|(at, _)| at).collect(),
            sums,
        }
    }

    /// The mean of the values within `by` of `at`; none if there are none.
    fn mean(&self, at: Micros, by: Micros) -> Option<f64> {
        let from = self
            .times
            .partition_point(|t| t.0 < at.0.saturating_sub(by.0));
        let to = self
            .times
            .partition_point(|t| t.0 <= at.0.saturating_add(by.0));
        (from < to).then(|| (self.sums[to] - self.sums[from]) / (to - from) as f64)
    }
}

pub(super) struct Phrase {
    /// Its first note and the one past its last, in the line.
    pub(super) from: usize,
    pub(super) to: usize,
    /// Where it peaks, as a share of the time from its first note's start
    /// to its last's; none of a phrase too short for an arch.
    peak: Option<f64>,
    mean_key: f64,
}

impl Phrasing {
    /// Of `line`, one note after another in the order they start, over the
    /// keys of the `lower` hand; a rest of `gap` ends a phrase.
    fn of(
        line: Vec<LineNote>,
        lower: Vec<(Micros, f64)>,
        gap: Micros,
        strength: f64,
        manner: Manner,
    ) -> Phrasing {
        let (mut phrases, mut parts) = (Vec::new(), Vec::new());
        let mut from = 0;
        for i in 1..=line.len() {
            if i == line.len() || line[i].start.0 - line[i - 1].end.0 >= gap.0 {
                split(&line, from, i, LONGEST_PHRASE, &mut phrases);
                from = i;
            }
        }
        for &(from, to) in &phrases {
            split(&line, from, to, LONGEST_PART, &mut parts);
        }
        let shaped = |bounds: Vec<(usize, usize)>| {
            let phrases = bounds.iter().map(|&(from, to)| phrase(&line, from, to));
            phrases.collect()
        };
        let mut phrasing = Phrasing {
            strength,
            manner,
            mean_key: mean_key(&line),
            phrases: shaped(phrases),
            parts: shaped(parts),
            highs: Around::of(Vec::new()),
            lower: Around::of(lower),
            line,
        };
        let highs = phrasing.line.iter();
        let highs = highs.map(|n| (n.start, phrasing.high_db(n.start, n.key)));
        phrasing.highs = Around::of(highs.collect());
        phrasing
    }

    /// The boost of a melody note on `key` from `start` for its pitch.
    fn high_db(&self, start: Micros, key: u8) -> f64 {
        let Some(around) = self.at(&self.parts, start) else {
            return 0.0;
        };
        let mean = (self.mean_key + around.mean_key) / 2.0;
        let high = HIGH_DB * (f64::from(key) - mean) / 12.0;
        self.manner.high * high.clamp(-MOST_HIGH_DB, MOST_HIGH_DB)
    }

    /// The change of level in dB of a note of `part` from `start`, on
    /// `key` where it is of the melody, by `chance`, any number.
    fn level_db(&self, start: Micros, key: u8, part: Part, chance: u64) -> f64 {
        let mut db = CHANCE_DB * (2.0 * Random::new(chance as i64).next_double() - 1.0);
        if let Some(phrase) = self.at(&self.phrases, start) {
            db += phrase.arch_db(&self.line, start, self.manner.arch);
        }
        if let Some(around) = self.at(&self.parts, start) {
            db += around.arch_db(&self.line, start, self.manner.part_arch);
        }
        db += match part {
            Part::Melody => self.high_db(start, key),
            _ => self.highs.mean(start, MELODY_AROUND).unwrap_or(0.0),
        };
        if part == Part::Lower {
            let mean = self.lower.mean(start, LOWER_AROUND);
            let high = mean.map_or(0.0, |mean| LOWER_HIGH_DB * (f64::from(key) - mean) / 12.0);
            let high = high.clamp(-MOST_LOWER_HIGH_DB, MOST_LOWER_HIGH_DB);
            db += LOWER_HAND_DB + self.manner.high * high;
        }
        self.strength * db
    }

    /// The last of `phrases` that starts at `start` or before, else the first.
    fn at<'a>(&self, phrases: &'a [Phrase], start: Micros) -> Option<&'a Phrase> {
        let after = phrases.partition_point(|p| self.line[p.from].start <= start);
        phrases.get(after.saturating_sub(1))
    }
}

impl Phrase {
    /// The level at `at` of an arch of the levels `start`, `top` and `end`:
    /// rising to the peak and falling to the end by parabolas.
    fn arch_db(&self, line: &[LineNote], at: Micros, (start, top, end): (f64, f64, f64)) -> f64 {
        let Some(peak) = self.peak else {
            return 0.0;
        };
        let x = share(line, self.from, self.to, at);
        let (low, away) = if x < peak {
            (start, (peak - x) / peak)
        } else {
            (end, (x - peak) / (1.0 - peak))
        };
        top - (top - low) * away * away
    }
}

/// How far `at` lies into the notes `from..to` of `line`, 0 at the first
/// one's start, 1 at the last one's.
fn share(line: &[LineNote], from: usize, to: usize, at: Micros) -> f64 {
    let (first, last) = (line[from].start.0, line[to - 1].start.0);
    if last <= first {
        return 0.0;
    }
    ((at.0 - first) as f64 / (last - first) as f64).clamp(0.0, 1.0)
}

/// The notes `from..to` of `line` as a phrase.
fn phrase(line: &[LineNote], from: usize, to: usize) -> Phrase {
    let notes = &line[from..to];
    let highest = notes
        .iter()
        .fold(notes[0], |top, &n| if n.key > top.key { n } else { top });
    Phrase {
        from,
        to,
        peak: (notes.len() >= PHRASE_NOTES)
            .then(|| share(line, from, to, highest.start).clamp(PEAK_AT.0, PEAK_AT.1)),
        mean_key: mean_key(notes),
    }
}

fn mean_key(notes: &[LineNote]) -> f64 {
    let keys: f64 = notes.iter().map(|n| f64::from(n.key)).sum();
    keys / notes.len().max(1) as f64
}

/// Adds to `bounds` the phrases of the notes `from..to` of `line`, split at
/// the strongest boundary as long as they last over `longest`, one near the
/// middle rather than one near an end.
fn split(
    line: &[LineNote],
    from: usize,
    to: usize,
    longest: Micros,
    bounds: &mut Vec<(usize, usize)>,
) {
    let mut open = vec![(from, to)];
    while let Some((from, to)) = open.pop() {
        let lasts = line[to - 1].end.0 - line[from].start.0;
        if lasts <= longest.0 || to - from < 2 * PHRASE_NOTES {
            bounds.push((from, to));
            continue;
        }
        let strengths = boundaries(&line[from..to]);
        let mut best = (0.0, from + (to - from) / 2);
        for at in from + PHRASE_NOTES..=to - PHRASE_NOTES {
            let x = share(line, from, to, line[at].start);
            let strength = strengths[at - from - 1] * x.min(1.0 - x);
            if strength > best.0 {
                best = (strength, at);
            }
        }
        // The later part first, so that the earlier is taken next.
        open.push((best.1, to));
        open.push((from, best.1));
    }
}

/// How strong a boundary lies between each of `notes` and the next, 0 to 1:
/// how much the step in pitch, the time between the starts and the rest
/// differ there from those before and after, each times its own size, at
/// weights of 1/4, 1/2 and 1/4 (Cambouropoulos 2001).
fn boundaries(notes: &[LineNote]) -> Vec<f64> {
    let profile = |of: &dyn Fn(&LineNote, &LineNote) -> f64| -> Vec<f64> {
        let x: Vec<f64> = notes.windows(2).map(|w| of(&w[0], &w[1])).collect();
        let change = |a: f64, b: f64| {
            if a + b > 0.0 {
                (a - b).abs() / (a + b)
            } else {
                0.0
            }
        };
        let strength: Vec<f64> = (0..x.len())
            .map(|i| {
                let before = if i > 0 { change(x[i - 1], x[i]) } else { 0.0 };
                let after = x.get(i + 1).map_or(0.0, |&next| change(x[i], next));
                x[i] * (before + after)
            })
            .collect();
        let most = strength.iter().fold(0.0f64, |a, &b| a.max(b));
        strength
            .iter()
            .map(|s| if most > 0.0 { s / most } else { 0.0 })
            .collect()
    };
    let pitch = profile(&|a, b| f64::from(a.key.abs_diff(b.key)));
    let time = profile(&|a, b| (b.start.0 - a.start.0) as f64);
    let rest = profile(&|a, b| (b.start.0 - a.end.0).max(0) as f64);
    (0..pitch.len())
        .map(|i| 0.25 * pitch[i] + 0.5 * time[i] + 0.25 * rest[i])
        .collect()
}

/// The emphasis of a note `db` louder than one at 0 dB on top of its `own`,
/// -1 to 1 in steps of [`EMPHASIS_STEP`].
fn emphasis(db: f64, own: f64) -> f64 {
    let most = if db < 0.0 { SOFTEST_DB } else { LOUDEST_DB };
    let sum = (db / most).clamp(-1.0, 1.0) + own;
    // Not -0.
    (sum.clamp(-1.0, 1.0) / EMPHASIS_STEP).round() * EMPHASIS_STEP + 0.0
}

/// `track` with an expression made up from its notes alone, as a player
/// adds one unasked: to call before [`crate::Session::plan`], its result a
/// track like any other, to look at or change. For a track without
/// dynamics; on one with them it comes on top.
///
/// `strength` is how much of it, from 0, the track as it is, to 1, plain to
/// hear. At a half, high notes stand out about as much as pianists have them on
/// a piano and singers in a voice. More than 1 counts as 1, less than 0 and
/// NaN as 0.
///
/// It changes two fields of the notes and chords of a [`Style::Melody`] or
/// a [`Style::Harmony`], and nothing else:
///
/// - `gain_db`: phrases, found from rests, long notes and leaps, and their
///   parts grow to a peak and fall away; the higher a note of the melody,
///   the louder it is; the lower hand swells with it and stays under it.
///   How much depends on the instrument: a singer's high notes are much
///   louder, a flutist's and a clarinettist's less so, a guitar's and a
///   harp's no louder, and the phrases of these five start level and only
///   fall away.
///   Of the planner's accents by weight little is left: pianists hardly
///   have them. By −18 to 16 dB, on top of the event's own gain, at most
///   48 dB in all.
/// - `emphasis`, only on an instrument that has one
///   ([`Capability::Emphasis`]): it follows that gain but for the
///   accents, on top of the event's own, in steps of 0.25.
///
/// The same track gives the same result; its [`Track::seed`] varies the
/// levels a little. Applied twice, it is added twice. Tracks of other
/// styles come back as they are, as do those of an organ or a harpsichord,
/// whose keys sound as loud however they are struck, and those with a start,
/// a length or a tempo factor the planner refuses; other fields it refuses
/// are left for it to refuse. The timing, for these two as well, is
/// [`crate::improvise_rubato`]'s. See `doc/planner.md`.
pub fn improvise_expression(track: Track, strength: f64) -> Track {
    if strength > 0.0 {
        express(&track, strength.min(1.0)).unwrap_or(track)
    } else {
        track
    }
}

/// What the rules read of a track: its sounds, one for each event, and how
/// its melody is phrased.
pub(super) struct Reading {
    sounds: Vec<Option<Sound>>,
    /// Whether a melody leads.
    lead: bool,
    melody: BTreeSet<(Micros, u8)>,
    pub(super) phrasing: Phrasing,
}

impl Reading {
    /// Of a melody or a harmony; none of another style or of times the
    /// planner refuses.
    pub(super) fn of(track: &Track, strength: f64) -> Option<Reading> {
        let (lead, timed): (bool, &dyn Fn(Micros) -> Micros) = match &track.style {
            Style::Melody => (true, &|own| own),
            Style::Harmony(lead) if track.tempo_factor.is_finite() && track.tempo_factor > 0.0 => {
                (*lead != Lead::None, &|own| {
                    as_timed(own, track.tempo_factor)
                })
            }
            _ => return None,
        };
        let sounds = track
            .events
            .iter()
            .map(sound)
            .collect::<Option<Vec<Option<Sound>>>>()?;
        let spread = match track.style {
            Style::Melody => Micros(0),
            _ => timed(CHORD_SPREAD),
        };
        let present: Vec<Sound> = sounds.iter().flatten().copied().collect();
        let line = top_line(&present, &track.style, spread);
        let melody: BTreeSet<(Micros, u8)> = line.iter().map(|n| (n.start, n.key)).collect();
        let lower = present
            .iter()
            .filter(|s| s.hand == Hand::Lower && !melody.contains(&(s.note.start, s.note.key)))
            .map(|s| (s.note.start, f64::from(s.note.key)))
            .collect();
        Some(Reading {
            sounds,
            lead,
            melody,
            phrasing: Phrasing::of(
                line,
                lower,
                timed(PHRASE_GAP),
                strength,
                Manner::of(track.instrument.kind()),
            ),
        })
    }
}

impl Reading {
    /// The start and the key of each note of the melody, if one leads.
    pub(super) fn led(self) -> Option<BTreeSet<(Micros, u8)>> {
        self.lead.then_some(self.melody)
    }
}

/// `track` with an expression, if it is one to have it.
fn express(track: &Track, strength: f64) -> Option<Track> {
    if matches!(
        track.instrument.kind(),
        InstrumentKind::Organ | InstrumentKind::Harpsichord
    ) {
        return None;
    }
    let emphasised = track.instrument.supports(Capability::Emphasis);
    let Reading {
        sounds,
        lead,
        melody,
        phrasing,
    } = Reading::of(track, strength)?;
    let kind = track.instrument.kind();
    // Of a voice the planner reads no weight.
    let accent = |weight: Option<f64>| match weight {
        Some(weight) if kind != InstrumentKind::Voice && (0.0..=1.0).contains(&weight) => {
            strength * ACCENTS_TAKEN_BACK * 20.0 / math::ln(10.0)
                * math::ln(accent::gain(kind, weight))
        }
        _ => 0.0,
    };
    let mut track = track.clone();
    for (event, sound) in track.events.iter_mut().zip(sounds) {
        let Some(Sound { note, hand }) = sound else {
            continue;
        };
        let part = match hand {
            _ if lead && melody.contains(&(note.start, note.key)) => Part::Melody,
            Hand::Lower if lead => Part::Lower,
            _ => Part::Chord,
        };
        let level = |pitches: &[Pitch]| {
            let chance = sound_seed(track.seed, note.start, pitches);
            phrasing.level_db(note.start, note.key, part, chance)
        };
        match event {
            Event::Note(played) => {
                let Some(db) = raised(played.gain_db, level(&[played.pitch])) else {
                    continue;
                };
                played.gain_db = (db - accent(played.weight)).min(MAX_BOOST_DB);
                if emphasised {
                    played.emphasis = emphasised_by(db, played.emphasis);
                }
            }
            Event::Chord(chord) => {
                let Some(db) = raised(chord.gain_db, level(&chord.pitches)) else {
                    continue;
                };
                chord.gain_db = (db - accent(chord.weight)).min(MAX_BOOST_DB);
                if emphasised {
                    if chord.emphasis.is_empty() {
                        chord.emphasis = vec![0.0; chord.pitches.len()];
                    }
                    for own in &mut chord.emphasis {
                        *own = emphasised_by(db, *own);
                    }
                }
            }
            Event::Hit(_) => {}
        }
    }
    Some(track)
}

/// `own` dB raised by `by`, at most to what the planner takes; none if it
/// refuses `own`.
fn raised(own: f64, by: f64) -> Option<f64> {
    (own.is_finite() && own <= MAX_BOOST_DB).then(|| (own + by).min(MAX_BOOST_DB))
}

/// [`emphasis`], but an `own` the planner refuses as it is.
fn emphasised_by(db: f64, own: f64) -> f64 {
    if (-1.0..=1.0).contains(&own) {
        emphasis(db, own)
    } else {
        own
    }
}

/// A note, or a chord as its highest, and the hand that plays it.
#[derive(Clone, Copy)]
struct Sound {
    note: LineNote,
    hand: Hand,
}

/// What of `event` can be of a melody line, if anything; none at all where
/// the planner refuses its times.
fn sound(event: &Event) -> Option<Option<Sound>> {
    let (start, length, key, hand) = match event {
        Event::Note(note) => (note.start, note.length, Some(key_of(note.pitch)), note.hand),
        Event::Chord(chord) => {
            let top = chord.pitches.iter().map(|&pitch| key_of(pitch)).max();
            (chord.start, chord.length, top, Hand::Upper)
        }
        Event::Hit(_) => return Some(None),
    };
    if start.0 < 0 || length.0 <= 0 {
        return None;
    }
    let end = Micros(start.0.saturating_add(length.0));
    Some(key.map(|key| Sound {
        note: LineNote { start, end, key },
        hand,
    }))
}

/// The line that shapes the phrases of `sounds` in `style`: of those
/// starting within `spread` one, the highest of the given line, else the
/// highest of the upper hand; of both hands where the upper plays none.
fn top_line(sounds: &[Sound], style: &Style, spread: Micros) -> Vec<LineNote> {
    let upper = sounds.iter().any(|s| s.hand == Hand::Upper);
    let given = |note: &LineNote| match style {
        Style::Harmony(Lead::Given(line)) => line.iter().any(|&(at, pitch)| {
            key_of(pitch) == note.key && at.0.abs_diff(note.start.0) <= spread.0.unsigned_abs()
        }),
        _ => false,
    };
    let mut candidates: Vec<(bool, LineNote)> = sounds
        .iter()
        .map(|s| (given(&s.note), *s))
        .filter(|&(given, s)| given || !upper || s.hand == Hand::Upper || *style == Style::Melody)
        .map(|(given, s)| (given, s.note))
        .collect();
    candidates.sort_by_key(|(_, note)| note.start);
    let mut line: Vec<(bool, LineNote)> = Vec::new();
    let mut from = Micros(0);
    for (given, note) in candidates {
        match line.last_mut() {
            Some(top) if note.start.0 - from.0 <= spread.0 => {
                if (given, note.key) > (top.0, top.1.key) {
                    *top = (given, note);
                }
            }
            _ => {
                from = note.start;
                line.push((given, note));
            }
        }
    }
    line.into_iter().map(|(_, note)| note).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::{
        Flute, Harp, Harpsichord, Instrument, Organ, Piano, Session, Singer, TrackChord, TrackNote,
        Voice,
    };

    const GAP: Micros = PHRASE_GAP;

    /// Notes one after another of `keys` (0: a rest) and lengths in beats
    /// of `beat` ms.
    fn line(beat: f64, notes: &[(u8, f64)]) -> Vec<LineNote> {
        let mut at = 0.0;
        let time = |beats: f64| Micros((beats * beat * 1000.0).round() as i64);
        let mut line = Vec::new();
        for &(key, beats) in notes {
            if key > 0 {
                line.push(LineNote {
                    start: time(at),
                    end: time(at + beats),
                    key,
                });
            }
            at += beats;
        }
        line
    }

    fn starts(phrasing: &Phrasing) -> Vec<usize> {
        phrasing.phrases.iter().map(|p| p.from).collect()
    }

    const ODE: [(u8, f64); 15] = [
        (64, 1.0),
        (64, 1.0),
        (65, 1.0),
        (67, 1.0),
        (67, 1.0),
        (65, 1.0),
        (64, 1.0),
        (62, 1.0),
        (60, 1.0),
        (60, 1.0),
        (62, 1.0),
        (64, 1.0),
        (64, 1.5),
        (62, 0.5),
        (62, 2.0),
    ];

    /// Ode to Joy, its first line four times: each line a phrase of three
    /// parts, though no rest parts them.
    #[test]
    fn finds_phrases_without_rests() {
        let notes = [ODE; 4].concat();
        let phrasing = Phrasing::of(line(476.0, &notes), Vec::new(), GAP, 1.0, Manner::PIANIST);
        assert_eq!(starts(&phrasing), [0, 15, 30, 45]);
        let parts: Vec<usize> = phrasing.parts.iter().map(|p| p.from).collect();
        assert_eq!(parts, (0..60).step_by(5).collect::<Vec<_>>());
        let first = |phrase: &Phrase| phrasing.parts.iter().any(|p| p.from == phrase.from);
        assert!(phrasing.phrases.iter().all(first));
    }

    #[test]
    fn ends_phrases_at_rests() {
        let notes = [
            (60, 1.0),
            (62, 1.0),
            (0, 0.5),
            (64, 1.0),
            (0, 0.4),
            (65, 1.0),
        ];
        let phrasing = Phrasing::of(line(500.0, &notes), Vec::new(), GAP, 1.0, Manner::PIANIST);
        assert_eq!(starts(&phrasing), [0, 2]);
        assert!(phrasing.phrases.iter().all(|p| p.peak.is_none()));
        let none = Phrasing::of(Vec::new(), Vec::new(), GAP, 1.0, Manner::PIANIST);
        let alone = none.level_db(Micros(0), 60, Part::Melody, 3);
        assert!(alone.abs() <= CHANCE_DB);
    }

    /// A phrase grows to its highest note and falls away, whatever chance
    /// adds; the lower hand follows it from below.
    #[test]
    fn shapes_a_phrase_as_an_arch() {
        let notes = [60, 62, 64, 67, 64, 62, 60].map(|key| (key, 1.0));
        let line = line(500.0, &notes);
        let phrasing = Phrasing::of(line.clone(), Vec::new(), GAP, 1.0, Manner::PIANIST);
        let level = |i: usize, part| phrasing.level_db(line[i].start, line[i].key, part, 9);
        let melody: Vec<f64> = (0..7).map(|i| level(i, Part::Melody)).collect();
        assert!(melody[..4].windows(2).all(|w| w[0] < w[1]), "{melody:?}");
        assert!(melody[3..].windows(2).all(|w| w[0] > w[1]), "{melody:?}");
        for i in 0..7 {
            assert!(level(i, Part::Lower) < level(i, Part::Chord));
        }
    }

    /// A phrase up to a high note and back on each instrument.
    #[test]
    fn follows_the_manner_of_the_instrument() {
        let keys = [60, 62, 64, 67, 72, 67, 64, 62, 60];
        let of = |kind| {
            let notes = keys.map(|key| (key, 1.0));
            let line = line(400.0, &notes);
            let manner = Manner::of(kind);
            let phrasing = Phrasing::of(line.clone(), Vec::new(), GAP, 1.0, manner);
            let level = |n: &LineNote| phrasing.level_db(n.start, n.key, Part::Melody, 9);
            let levels: Vec<f64> = line.iter().map(level).collect();
            (levels[4] - levels[0], levels[4] - levels[8])
        };
        let [voice, piano, flute, clarinet, guitar, harp] = [
            InstrumentKind::Voice,
            InstrumentKind::Piano,
            InstrumentKind::Flute,
            InstrumentKind::Clarinet,
            InstrumentKind::Guitar,
            InstrumentKind::Harp,
        ]
        .map(of);
        assert!(voice.0 > flute.0 && piano.0 > flute.0);
        assert!(flute.0 > clarinet.0 && clarinet.0 > 0.0);
        assert!(guitar.0.abs() < 1e-9);
        assert!(guitar.1 > 2.0);
        assert_eq!(guitar, harp);
    }

    #[test]
    fn strikes_harder_the_louder_in_few_steps() {
        assert_eq!(emphasis(0.0, 0.0).to_bits(), 0f64.to_bits());
        assert_eq!(emphasis(-0.9, 0.0).to_bits(), 0f64.to_bits());
        assert_eq!(emphasis(-48.0, 0.0), -1.0);
        assert_eq!(emphasis(20.0, 0.0), 1.0);
        let mut steps: Vec<f64> = (-400..=400)
            .map(|db| emphasis(f64::from(db) / 10.0, 0.0))
            .collect();
        assert!(steps.windows(2).all(|w| w[0] <= w[1]));
        steps.dedup();
        assert_eq!(steps.len(), 9);
        assert_eq!(emphasis(0.0, 0.5), 0.5);
        assert_eq!(emphasis(-20.0, 0.25), -0.75);
        assert_eq!(emphasis(6.0, 1.0), 1.0);
        // One the planner refuses stays for it to refuse.
        assert_eq!(emphasised_by(-20.0, 1.5), 1.5);
    }

    fn ms(ms: i64) -> Micros {
        Micros(ms * 1000)
    }

    fn piano(style: Style, events: Vec<Event>) -> Track {
        Track::new(Instrument::Piano(Piano::default()), style, events)
    }

    /// A broken chord under a melody, both hands.
    fn two_hands() -> Track {
        let upper = [
            (76, 0, 1000),
            (79, 1000, 500),
            (77, 1500, 500),
            (76, 2000, 1000),
        ];
        let play = |key, start, length, hand| {
            Event::Note(TrackNote::new(Pitch::Key(key), ms(start), ms(length)).hand(hand))
        };
        let upper = upper.map(|(key, start, length)| play(key, start, length, Hand::Upper));
        let lower = [48, 55, 60, 55, 48, 55, 60, 55].into_iter().zip(0..);
        let lower = lower.map(|(key, i)| play(key, i * 250, 250, Hand::Lower));
        piano(
            Style::Harmony(Lead::Highest),
            upper.into_iter().chain(lower).collect(),
        )
    }

    fn gains(track: &Track) -> Vec<f64> {
        let gain = |event: &Event| match event {
            Event::Note(note) => note.gain_db,
            Event::Chord(chord) => chord.gain_db,
            Event::Hit(hit) => hit.gain_db,
        };
        track.events.iter().map(gain).collect()
    }

    /// Without an emphasis the gains change and nothing else; so its plan
    /// holds the same clips at the same places.
    #[test]
    fn changes_the_gains_alone() {
        let track = Track {
            instrument: Instrument::Harp(Harp::default()),
            ..two_hands()
        };
        let shaped = improvise_expression(track.clone(), 1.0);
        assert_eq!(improvise_expression(track.clone(), 1.0), shaped);
        assert_ne!(
            improvise_expression(track.clone().seed(1), 1.0).events,
            shaped.events
        );
        assert!(
            gains(&shaped)
                .iter()
                .all(|&g| g != 0.0 && (-15.0..=8.0).contains(&g))
        );
        let mut plain = shaped.clone();
        for event in &mut plain.events {
            if let Event::Note(note) = event {
                note.gain_db = 0.0;
            }
        }
        assert_eq!(plain, track);
        let session = Session::new(48_000).unwrap();
        let (plain, shaped) = (session.plan(&track), session.plan(&shaped));
        let (plain, shaped) = (plain.unwrap(), shaped.unwrap());
        assert_eq!(plain.clips(), shaped.clips());
        let places = |plan: &crate::Plan| {
            let places = plan.placements().iter().map(|p| (p.clip, p.at, p.count));
            places.collect::<Vec<_>>()
        };
        assert_eq!(places(&plain), places(&shaped));
    }

    /// A greater strength spreads the same shape wider, in gain and emphasis.
    #[test]
    fn grows_with_its_strength() {
        let shaped = |strength| improvise_expression(two_hands(), strength);
        let emphases = |track: &Track| -> Vec<f64> {
            let notes = track.events.iter().filter_map(|event| match event {
                Event::Note(note) => Some(note.emphasis),
                _ => None,
            });
            notes.collect()
        };
        let range = |x: &[f64]| {
            let most = x.iter().fold(f64::MIN, |a, &b| a.max(b));
            most - x.iter().fold(f64::MAX, |a, &b| a.min(b))
        };
        for (less, more) in [(0.2, 0.4), (0.4, 0.7), (0.7, 1.0)] {
            let (less, more) = (shaped(less), shaped(more));
            assert!(range(&gains(&less)) < range(&gains(&more)));
            assert!(range(&emphases(&less)) <= range(&emphases(&more)));
        }
        assert!(range(&emphases(&shaped(0.2))) < range(&emphases(&shaped(1.0))));
        for none in [0.0, -1.0, f64::NAN] {
            assert_eq!(shaped(none), two_hands());
        }
        assert_eq!(shaped(f64::INFINITY), shaped(1.0));
    }

    /// The lower hand under the melody, its high notes a little louder; none
    /// is under one without a lead.
    #[test]
    fn keeps_the_lower_hand_under_a_lead() {
        let led = gains(&improvise_expression(two_hands(), 1.0));
        let block = Track {
            style: Style::Harmony(Lead::None),
            ..two_hands()
        };
        let block = gains(&improvise_expression(block, 1.0));
        let under: Vec<f64> = led[4..]
            .iter()
            .zip(&block[4..])
            .map(|(l, b)| l - b)
            .collect();
        let most = LOWER_HAND_DB + MOST_LOWER_HIGH_DB;
        assert!(under.iter().all(|db| *db < most), "{under:?}");
        // The highest over the lowest of its four.
        assert!(under[2] > under[0]);
    }

    /// Hardly anything is left of the planner's accents by weight.
    #[test]
    fn takes_back_accents_but_in_the_emphasis() {
        let weighed = |weight| {
            let mut track = two_hands();
            for event in &mut track.events {
                if let Event::Note(note) = event {
                    note.weight = weight;
                }
            }
            improvise_expression(track, 1.0)
        };
        let (plain, heavy) = (weighed(None), weighed(Some(1.0)));
        for (plain, heavy) in plain.events.iter().zip(&heavy.events) {
            let (Event::Note(plain), Event::Note(heavy)) = (plain, heavy) else {
                panic!("a note");
            };
            assert!((plain.gain_db - heavy.gain_db - 1.7).abs() < 1e-9);
            assert_eq!(plain.emphasis, heavy.emphasis);
        }
    }

    /// A given line leads, in the lower hand too, else the highest notes of
    /// the upper.
    #[test]
    fn phrases_by_the_line_that_leads() {
        let line = [48, 55, 60, 55].into_iter().zip(0..);
        let line = line.map(|(key, i)| (ms(i * 250 + 10), Pitch::Key(key)));
        let given = Style::Harmony(Lead::Given(line.collect()));
        let sounds: Vec<Sound> = two_hands()
            .events
            .iter()
            .filter_map(|event| sound(event).flatten())
            .collect();
        let keys = |style| {
            let line = top_line(&sounds, &style, CHORD_SPREAD);
            line.iter().map(|n| n.key).collect::<Vec<_>>()
        };
        assert_eq!(keys(Style::Harmony(Lead::Highest)), [76, 79, 77, 76]);
        assert_eq!(keys(given), [48, 55, 60, 55, 79, 77, 76]);
    }

    #[test]
    fn takes_chords_and_every_player_of_melodies() {
        let chord = |keys: &[u8], start| {
            let pitches = keys.iter().map(|&key| Pitch::Key(key)).collect();
            Event::Chord(TrackChord::new(pitches, ms(start), ms(500)))
        };
        let chords = [60, 62, 64, 67, 65].into_iter().zip(0..);
        let chords = chords.map(|(top, i)| chord(&[48, top], i * 500));
        let mut events: Vec<Event> = chords.collect();
        events.push(chord(&[], 2500));
        let shaped = improvise_expression(piano(Style::Harmony(Lead::Highest), events), 1.0);
        let gains = gains(&shaped);
        assert!(gains[0] < gains[3] && gains[4] < gains[3], "{gains:?}");
        assert_eq!(gains[5], 0.0);
        let session = Session::new(48_000).unwrap();
        session.plan(&shaped).unwrap();
        for instrument in [
            Instrument::Voice(Voice::new(Singer::female())),
            Instrument::Flute(Flute::default()),
            Instrument::Harp(Harp::default()),
        ] {
            let notes = [69, 71, 72, 71].into_iter().zip(0..);
            let notes = notes.map(|(key, i)| TrackNote::new(Pitch::Key(key), ms(i * 400), ms(400)));
            let track = Track::new(instrument, Style::Melody, notes.map(Event::Note).collect());
            let shaped = improvise_expression(track.clone(), 1.0);
            assert_ne!(shaped, track);
            session.plan(&shaped).unwrap();
        }
    }

    /// Other styles, and what the planner refuses, come back as they are.
    #[test]
    fn leaves_what_it_cannot_shape() {
        let note = |start, length| TrackNote::new(Pitch::Key(60), Micros(start), Micros(length));
        let of = |style, notes: Vec<TrackNote>| {
            piano(style, notes.into_iter().map(Event::Note).collect())
        };
        let harmony = Style::Harmony(Lead::Highest);
        for track in [
            of(Style::Melody, Vec::new()),
            of(Style::Single, vec![note(0, 100)]),
            of(Style::Melody, vec![note(0, 100), note(-1, 100)]),
            of(
                harmony.clone(),
                vec![note(i64::MIN, 100), note(i64::MAX, 100)],
            ),
            of(harmony.clone(), vec![note(0, 0)]),
            of(harmony.clone(), vec![note(0, 100)]).tempo_factor(-1.0),
            of(harmony.clone(), vec![note(0, 100).gain_db(48.1)]),
            of(harmony.clone(), vec![note(0, 100).gain_db(f64::INFINITY)]),
        ] {
            assert_eq!(improvise_expression(track.clone(), 1.0), track);
        }
        for instrument in [
            Instrument::Organ(Organ::default()),
            Instrument::Harpsichord(Harpsichord::default()),
        ] {
            let mut track = of(Style::Melody, vec![note(0, 100), note(100, 100)]);
            assert_ne!(improvise_expression(track.clone(), 1.0), track);
            track.instrument = instrument;
            assert_eq!(improvise_expression(track.clone(), 1.0), track);
        }
        let last = of(harmony, vec![note(0, i64::MAX), note(i64::MAX, i64::MAX)]);
        assert_ne!(improvise_expression(last.clone(), 1.0), last);
        assert_eq!(raised(47.0, 3.0), Some(48.0));
    }
}
