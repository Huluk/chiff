//! A guitar that plays a tune with its own accompaniment, fingerstyle: the thumb
//! plays a bass, the fingers broken chords between the notes of the tune.
//!
//! Every note has a string and a fret. A string sounds one note at a time, and
//! what sounds together lies under one hand: within four frets, for four fingers,
//! one of which may lie across the strings. The best way through all chords is
//! taken, as in `grips.rs`. The patterns and the numbers are by judgement
//! (`doc/dev/arranging.md`).

use std::cmp::Reverse;

use crate::arrange::bars::Bars;
use crate::arrange::error::HandError;
use crate::arrange::grips::STRINGS;
use crate::arrange::hands::{Span, Strike, under_melody, with_notes};
use crate::arrange::harmony::{Harmony, Quality};
use crate::arrange::left_hand::UNDER_MELODY;
use crate::plan::harmony::{CHORD_SPREAD, level_under_lead};
use crate::signal::amplitude_db;
use crate::{Hand, InstrumentKind, Lead, Micros, Pitch, Style, Track, TrackNote};

/// The frets the hand reaches from its first finger's on, and the highest that
/// finger goes to: from there it reaches the 19th, the last of a classical guitar.
const REACH: u8 = 3;
const HIGHEST_POSITION: u8 = 16;

const FINGERS: usize = 4;

/// The strings the thumb plays, from the lowest on, and those of the broken chord.
const THUMB: usize = 3;
const INNER: std::ops::RangeInclusive<usize> = 2..=4;

/// Two notes this close over the bass sound clear only from here on, C3.
const CLEAR: u8 = 48;
const CLOSE: u8 = 7;

/// The highest bass that still sounds like one, E3.
const HIGH_BASS: u8 = 52;

/// The least time between two notes of a broken chord, and that from string to
/// string of the last chord.
const QUICKEST: i64 = 150_000;
const ROLL: i64 = 45_000;

/// A shorter note is not worth a pluck.
const SHORTEST: i64 = 60_000;

/// The levels against the tune, in dB.
const BASS_DB: f64 = -6.0;
const INNER_DB: f64 = -9.0;

/// What a grip costs, in hundredths, by itself and after another.
mod cost {
    /// The hand rests, as no grip goes with the tune.
    pub(super) const REST: i32 = 2500;
    pub(super) const NO_ROOT: i32 = 800;
    pub(super) const NO_THIRD: i32 = 300;
    pub(super) const NO_SEVENTH: i32 = 150;
    /// For each string of the broken chord missing of two, or gained as a third.
    pub(super) const NO_INNER: i32 = 200;
    pub(super) const THIRD_INNER: i32 = -30;
    pub(super) const NO_SECOND_BASS: i32 = 70;
    /// For an inner note that must be silent under the lowest notes of the tune.
    pub(super) const HINDERED: i32 = 100;
    pub(super) const FRET_UP: i32 = 25;
    /// For each semitone of the bass over [`HIGH_BASS`](super::HIGH_BASS).
    pub(super) const BASS_UP: i32 = 20;
    pub(super) const FINGER: i32 = 25;
    /// From one to the next, for each fret of the way, and for each string that
    /// changes while the chord stays.
    pub(super) const WAY: i32 = 40;
    pub(super) const CHANGE: i32 = 100;
}

/// The grips kept for each place on the neck.
const KEPT: usize = 3;

/// The fret of each string from the lowest on, none where it is not played.
type Frets = [Option<u8>; STRINGS.len()];

/// A chord, in a bar or half of one, that the hand breaks.
struct Stay {
    start: i64,
    end: i64,
    beats: u32,
    /// Whether the thumb starts anew on the bass: at a bar and a new chord.
    anew: bool,
    /// Its first beat among all.
    from: usize,
}

/// A beat, over which the hand holds one grip.
struct Beat {
    start: i64,
    end: i64,
    /// Whether its chord is new.
    new: bool,
    chord: (u8, Quality),
}

/// A way to play a beat: the grip and the strings the notes of the tune are on.
#[derive(Debug, Clone, PartialEq)]
struct Way {
    position: u8,
    grip: Frets,
    /// The string that has the bass.
    bass: usize,
    /// The notes of the tune, by their place in it, and their strings.
    tune: Vec<(usize, usize)>,
    cost: i32,
}

/// A note of the hand on its string.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pluck {
    string: usize,
    fret: u8,
    start: i64,
    end: i64,
    db: f64,
}

impl Pluck {
    fn key(&self) -> u8 {
        STRINGS[self.string] + self.fret
    }
}

/// `track` with the notes of [`fingerstyle()`](crate::arrange::fingerstyle()).
pub(super) fn add(track: Track, bars: &Bars, harmony: &Harmony) -> Result<Track, HandError> {
    if track.instrument.kind() != InstrumentKind::Guitar {
        return Err(HandError::Instrument);
    }
    let (melody, (spans, chords)) = under_melody(&track, bars, harmony)?;
    if spans.is_empty() {
        return Ok(track);
    }
    let added = play(&track, bars.division, &melody, &spans, &chords);
    Ok(with_notes(track, added))
}

/// The accompaniment of `melody` on the guitar, over `spans`, each with its chord.
fn play(
    track: &Track,
    division: u8,
    melody: &[Strike],
    spans: &[Span],
    chords: &[(u8, Quality)],
) -> Vec<TrackNote> {
    let tune = in_order(melody);
    let (plucks, _) = fingered(&tune, division, spans, chords);
    let leads = matches!(
        track.style,
        Style::Melody | Style::Harmony(Lead::Highest | Lead::Given(_))
    );
    let mut starts: Vec<i64> = tune.iter().map(|note| note.start.0).collect();
    starts.extend(plucks.iter().map(|pluck| pluck.start));
    starts.sort_unstable();
    let note = |pluck: &Pluck| {
        // The planner plays what is struck with the tune softer; here each note
        // is to have its level.
        let near = |start: i64| (start - pluck.start).abs() < CHORD_SPREAD.0;
        let from = starts.partition_point(|&start| start < pluck.start && !near(start));
        let with = starts[from..].iter().take_while(|&&start| near(start));
        let planned = match with.count() {
            count if leads && count > 1 => amplitude_db(level_under_lead(count)),
            _ => 0.0,
        };
        let length = Micros(pluck.end - pluck.start);
        let mut note = TrackNote::new(Pitch::Key(pluck.key()), Micros(pluck.start), length);
        note.gain_db = pluck.db - planned;
        note.hand(Hand::Lower)
    };
    plucks.iter().map(note).collect()
}

/// The notes of the tune by their starts, the highest of a chord first.
fn in_order(melody: &[Strike]) -> Vec<Strike> {
    let mut tune = melody.to_vec();
    tune.sort_by_key(|note| (note.start, Reverse(note.key)));
    tune
}

/// The notes of the hand under `tune`, each on its string, and the string of each
/// note of the tune, none where the hand rests.
fn fingered(
    tune: &[Strike],
    division: u8,
    spans: &[Span],
    chords: &[(u8, Quality)],
) -> (Vec<Pluck>, Vec<Option<usize>>) {
    let (stays, beats) = beats(tune, spans, chords);
    let ways = best(tune, &beats);
    let mut on = vec![None; tune.len()];
    for way in ways.iter().flatten() {
        for &(note, string) in &way.tune {
            on[note] = Some(string);
        }
    }
    let hand = Fingers {
        tune,
        on: &on,
        stays: &stays,
        beats: &beats,
        ways: &ways,
        division: division.into(),
    };
    let plucks = hand.pluck();
    (plucks, on)
}

/// The chords the hand plays and the beats of all, one after another.
fn beats(tune: &[Strike], spans: &[Span], chords: &[(u8, Quality)]) -> (Vec<Stay>, Vec<Beat>) {
    let mut stays: Vec<Stay> = Vec::with_capacity(spans.len());
    let mut beats: Vec<Beat> = Vec::new();
    for (i, (span, &chord)) in spans.iter().zip(chords).enumerate() {
        let (start, end) = (span.start.0, span.end.0);
        // Rounded times can leave a sliver of a bar after the tune.
        if i > 0 && end - start < CHORD_SPREAD.0 {
            continue;
        }
        let new = i == 0 || chords[i - 1] != chord;
        let from = beats.len();
        let lasts = i128::from(end - start);
        let at = |beat: u32| start + (lasts * i128::from(beat) / i128::from(span.beats)) as i64;
        let all = (0..span.beats).filter(|&beat| at(beat) < at(beat + 1));
        beats.extend(all.map(|beat| Beat {
            start: at(beat),
            end: at(beat + 1),
            new: new && beat == 0,
            chord,
        }));
        // The last chord is struck once, under the last note of the tune.
        let is_last = i + 1 == spans.len();
        if let Some(before) = stays.last_mut().filter(|_| is_last && !new) {
            let starts = |note: &Strike| note.start.0 >= before.start + CHORD_SPREAD.0;
            if !tune.iter().rev().take(FINGERS).any(starts) {
                before.end = end;
                before.beats += span.beats;
                continue;
            }
        }
        stays.push(Stay {
            start,
            end,
            beats: span.beats,
            anew: span.first || new,
            from,
        });
    }
    (stays, beats)
}

/// The best ways to play `beat` at each place on the neck, under the notes of
/// `tune` from the one at `from` on.
fn ways(tune: &[Strike], from: usize, beat: &Beat) -> Vec<Way> {
    let notes = tune.iter().enumerate().skip(from);
    let notes = notes.take_while(|(_, note)| note.start.0 < beat.end - CHORD_SPREAD.0);
    let sounding: Vec<usize> = notes
        .filter(|(_, note)| note.end.0 > beat.start + CHORD_SPREAD.0)
        .map(|(i, _)| i)
        .collect();
    let mut ways = Vec::new();
    for position in 1..=HIGHEST_POSITION {
        let Some(on) = strings_of(tune, &sounding, position) else {
            continue;
        };
        let mut here = grips(tune, &on, beat.chord, position);
        here.sort_by_key(|way| way.cost);
        here.truncate(KEPT);
        ways.extend(here);
    }
    ways
}

/// The fret of `key` on `string`, if a hand at `position` reaches it.
fn fret(key: u8, string: usize, position: u8) -> Option<u8> {
    let fret = key.checked_sub(STRINGS[string])?;
    (fret == 0 || (position..=position + REACH).contains(&fret)).then_some(fret)
}

/// The string of each of `notes` of `tune` for a hand at `position`: the highest
/// free one.
fn strings_of(tune: &[Strike], notes: &[usize], position: u8) -> Option<Vec<(usize, usize)>> {
    let mut on: Vec<(usize, usize)> = Vec::with_capacity(notes.len());
    for &i in notes {
        let note = tune[i];
        let taken = |string: usize| {
            on.iter()
                .any(|&(other, its)| its == string && together(tune[other], note))
        };
        let string = (0..STRINGS.len())
            .rev()
            .find(|&string| fret(note.key, string, position).is_some() && !taken(string))?;
        on.push((i, string));
    }
    Some(on)
}

/// Whether `before` sounds with `note`, which does not start before it, by more
/// than two notes of a line overlap. The same key struck again ends the first.
fn together(before: Strike, note: Strike) -> bool {
    before.key != note.key && before.end.0 > note.start.0 + CHORD_SPREAD.0
}

/// How many fingers hold `frets`, the first of them across several strings where
/// no open one lies under it.
fn fingers(frets: &Frets) -> usize {
    let held = || frets.iter().flatten().filter(|&&fret| fret > 0);
    let Some(&lowest) = held().min() else {
        return 0;
    };
    let under = frets.iter().rev().take_while(|&&fret| fret != Some(0));
    let across = under.filter(|&&fret| fret == Some(lowest)).count();
    held().count() - across.saturating_sub(1)
}

/// The grips of `chord` at `position` that go with the notes of `tune`, which lie
/// `on` their strings.
fn grips(
    tune: &[Strike],
    on: &[(usize, usize)],
    (root, quality): (u8, Quality),
    position: u8,
) -> Vec<Way> {
    let step_of = |key: u8| (key + 12 - root) % 12;
    let is_tone = |key: u8| quality.contains(&step_of(key));
    let keys = || on.iter().map(|&(note, _)| tune[note].key);
    let lowest = keys()
        .min()
        .map_or(127, |key| key.saturating_sub(UNDER_MELODY));
    let highest = keys()
        .max()
        .map_or(127, |key| key.saturating_sub(UNDER_MELODY));
    // The strings held with each note of the tune, by its fingers.
    let with: Vec<Frets> = on
        .iter()
        .map(|&(note, _)| {
            let mut frets = Frets::default();
            for &(other, string) in on {
                let (other, note) = (tune[other], tune[note]);
                if other.start <= note.start && (other.start == note.start || together(other, note))
                {
                    frets[string] = fret(other.key, string, position);
                }
            }
            frets
        })
        .collect();
    let is_held = |grip: &Frets| {
        fingers(grip) <= FINGERS
            && with.iter().all(|with| {
                let mut both = *grip;
                for (held, tune) in both.iter_mut().zip(with) {
                    *held = tune.or(*held);
                }
                fingers(&both) <= FINGERS
            })
    };
    // Strings that the tune has for the better part.
    let is_busy = |string: usize| 2 * on.iter().filter(|on| on.1 == string).count() > on.len();
    let reached: Vec<Vec<u8>> = (0..STRINGS.len())
        .map(|string| {
            let frets = [0].into_iter().chain(position..=position + REACH);
            let frets = frets.filter(|fret| is_tone(STRINGS[string] + fret));
            frets.collect()
        })
        .collect();

    let mut found = Vec::new();
    for bass in 0..THUMB {
        for &its in &reached[bass] {
            let low = STRINGS[bass] + its;
            if low > lowest {
                continue;
            }
            let mut grip = Frets::default();
            grip[bass] = Some(its);
            let mut grips = vec![grip];
            for string in (0..=*INNER.end()).filter(|&string| string != bass) {
                let fits = |fret: &&u8| {
                    let key = STRINGS[string] + **fret;
                    if string < bass {
                        // A second bass below the first.
                        return step_of(key) == quality[2];
                    }
                    key <= highest && key > low && (key >= CLEAR || key - low >= CLOSE)
                };
                let more: Vec<Frets> = grips
                    .iter()
                    .flat_map(|grip| {
                        reached[string].iter().filter(fits).map(|&fret| {
                            let mut grip = *grip;
                            grip[string] = Some(fret);
                            grip
                        })
                    })
                    .collect();
                grips.extend(more);
            }
            for grip in grips {
                let sounds = || (0..STRINGS.len()).filter_map(|s| Some(STRINGS[s] + grip[s]?));
                // Two strings of one pitch, or crossed.
                if !sounds().is_sorted_by(|a, b| a < b) || !is_held(&grip) {
                    continue;
                }
                let heard = |step: u8| sounds().chain(keys()).any(|key| step_of(key) == step);
                let inner = INNER.filter(|&s| s != bass && grip[s].is_some() && !is_busy(s));
                let hindered = inner
                    .clone()
                    .filter(|&s| grip[s].is_some_and(|fret| STRINGS[s] + fret > lowest));
                let mut cost = cost::FRET_UP * i32::from(position - 1)
                    + cost::BASS_UP * i32::from(low.saturating_sub(HIGH_BASS))
                    + cost::FINGER * fingers(&grip) as i32
                    + cost::HINDERED * hindered.count() as i32;
                cost += match inner.count() {
                    0 => 2 * cost::NO_INNER,
                    1 => cost::NO_INNER,
                    2 => 0,
                    _ => cost::THIRD_INNER,
                };
                let mut lacks = |is_there: bool, by: i32| cost += if is_there { 0 } else { by };
                lacks(step_of(low) == 0, cost::NO_ROOT);
                lacks(heard(quality[1]), cost::NO_THIRD);
                lacks(heard(quality[3] % 12), cost::NO_SEVENTH);
                lacks(second_bass(&grip, bass).is_some(), cost::NO_SECOND_BASS);
                found.push(Way {
                    position,
                    grip,
                    bass,
                    tune: on.to_vec(),
                    cost,
                });
            }
        }
    }
    found
}

/// The string the thumb goes to from the one of the bass.
fn second_bass(grip: &Frets, bass: usize) -> Option<usize> {
    let is_low = |s: usize| grip[s].is_some_and(|fret| STRINGS[s] + fret <= HIGH_BASS);
    (0..THUMB).rev().find(|&s| s != bass && is_low(s))
}

/// The way through all `beats` that costs least, none where the hand rests.
fn best(tune: &[Strike], beats: &[Beat]) -> Vec<Option<Way>> {
    let mut from = 0;
    let choices = beats.iter().map(|beat| {
        while tune.get(from).is_some_and(|note| note.end.0 <= beat.start) {
            from += 1;
        }
        let ways = ways(tune, from, beat).into_iter().map(Some);
        ways.chain([None]).collect()
    });
    let mut choices: Vec<Vec<Option<Way>>> = choices.collect();
    // What the best way to each choice costs, and the choice before it there.
    let mut costs: Vec<Vec<(i64, usize)>> = Vec::with_capacity(choices.len());
    for (i, now) in choices.iter().enumerate() {
        let cost = now.iter().map(|way| {
            let own = i64::from(way.as_ref().map_or(cost::REST, |way| way.cost));
            let Some(last) = i.checked_sub(1) else {
                return (own, 0);
            };
            let before = choices[last].iter().zip(&costs[last]).enumerate();
            let ways = before.filter_map(|(from, (before, cost))| {
                let step = step(tune, &beats[i], before.as_ref(), way.as_ref())?;
                Some((cost.0 + i64::from(step), from))
            });
            // A hand may always rest, so there is one.
            let (cost, from) = ways.min().unwrap_or((i64::MAX / 2, 0));
            (cost + own, from)
        });
        let cost = cost.collect();
        costs.push(cost);
    }
    let last = costs.last().into_iter().flatten().enumerate();
    let mut at = last.min_by_key(|(_, cost)| cost.0).map_or(0, |(i, _)| i);
    let mut path = Vec::with_capacity(choices.len());
    for (choices, costs) in choices.iter_mut().zip(&costs).rev() {
        path.push(choices.swap_remove(at));
        at = costs[at].1;
    }
    path.reverse();
    path
}

/// What it costs to go from `before` to `way` at the start of `beat`; none where a
/// note of the tune held over would have to change its string.
fn step(tune: &[Strike], beat: &Beat, before: Option<&Way>, way: Option<&Way>) -> Option<i32> {
    let (Some(before), Some(way)) = (before, way) else {
        return Some(0);
    };
    let moved = |&(note, string): &(usize, usize)| {
        let was = before.tune.iter().find(|was| was.0 == note);
        tune[note].start.0 < beat.start && was.is_some_and(|was| was.1 != string)
    };
    if way.tune.iter().any(moved) {
        return None;
    }
    let mut cost = cost::WAY * i32::from(before.position.abs_diff(way.position));
    if !beat.new {
        let changed = before.grip.iter().zip(&way.grip).filter(|(a, b)| a != b);
        cost += cost::CHANGE * changed.count() as i32;
    }
    Some(cost)
}

/// Both hands of the guitarist, who has chosen the grips.
struct Fingers<'a> {
    tune: &'a [Strike],
    /// The string of each note of the tune, none where the hand rests.
    on: &'a [Option<usize>],
    stays: &'a [Stay],
    beats: &'a [Beat],
    ways: &'a [Option<Way>],
    division: u32,
}

impl Fingers<'_> {
    /// All notes, each until its string or its finger is needed elsewhere.
    fn pluck(&self) -> Vec<Pluck> {
        let mut plucks: Vec<Pluck> = Vec::new();
        for (i, stay) in self.stays.iter().enumerate() {
            let struck = if i + 1 == self.stays.len() {
                self.last(stay)
            } else {
                self.broken(stay)
            };
            for (at, string, db) in struck {
                let beat = self.beat_at(at);
                let Some(way) = &self.ways[beat] else {
                    continue;
                };
                let Some(fret) = way.grip[string] else {
                    continue;
                };
                let end = self.until(beat, string, fret, at);
                if end - at < SHORTEST || !self.is_free(string, STRINGS[string] + fret, at) {
                    continue;
                }
                let mut before = plucks.iter_mut().rev();
                if let Some(before) = before.find(|pluck| pluck.string == string) {
                    before.end = before.end.min(at);
                }
                plucks.push(Pluck {
                    string,
                    fret,
                    start: at,
                    end,
                    db,
                });
            }
        }
        plucks
    }

    /// The beat that `at` lies in.
    fn beat_at(&self, at: i64) -> usize {
        let after = self.beats.partition_point(|beat| beat.start <= at);
        after.saturating_sub(1)
    }

    /// Whether the tune leaves `string` free at `at`, and sounds above `key`.
    fn is_free(&self, string: usize, key: u8, at: i64) -> bool {
        let later = self
            .tune
            .partition_point(|note| note.start.0 < at + CHORD_SPREAD.0);
        let notes = self.tune[..later].iter().zip(self.on);
        notes
            .rev()
            .take(RECENT)
            .filter(|(note, _)| note.end.0 > at + CHORD_SPREAD.0)
            .all(|(note, &on)| on != Some(string) && note.key >= key + UNDER_MELODY)
    }

    /// Until when a note on `string` rings from `at` in beat `i`: to the next of
    /// the tune there or close to it, or to where the hand leaves it.
    fn until(&self, i: usize, string: usize, fret: u8, at: i64) -> i64 {
        let mut end = self.beats[i].end;
        for (beat, way) in self.beats.iter().zip(self.ways).skip(i + 1) {
            let stays = way
                .as_ref()
                .is_some_and(|way| way.grip[string] == Some(fret));
            if beat.new || !stays || beat.start != end {
                break;
            }
            end = beat.end;
        }
        let key = STRINGS[string] + fret;
        let from = self
            .tune
            .partition_point(|note| note.start.0 < at + CHORD_SPREAD.0);
        let mut next = self.tune[from..].iter().zip(&self.on[from..]);
        let next = next.find(|(note, on)| **on == Some(string) || note.key < key + UNDER_MELODY);
        next.map_or(end, |(note, _)| end.min(note.start.0))
    }

    /// A bass on the strong beats and the chord broken over the inner strings
    /// between them, where the tune strikes no note: when, on which string and
    /// how loud.
    fn broken(&self, stay: &Stay) -> Vec<(i64, usize, f64)> {
        let lasts = i128::from(stay.end - stay.start);
        let count = stay.beats * self.division;
        let at = |step: u32| stay.start + (lasts * i128::from(step) / i128::from(count)) as i64;
        let every = [1, 2, self.division, count];
        let every = every
            .into_iter()
            .filter(|every| self.division.is_multiple_of(*every) || *every == count)
            // Eighths, not sixteenths.
            .filter(|&every| self.division != 4 || every > 1)
            .find(|&every| at(every) - at(0) >= QUICKEST)
            .unwrap_or(count);
        // The thumb plays on each beat of three parts, else on every other, but in
        // a bar of three beats on the first alone.
        let thumb = match (self.division, stay.beats) {
            (3, _) => 3,
            (_, 3) => count,
            _ => 2 * self.division,
        };
        let mut struck = Vec::new();
        let mut broken = 0;
        for step in (0..count).step_by(every as usize) {
            let at = at(step);
            let Some(way) = &self.ways[self.beat_at(at)] else {
                continue;
            };
            if step % thumb == 0 {
                let is_first = (step / thumb).is_multiple_of(2) == stay.anew;
                let second = second_bass(&way.grip, way.bass).filter(|_| !is_first);
                struck.push((at, second.unwrap_or(way.bass), BASS_DB));
                continue;
            }
            let is_inner = |&s: &usize| s != way.bass && way.grip[s].is_some();
            let inner: Vec<usize> = INNER.filter(is_inner).collect();
            // Up through the strings and back.
            let turn = (2 * inner.len()).saturating_sub(2).max(1);
            let place = broken % turn;
            let Some(&string) = inner.get(place.min(turn - place)) else {
                continue;
            };
            let near = |note: &Strike| (note.start.0 - at).abs() < CHORD_SPREAD.0;
            let from = self
                .tune
                .partition_point(|note| note.start.0 <= at - CHORD_SPREAD.0);
            if !self.tune.get(from).is_some_and(near) {
                struck.push((at, string, INNER_DB));
                broken += 1;
            }
        }
        struck
    }

    /// The last chord, from the bass up.
    fn last(&self, stay: &Stay) -> Vec<(i64, usize, f64)> {
        let Stay { start, end, .. } = *stay;
        let Some(way) = &self.ways[stay.from] else {
            return Vec::new();
        };
        let apart = ROLL.min((end - start) / 8);
        let strings = (way.bass..STRINGS.len()).filter(|&string| way.grip[string].is_some());
        let struck = strings.zip(0..).map(|(string, place)| {
            let db = if place == 0 { BASS_DB } else { INNER_DB };
            (start + place * apart, string, db)
        });
        struck.collect()
    }
}

/// The notes of the tune looked back at for those that still sound.
const RECENT: usize = 12;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::hands::{harmonized, strikes};
    use crate::arrange::testing::{bars, melody, of_guessed_key, on, twinkle, up};
    use crate::arrange::{
        Chord, ChordKind, Figure, Key, Mode, RightFigure, fingerstyle, left_hand, right_hand,
    };
    use crate::{Event, Guitar, Instrument, Part, Session, TrackChord};

    fn guitar() -> Instrument {
        Instrument::Guitar(Guitar::default())
    }

    /// The tune in its order, the hand's notes and the strings of the tune's.
    fn played(
        track: &Track,
        bars: &Bars,
        harmony: &Harmony,
    ) -> (Vec<Strike>, Vec<Pluck>, Vec<Option<usize>>) {
        let melody = strikes(track).unwrap();
        let (spans, chords) = harmonized(&melody, bars, &harmony.chords);
        let tune = in_order(&melody);
        let (plucks, on) = fingered(&tune, bars.division, &spans, &chords);
        (tune, plucks, on)
    }

    fn c_major(chords: &[(i64, u8)]) -> Harmony {
        let chord = |&(at, root)| (Micros(at * 1000), Chord::new(root, ChordKind::Major));
        Harmony::new(Key::new(0, Mode::Major), chords.iter().map(chord).collect())
    }

    /// Tunes of quick and long notes, high ones, one in thirds and one whose notes
    /// overlap.
    fn tunes() -> Vec<(Track, Bars)> {
        let lullaby = [
            (69, 1),
            (69, 1),
            (72, 3),
            (69, 1),
            (69, 2),
            (72, 4),
            (69, 1),
            (72, 1),
            (77, 2),
            (76, 3),
            (74, 1),
            (74, 2),
            (72, 2),
            (67, 1),
            (69, 1),
            (70, 2),
            (67, 2),
        ];
        let mut thirds = twinkle();
        for event in thirds.events.clone() {
            if let Event::Note(note) = event
                && let Pitch::Key(key) = note.pitch
            {
                let chord = [key - 3, key].map(Pitch::Key).to_vec();
                let chord = TrackChord::new(chord, note.start, note.length);
                thirds.events.push(Event::Chord(chord));
            }
        }
        thirds.events.drain(..14);
        thirds.style = Style::Harmony(Lead::Highest);
        let mut held = twinkle();
        for event in &mut held.events {
            if let Event::Note(note) = event {
                note.length.0 += 200_000;
            }
        }
        vec![
            (twinkle(), bars(4, 4)),
            (up(twinkle(), 2), bars(4, 4)),
            (melody(&lullaby), bars(5, 6)),
            (melody(&lullaby), bars(10, 3)),
            (melody(&lullaby), bars(5, 2).division(3)),
            (melody(&lullaby), bars(3, 9).division(4)),
            (
                melody(&[(40, 4), (45, 2), (52, 2), (59, 4), (90, 4)]),
                bars(4, 4),
            ),
            (thirds, bars(4, 4)),
            (held, bars(4, 4)),
        ]
    }

    /// A string sounds one note at a time, and what sounds together lies within
    /// four frets, for four fingers, under the tune.
    #[test]
    fn plays_what_one_hand_can() {
        for (at, (track, bars)) in tunes().into_iter().enumerate() {
            let harmony = of_guessed_key(&track, &bars);
            let (tune, plucks, on) = played(&track, &bars, &harmony);
            assert!(!plucks.is_empty(), "{at}");
            let on_string = |(note, on): (&Strike, &Option<usize>)| {
                let string = (*on)?;
                Some((string, note.key - STRINGS[string], note.start.0, note.end.0))
            };
            // The planner ends a note where its key is struck again.
            let mut tune = tune;
            for i in 0..tune.len() {
                let again = tune[i + 1..].iter().find(|n| n.key == tune[i].key);
                if let Some(again) = again.map(|n| n.start) {
                    tune[i].end = tune[i].end.min(again);
                }
            }
            let mut all: Vec<_> = tune.iter().zip(&on).filter_map(on_string).collect();
            all.extend(plucks.iter().map(|p| (p.string, p.fret, p.start, p.end)));
            for &(_, _, start, _) in &all {
                let now = start + CHORD_SPREAD.0;
                let sounds = || all.iter().filter(|n| n.2 <= now && n.3 > now);
                let mut frets = Frets::default();
                for &(string, fret, ..) in sounds() {
                    frets[string] = Some(fret);
                }
                let held = || frets.iter().flatten().filter(|&&fret| fret > 0);
                let reach = held().max().map_or(0, |most| most - held().min().unwrap());
                let is_held = frets.iter().flatten().count() == sounds().count()
                    && reach <= REACH
                    && fingers(&frets) <= FINGERS;
                // A tune that no hand can hold by itself is played alone.
                let rests = plucks.iter().all(|p| p.start > now || p.end <= now);
                assert!(is_held || rests && at == 8, "{at}: {frets:?} at {now}");
            }
            for pluck in &plucks {
                assert!(pluck.end - pluck.start >= SHORTEST, "{at}: {pluck:?}");
                for note in &tune {
                    let sounds = note.start.0 < pluck.end && note.end.0 > pluck.start + 30_000;
                    let is_under = pluck.key() + UNDER_MELODY <= note.key;
                    assert!(
                        !sounds || is_under,
                        "{at}: {pluck:?} {note:?}",
                        note = note.key
                    );
                }
            }
        }
    }

    /// Under quarter notes in C a bass on the strong beats, a note of the chord
    /// after each beat, and the last chord from the bass up.
    #[test]
    fn plays_a_bass_and_a_broken_chord() {
        let tune = melody(&[(64, 1), (64, 1), (67, 1), (67, 1), (64, 4)]);
        let (_, plucks, _) = played(&tune, &bars(2, 4), &c_major(&[(0, 0)]));
        let struck: Vec<(u8, i64)> = plucks.iter().map(|p| (p.key(), p.start / 1000)).collect();
        assert_eq!(struck[0], (48, 0));
        assert!(struck.iter().any(|n| n.1 == 1000 && n.0 < 60), "{struck:?}");
        for after in [250, 750, 1250, 1750] {
            assert!(struck.iter().any(|n| n.1 == after), "{after} {struck:?}");
        }
        let last: Vec<_> = struck.iter().filter(|n| n.1 >= 2000).collect();
        assert_eq!(last[0], &(48, 2000));
        assert!(last.len() >= 3 && last.is_sorted_by(|a, b| a.0 < b.0 && a.1 < b.1));
        assert!(plucks.iter().all(|p| [0, 4, 7].contains(&(p.key() % 12))));
    }

    /// Below the lowest string and above the frets the tune is alone.
    #[test]
    fn rests_where_no_hand_reaches() {
        let tune = melody(&[(38, 4), (100, 4), (72, 4)]);
        let (_, plucks, on) = played(&tune, &bars(3, 4), &c_major(&[(0, 0)]));
        assert_eq!((on[0], on[1]), (None, None));
        assert!(on[2].is_some() && plucks.iter().all(|p| p.start >= 4_000_000));
    }

    #[test]
    fn counts_the_fingers() {
        let count = |frets: [i8; 6]| fingers(&frets.map(|fret| u8::try_from(fret).ok()));
        assert_eq!(count([-1, 3, 2, 0, 1, 0]), 3);
        // The first finger lies across all strings, or none.
        assert_eq!(count([1, 3, 3, 2, 1, 1]), 4);
        assert_eq!(count([2, 0, 0, 2, 3, 2]), 3);
        assert_eq!(count([2, 3, 2, 2, 2, 0]), 5);
        assert_eq!(count([0, 0, -1, 0, 0, 0]), 0);
    }

    /// The guitar is played this way alone, no other instrument is, and a track of
    /// it plays.
    #[test]
    fn is_the_guitars_own() {
        let harmony = c_major(&[(0, 0)]);
        let tune = on(guitar(), twinkle());
        let both = fingerstyle(tune.clone(), &bars(4, 4), &harmony).unwrap();
        assert!(both.events.len() > tune.events.len());
        assert_eq!(both.style, Style::Harmony(Lead::Highest));
        assert_eq!(both.events[..14], tune.events[..]);
        Part::track(&Session::new(48_000).unwrap(), &both).unwrap();
        let refused = Err(HandError::Instrument);
        assert_eq!(fingerstyle(twinkle(), &bars(4, 4), &harmony), refused);
        let left = left_hand(tune.clone(), &bars(4, 4), Figure::Broken, &harmony);
        assert_eq!(left, refused);
        let right = right_hand(tune, &bars(4, 4), RightFigure::SecondVoice, &harmony);
        assert_eq!(right, refused);
    }

    #[test]
    fn refuses_what_it_cannot_play_under() {
        let refused = |track: Track, bars: &Bars| {
            fingerstyle(on(guitar(), track), bars, &c_major(&[(0, 0)])).unwrap_err()
        };
        let none = Bars::new(Vec::new(), 4);
        assert_eq!(refused(twinkle(), &none), HandError::Bars);
        let mut strums = twinkle();
        strums.style = Style::Strums;
        assert_eq!(refused(strums, &bars(4, 4)), HandError::Style);
        let mut lower = twinkle();
        if let Event::Note(note) = &mut lower.events[3] {
            note.hand = Hand::Lower;
        }
        let at = HandError::LowerHand { at: 3 };
        assert_eq!(refused(lower, &bars(4, 4)), at);
        // Without a chord there is nothing to play.
        let tune = on(guitar(), twinkle());
        let alone = fingerstyle(tune.clone(), &bars(4, 4), &c_major(&[])).unwrap();
        assert_eq!(alone, tune);
    }

    /// Bars as long as times go, and as short as a microsecond.
    #[test]
    fn takes_any_bars() {
        let harmony = c_major(&[(0, 0)]);
        let long = Bars::new(vec![Micros(0), Micros(i64::MAX)], 16).division(4);
        let short = Bars::new((0..900).map(Micros).collect(), 16);
        for bars in [long, short] {
            played(&twinkle(), &bars, &harmony);
        }
    }
}
