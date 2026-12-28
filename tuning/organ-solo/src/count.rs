//! What the ornamented tunes do, beat by beat of the plain tune.

use std::collections::BTreeMap;

use chiff_tune::score::{Note, Piece, Sign};

/// The parts of a beat the notes of a run are counted in.
const PARTS: i64 = 8;

/// How a move is told apart: the same note again, a step, a third, more.
pub const MOVES: [&str; 4] = ["the same note", "a step", "a third", "more"];

#[derive(Debug, Default)]
pub struct Counts {
    /// Beats that start with a note and have no rest.
    pub beats: u32,
    /// Of those with one note and no sign.
    pub plain: u32,
    /// Of those where a trill fills three quarters or more, and two notes follow or
    /// the next beat.
    pub closed: u32,
    pub mordents: u32,
    pub leaned: u32,
    /// Of those where the first note is held and even notes follow to the end of the
    /// beat: how many follow, and in how many parts the beat is divided.
    pub runs: BTreeMap<(u8, u8), u32>,
    /// Any other rhythm.
    pub uneven: u32,
    /// The moves within a beat, and from its last note into the next beat.
    pub within: [u32; 4],
    pub into: [u32; 4],
    /// Of three notes one after another within a beat, those that go on the same way
    /// and those that turn back.
    pub on: u32,
    pub back: u32,
    /// Of four such in quick turn, all but the first as long: those that alternate
    /// between two notes, and the others.
    pub to_and_fro: u32,
    pub otherwise: u32,
}

pub fn count(pieces: &[Piece]) -> Counts {
    let mut counts = Counts::default();
    for piece in pieces {
        beats(piece, &mut counts);
        moves(piece, &mut counts);
    }
    counts
}

fn beats(piece: &Piece, counts: &mut Counts) {
    let end = piece.notes.last().map_or(0, |n| n.start + n.length);
    for at in (0..end).step_by(piece.beat as usize) {
        let inside = |n: &&Note| (at..at + piece.beat).contains(&n.start);
        let notes: Vec<&Note> = piece.notes.iter().filter(inside).collect();
        let Some((first, rest)) = notes.split_first() else {
            continue;
        };
        if first.start > at || notes.iter().any(|n| n.key.is_none()) {
            continue;
        }
        counts.beats += 1;
        let long = 4 * first.length >= 3 * piece.beat;
        match first.sign {
            Some(Sign::Trill) if long => {
                counts.closed += 1;
                continue;
            }
            Some(Sign::Mordent) => counts.mordents += 1,
            Some(Sign::Lean) => counts.leaned += 1,
            _ if rest.is_empty() => counts.plain += 1,
            _ => {}
        }
        let Some(next) = rest.first() else {
            continue;
        };
        let part = next.length;
        let even = rest.iter().all(|n| n.length == part) && first.length >= part;
        let parts = piece.beat / part;
        let whole = piece.beat % part == 0 && (parts == PARTS || parts == PARTS / 2);
        if even && whole {
            let run = (rest.len() as u8, parts as u8);
            *counts.runs.entry(run).or_default() += 1;
        } else {
            counts.uneven += 1;
        }
    }
}

fn moves(piece: &Piece, counts: &mut Counts) {
    let up = |from: &Note, to: &Note| Some(i32::from(to.key?) - i32::from(from.key?));
    for pair in piece.notes.windows(2) {
        let Some(up) = up(&pair[0], &pair[1]) else {
            continue;
        };
        let which = match up.abs() {
            0 => 0,
            1 | 2 => 1,
            3 | 4 => 2,
            _ => 3,
        };
        if pair[1].start % piece.beat == 0 {
            counts.into[which] += 1;
        } else {
            counts.within[which] += 1;
        }
    }
    for three in piece.notes.windows(3) {
        let beat = |n: &Note| n.start / piece.beat;
        if let (Some(one), Some(two)) = (up(&three[0], &three[1]), up(&three[1], &three[2]))
            && one * two != 0
            && beat(&three[0]) == beat(&three[2])
        {
            if one * two > 0 {
                counts.on += 1;
            } else {
                counts.back += 1;
            }
        }
    }
    for four in piece.notes.windows(4) {
        let last = &four[3];
        let run = four[1..].iter().all(|n| n.length == last.length)
            && last.length <= piece.beat / 4
            && four.iter().all(|n| n.key.is_some());
        if run && four[0].key == four[2].key && four[1].key == four[3].key {
            counts.to_and_fro += 1;
        } else if run {
            counts.otherwise += 1;
        }
    }
}

/// What each costs more than the likeliest: the logarithm of their odds, to a tenth.
/// One more of each is counted, so that none is ruled out.
pub fn costs(counts: &[u32; 4]) -> [f64; 4] {
    let most = f64::from(counts.iter().max().copied().unwrap_or(0) + 1);
    counts.map(|n| ((most / f64::from(n + 1)).ln() * 10.0).round() / 10.0)
}
