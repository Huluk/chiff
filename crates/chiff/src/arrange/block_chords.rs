//! Chords struck as blocks: a bass on the root and the whole chord close above it,
//! in the inversion nearest the chord before. The placement is Tontreffer's.

use crate::arrange::harmony::{Chord, StruckChord};
use crate::{Pitch, TrackChord};

/// The lowest key of the bass, E2, and of the notes above it, E3: each lies less than
/// an octave above its own, so that the bass is always the lower.
const LOWEST_BASS: u8 = 40;
const LOWEST_UPPER: u8 = 52;

/// Where the notes above the first bass are taken to come from.
const FIRST: u8 = 58;

/// The chords of [`block_chords()`](crate::arrange::block_chords()).
pub(super) fn voice(strikes: &[StruckChord]) -> Vec<TrackChord> {
    let mut before = vec![FIRST];
    let voiced = strikes.iter().map(|strike| {
        before = nearest(strike.chord, &before);
        let bass = from(LOWEST_BASS, strike.chord.root);
        let keys = std::iter::once(bass).chain(before.iter().copied());
        TrackChord::new(keys.map(Pitch::Key).collect(), strike.start, strike.length)
    });
    voiced.collect()
}

/// The inversion of `chord` nearest the keys `before`, the earlier of equals.
fn nearest(chord: Chord, before: &[u8]) -> Vec<u8> {
    let away = |key: u8| before.iter().map(|&other| key.abs_diff(other)).min();
    let far = |keys: &Vec<u8>| -> u32 { keys.iter().filter_map(|&k| away(k)).map(u32::from).sum() };
    // The first of the least.
    inversions(chord).min_by_key(far).unwrap_or_default()
}

/// The inversions of `chord` in close position, from the root position up.
fn inversions(chord: Chord) -> impl Iterator<Item = Vec<u8>> {
    let mut steps = chord.kind.quality().to_vec();
    // A triad has its octave on top, no note of its own.
    steps.retain(|&step| step < 12);
    (0..steps.len()).map(move |lowest| {
        let mut turned = steps.clone();
        turned.rotate_left(lowest);
        let first = turned[0];
        let lowest = from(LOWEST_UPPER, chord.root % 12 + first);
        let above = |step| lowest + (step + 12 - first) % 12;
        turned.into_iter().map(above).collect()
    })
}

/// The key of a pitch class in the octave from `lowest` up.
fn from(lowest: u8, class: u8) -> u8 {
    lowest + (class % 12 + 12 - lowest % 12) % 12
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::Micros;
    use crate::arrange::harmony::ChordKind::{self, *};

    const KINDS: [ChordKind; 10] = [
        Major,
        Minor,
        Seventh,
        MinorSeventh,
        MajorSeventh,
        Diminished,
        Sixth,
        MinorSixth,
        HalfDiminished,
        SeventhFlatFive,
    ];

    fn keys(row: &[(u8, ChordKind)]) -> Vec<Vec<u8>> {
        let strike = |&(root, kind)| StruckChord::new(Chord::new(root, kind), Micros(0), Micros(1));
        let row: Vec<StruckChord> = row.iter().map(strike).collect();
        let key = |pitch: &Pitch| match pitch {
            Pitch::Key(key) => *key,
            other => panic!("{other:?}"),
        };
        let chords = voice(&row);
        let keys = chords.iter().map(|c| c.pitches.iter().map(key).collect());
        keys.collect()
    }

    #[test]
    fn leads_each_chord_from_the_one_before() {
        // Two inversions of the first C are as near: the earlier is played.
        assert_eq!(
            keys(&[(0, Major), (9, Minor)]),
            [[48, 52, 55, 60], [45, 52, 57, 60]]
        );
        // C is placed by what comes before it.
        assert_eq!(
            keys(&[(7, Major), (0, Major)]),
            [[43, 55, 59, 62], [48, 55, 60, 64]]
        );
        assert_eq!(
            keys(&[(2, Minor), (7, Seventh), (0, MajorSeventh)]),
            [
                vec![50, 53, 57, 62],
                vec![43, 53, 55, 59, 62],
                vec![48, 52, 55, 59, 60]
            ]
        );
        assert_eq!(keys(&[(12, Major)]), keys(&[(0, Major)]));
        assert_eq!(keys(&[(255, Sixth)]), keys(&[(3, Sixth)]));
        assert!(keys(&[]).is_empty());
    }

    #[test]
    fn keeps_the_times() {
        let strike =
            |start, length| StruckChord::new(Chord::new(0, Major), Micros(start), Micros(length));
        let voiced = voice(&[strike(5, 10), strike(40, 7)]);
        let times: Vec<_> = voiced.iter().map(|c| (c.start.0, c.length.0)).collect();
        assert_eq!(times, [(5, 10), (40, 7)]);
    }

    /// Every chord after every placing of every other that a row can come to, held
    /// against all ways to place it.
    #[test]
    fn plays_every_chord_whole_and_nearest() {
        let chords: Vec<Chord> = (0..12)
            .flat_map(|root| KINDS.map(|kind| Chord::new(root, kind)))
            .collect();
        let mut reached = BTreeSet::new();
        let mut open = vec![vec![FIRST]];
        let mut checked = 0;
        while let Some(before) = open.pop() {
            for &chord in &chords {
                let keys = nearest(chord, &before);
                let class = |step: u8| (chord.root + step) % 12;
                let classes: BTreeSet<u8> = chord.kind.quality().map(class).into();
                let is_whole = |keys: &[u8]| {
                    keys.iter().map(|key| key % 12).collect::<BTreeSet<_>>() == classes
                };
                assert_eq!(keys.len(), classes.len());
                assert!(is_whole(&keys) && keys.is_sorted() && (52..64).contains(&keys[0]));
                assert!(keys[keys.len() - 1] - keys[0] < 12);
                let far = |keys: &[u8]| -> i32 {
                    let away = |&key: &u8| {
                        let each = before
                            .iter()
                            .map(|&b| (i32::from(key) - i32::from(b)).abs());
                        each.min().unwrap()
                    };
                    keys.iter().map(away).sum()
                };
                for lowest in 52..64 {
                    let other: Vec<u8> = (lowest..lowest + 12)
                        .filter(|key| classes.contains(&(key % 12)))
                        .collect();
                    if other[0] == lowest {
                        assert!(far(&keys) <= far(&other), "{chord:?} after {before:?}");
                    }
                }
                checked += 1;
                if reached.insert(keys.clone()) {
                    open.push(keys);
                }
            }
        }
        // 58 before the first, then every inversion, chords of the same notes once.
        assert_eq!(checked, 120 * (1 + reached.len()));
        let all: BTreeSet<Vec<u8>> = chords.iter().flat_map(|&c| inversions(c)).collect();
        assert_eq!(reached, all);
    }
}
