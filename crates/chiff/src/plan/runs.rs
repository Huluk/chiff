//! Runs: the notes that lead from one of a melody into the next
//! ([`Ornament::Run`](crate::Ornament::Run)).
//!
//! How they move is counted in chorale preludes of Buxtehude and Bach
//! (`run_tables.rs`, `tuning/organ-solo`). The way through is the cheapest, so that
//! it arrives beside the note it leads to.

use crate::plan::harmony::CHORD_SPREAD;
use crate::plan::rules::key_of;
use crate::plan::run_tables::{INTO, TO_AND_FRO, WITHIN};
use crate::plan::track::{Event, Track, TrackNote};
use crate::random::Random;
use crate::time::Micros;

/// How far from the notes it joins a run goes, in semitones.
const REACH: u8 = 9;

/// What each semitone costs outside of the two notes joined, over a third. By
/// judgement.
const AWAY: f64 = 0.15;

/// What a note costs that is a dissonance with a lower one that sounds, where it is
/// the first of two; and one that is played by another voice or lies under it. By
/// judgement.
const DISSONANT: f64 = 0.8;
const CROSSED: f64 = 8.0;

/// What each semitone over a third costs beside in the leap to the note led to, which
/// the run is to lead into. By judgement.
const LEAPT: f64 = 0.6;

/// How many ways are followed at once.
const WAYS: usize = 64;

/// How far the seed moves the cost of each note, so that a repeat has other runs.
const CHANCE: f64 = 0.6;

/// The note `track` goes on to after `note`, of the same hand, the highest where
/// several start; none where the rest before it is longer than the note.
pub(super) fn next<'a>(track: &'a Track, note: &TrackNote) -> Option<&'a TrackNote> {
    let end = note.start.0.saturating_add(note.length.0);
    let early = CHORD_SPREAD.0.min(note.length.0 / 4);
    let after = || {
        track.events.iter().filter_map(|event| match event {
            Event::Note(other) if other.hand == note.hand && other.start.0 >= end - early => {
                Some(other)
            }
            _ => None,
        })
    };
    let first = after().map(|other| other.start.0).min()?;
    let together = after().filter(|other| other.start.0 <= first.saturating_add(early));
    let next = together.max_by_key(|other| key_of(other.pitch))?;
    (next.start.0 - end <= note.length.0).then_some(next)
}

/// The keys of the other notes and chords of `track` that sound between `from` and
/// `to` beside `note`.
fn sounding(track: &Track, note: &TrackNote, from: i64, to: i64) -> Vec<u8> {
    let overlaps = |start: Micros, length: Micros| {
        start.0 < to && start.0.saturating_add(length.0) > from.saturating_add(CHORD_SPREAD.0)
    };
    let mut keys = Vec::new();
    for event in &track.events {
        match event {
            Event::Note(other) if other != note && overlaps(other.start, other.length) => {
                keys.push(key_of(other.pitch));
            }
            Event::Chord(chord) if overlaps(chord.start, chord.length) => {
                keys.extend(chord.pitches.iter().map(|&pitch| key_of(pitch)));
            }
            _ => {}
        }
    }
    keys
}

/// Whether two keys together ask to be resolved: a second, a seventh or a tritone.
fn is_dissonant(one: u8, other: u8) -> bool {
    matches!(one.abs_diff(other) % 12, 1 | 2 | 6 | 10 | 11)
}

/// The key of the scale `key` is changed to where a note sounds that is altered: the
/// seventh of a minor key where its leading note does.
fn as_sounding(key: u8, scale: &impl Fn(u8) -> bool, others: &[u8]) -> u8 {
    let altered = |near: u8| !scale(near) && others.iter().any(|other| other % 12 == near % 12);
    let itself = others.iter().any(|other| other % 12 == key % 12);
    match (key.checked_sub(1), key.checked_add(1)) {
        _ if itself => key,
        (_, Some(up)) if altered(up) => up,
        (Some(down), _) if altered(down) => down,
        _ => key,
    }
}

/// The keys of `count` notes, each `each` long and the first at `start`, that lead
/// from `note` to `next`, two of `track`, on keys of the `scale`; none where there is
/// no way.
pub(super) fn lead(
    track: &Track,
    note: &TrackNote,
    next: &TrackNote,
    (start, each, count): (i64, i64, usize),
    scale: impl Fn(u8) -> bool,
    seed: u64,
) -> Option<Vec<u8>> {
    let (from, to) = (key_of(note.pitch), key_of(next.pitch));
    let (low, high) = (from.min(to), from.max(to));
    let keys = low.saturating_sub(REACH)..=high.saturating_add(REACH).min(127);
    let keys: Vec<u8> = keys.filter(|&key| scale(key)).collect();
    let mut random = Random::new(seed as i64);
    // The cheapest ways so far, from the note itself on.
    let mut ways: Vec<(f64, Vec<u8>)> = vec![(0.0, vec![from])];
    for i in 0..count {
        let at = start + i as i64 * each;
        let others = sounding(track, note, at, at + each);
        let top = others.iter().filter(|&&other| other < low).max();
        let mut on: Vec<(f64, Vec<u8>)> = Vec::new();
        let mut reached: Vec<u8> = Vec::new();
        for &key in &keys {
            let chance = CHANCE * random.next_double();
            let key = as_sounding(key, &scale, &others);
            if reached.contains(&key) {
                continue;
            }
            reached.push(key);
            let outside = low.saturating_sub(key).max(key.saturating_sub(high));
            let away = AWAY * f64::from(outside.saturating_sub(4));
            // Counted from the note it leads to, which is on the beat.
            let first = (count - i).is_multiple_of(2);
            let clash = others
                .iter()
                .any(|&other| other < key && is_dissonant(key, other));
            let crossed = top.is_some_and(|&top| key <= top) || others.contains(&key);
            let own = chance
                + away
                + if first && clash { DISSONANT } else { 0.0 }
                + if crossed { CROSSED } else { 0.0 };
            on.extend(ways.iter().map(|(cost, way)| {
                let mut way = way.clone();
                way.push(key);
                (cost + own + moves(&way, &WITHIN), way)
            }));
        }
        on.sort_by(|a, b| a.0.total_cmp(&b.0));
        on.truncate(WAYS);
        ways = on;
    }
    let ends = ways.into_iter().map(|(cost, mut way)| {
        way.push(to);
        let leap = way.last_chunk().map_or(0, |&[last, to]| last.abs_diff(to));
        let leapt = LEAPT * f64::from(leap.saturating_sub(4));
        (cost + moves(&way, &INTO) + leapt, way)
    });
    let (_, way) = ends.min_by(|a, b| a.0.total_cmp(&b.0))?;
    way.get(1..=count).map(<[u8]>::to_vec)
}

/// What the last move of `way` costs, by the table for it.
fn moves(way: &[u8], table: &[f64; 4]) -> f64 {
    let (Some(&[before, last]), four) = (way.last_chunk(), way.last_chunk::<4>()) else {
        return 0.0;
    };
    let to_and_fro = four.is_some_and(|four| four[0] == four[2] && four[1] == four[3]);
    table[kind(before, last)] + if to_and_fro { TO_AND_FRO } else { 0.0 }
}

/// How a move is told apart in the tables: the same key, a step, a third, more.
fn kind(from: u8, to: u8) -> usize {
    match from.abs_diff(to) {
        0 => 0,
        1 | 2 => 1,
        3 | 4 => 2,
        _ => 3,
    }
}
