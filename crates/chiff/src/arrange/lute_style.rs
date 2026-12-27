//! Chords broken under a melody note by note and left to ring, as lutenists played
//! and harpsichordists after them.
//!
//! A string plucked dies away: where the melody holds, other notes of its chord are
//! struck after it, one at a time, and held down. F. Couperin prefers "broken chords
//! well under the hand, things in lute style and syncopations" to notes long sustained
//! (L'Art de toucher le clavecin, 1716, after A. Dolmetsch, 1915). How much each choice
//! pays stands in `tuning/right-hand`.

use crate::arrange::hands::{Span, Strike};
use crate::arrange::harmony::{Key, Quality};
use crate::arrange::moving_voice::{Group, Part, groups};
use crate::arrange::right_figures::{LOW, LOWEST, NEAR, foreign, has};
use crate::arrange::right_hand::likeliest;
use crate::arrange::right_tables::lute_style as cost;

/// The most ways to play a group that are followed on.
const WAYS: usize = 64;

/// The shortest beat, in µs, broken in four parts and not in two: the notes follow one
/// another a quarter to half a second apart at any tempo.
const SLOW_BEAT: i64 = 900_000;

/// The most notes held under the melody at a time.
const HELD: usize = 2;

/// How far under the melody a note may lie: the hand holds both.
const NEAREST: u8 = 3;
const FARTHEST: u8 = 12;

/// The key struck in each part of a group, if any.
type Way = Vec<Option<u8>>;

/// The notes under `struck`, each its start, its end and its key.
pub(super) fn play(
    struck: &[Strike],
    spans: &[Span],
    chords: &[(u8, Quality)],
    division: u8,
    tonality: Key,
) -> Vec<(i64, i64, u8)> {
    let last = struck.iter().map(|n| n.start.0).max().unwrap_or_default();
    let groups = groups(struck, spans, chords, division, SLOW_BEAT);
    let led = likeliest(
        groups.len(),
        |i| {
            let mut ways = ways(&groups[i], tonality, last);
            if i == 0 {
                for (way, likely) in &mut ways {
                    *likely += bare(way, 0);
                }
            }
            ways
        },
        |i, from, to| step(&groups[i - 1], &groups[i], from, to),
    );
    ring(&groups, &led)
}

/// What `way` pays where it strikes nothing at first and only `ringing` notes go on.
fn bare(way: &Way, ringing: usize) -> f64 {
    if ringing == 0 && way.first().is_some_and(Option::is_none) {
        cost::BARE
    } else {
        0.0
    }
}

/// Whether a `key` struck before may ring on in `part`.
fn rings_on(key: u8, part: &Part, chord: (u8, Quality)) -> bool {
    key + 2 <= part.over && has(key, chord)
}

/// The notes of `led`, each held while the chord has it and the melody lies above it,
/// but at most [`HELD`] at a time.
fn ring(groups: &[Group], led: &[Way]) -> Vec<(i64, i64, u8)> {
    let mut notes: Vec<(i64, i64, u8)> = Vec::new();
    // The places in `notes` of those still held, the oldest first.
    let mut held: Vec<usize> = Vec::new();
    let mut before = None;
    for (group, way) in groups.iter().zip(led) {
        for (part, key) in group.parts.iter().zip(way) {
            if before != Some(part.start) {
                held.clear();
            }
            held.retain(|&at| rings_on(notes[at].2, part, group.chord));
            if let &Some(key) = key {
                held.retain(|&at| notes[at].2 != key);
                if held.len() == HELD {
                    held.remove(0);
                }
                held.push(notes.len());
                notes.push((part.start, part.end, key));
            }
            for &at in &held {
                notes[at].1 = part.end;
            }
            before = Some(part.end);
        }
    }
    notes
}

/// The keys that may be struck in `part` under the chord.
fn keys(part: &Part, chord: (u8, Quality)) -> impl Iterator<Item = u8> {
    let from = part.over.saturating_sub(FARTHEST).max(LOWEST);
    (from..=part.over.saturating_sub(NEAREST)).filter(move |&key| has(key, chord))
}

/// The likeliest ways to play `group`, where the last note of the melody starts at
/// `last`.
fn ways(group: &Group, tonality: Key, last: i64) -> Vec<(Way, f64)> {
    let mut ways: Vec<(Way, f64)> = vec![(Vec::new(), 0.0)];
    let whole = group.parts.first().map_or(0, |part| part.end - part.start);
    for part in &group.parts {
        // Under the last note the chord is broken once, and left to ring.
        let ends = part.start > last + NEAR;
        let mut longer = Vec::new();
        for (way, likely) in &ways {
            let mut rest = way.clone();
            rest.push(None);
            let silent = matches!(way.last(), Some(None)) && !group.parts[way.len() - 1].struck;
            let empty =
                if part.struck || part.crowded || ends && way.iter().flatten().count() >= HELD {
                    0.0
                } else if silent {
                    cost::EMPTY_LONG
                } else {
                    cost::EMPTY
                };
            longer.push((rest, likely + empty));
            if ends && part.start - last >= group.lasts() - NEAR {
                continue;
            }
            if part.end - part.start < whole / 2 {
                continue;
            }
            for key in keys(part, group.chord) {
                let mut next = way.clone();
                let mut likely = likely + strike(part, key, way, group.chord, tonality);
                let after = group.parts.get(way.len() + 1);
                if after.is_some_and(|after| !rings_on(key, after, group.chord)) {
                    likely += cost::CUT;
                }
                if ends && way.iter().flatten().count() >= HELD {
                    likely += cost::AFTER_THE_END;
                }
                next.push(Some(key));
                longer.push((next, likely));
            }
        }
        ways = longer;
    }
    ways.sort_by(|a, b| b.1.total_cmp(&a.1));
    ways.truncate(WAYS);
    ways
}

/// How well `key` goes in `part`, after those of `way` in the group.
fn strike(part: &Part, key: u8, way: &Way, chord: (u8, Quality), tonality: Key) -> f64 {
    let mut likely = foreign(key, chord, tonality);
    if part.struck {
        likely += if way.is_empty() {
            cost::WITH_TUNE
        } else {
            cost::WITHIN
        };
    } else if part.crowded {
        likely += cost::CROWDED;
    }
    if part.over - key > 9 {
        likely += cost::WIDE;
    }
    if key < LOW {
        likely += cost::LOW;
    }
    // Neither the note of the melody nor one that rings already.
    if (part.over - key).is_multiple_of(12) {
        likely += cost::DOUBLED;
    }
    let mut before = way.iter().rev().flatten();
    if before.next() == Some(&key) {
        likely += cost::REPEATED;
    } else if before.any(|&other| other == key) {
        likely += cost::AGAIN;
    }
    if (key + 12 - chord.0) % 12 == chord.1[1] {
        likely += cost::THIRD;
    }
    likely
}

/// How likely `to` is after `from`.
fn step(before: &Group, now: &Group, from: &Way, to: &Way) -> f64 {
    let mut likely = 0.0;
    let (last, first) = (
        from.iter().rev().flatten().next(),
        to.iter().flatten().next(),
    );
    if let (Some(&last), Some(&first)) = (last, first) {
        likely += if last == first {
            cost::REPEATED
        } else {
            cost::FAR * f64::from(last.abs_diff(first))
        };
    }
    let alike = |a: &Way, b: &Way| {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.is_some() == b.is_some())
    };
    let lately = || from.iter().flatten().rev().take(HELD);
    let ringing = |key: &&u8| now.follows && rings_on(**key, &now.parts[0], now.chord);
    likely += bare(to, lately().filter(ringing).count());
    if before.chord == now.chord {
        // What was struck lately still rings.
        let lately = lately().skip(1);
        let again = lately.filter(|key| to.iter().flatten().take(1).any(|new| new == *key));
        likely += cost::AGAIN / 2.0 * again.count() as f64;
    }
    if alike(from, to) && to.iter().any(Option::is_some) {
        likely += cost::RHYTHM;
        let turns = |way: &Way| {
            let keys: Vec<u8> = way.iter().flatten().copied().collect();
            let pairs = keys.windows(2);
            pairs.map(|pair| pair[0] < pair[1]).collect::<Vec<bool>>()
        };
        if turns(from) == turns(to) {
            likely += cost::SHAPE;
        }
        if from == to && before.chord == now.chord {
            likely += cost::SAME;
        }
    }
    likely
}
