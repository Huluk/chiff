//! The places of a tune that get a chord, bars and halves of them, and what is
//! sung there.

use crate::arrange::tune::{Tune, TuneNote};

/// A bar or half of one.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub start: i64,
    /// Whether it starts a bar.
    pub opens_bar: bool,
    /// The time each pitch class sounds, as a share of the place.
    pub sounds: [f64; 12],
    /// The pitch classes of the last note in it, of one that ends just before
    /// it and of one that starts just after it.
    pub last: Option<u8>,
    pub before: Option<u8>,
    pub after: Option<u8>,
}

impl Place {
    pub fn is_rest(&self) -> bool {
        self.last.is_none()
    }

    fn of(
        notes: &[TuneNote],
        start: i64,
        end: i64,
        lasts: i64,
        opens_bar: bool,
        near: i64,
    ) -> Place {
        let from = notes.partition_point(|n| n.end() <= start);
        let to = notes.partition_point(|n| n.start < end);
        let mut sounds = [0.0; 12];
        for note in &notes[from..to.max(from)] {
            let sounding = note.end().min(end) - note.start.max(start);
            sounds[class(note)] += sounding as f64 / lasts as f64;
        }
        let class = |note: &TuneNote| note.key % 12;
        let before = from.checked_sub(1).map(|i| &notes[i]);
        Place {
            start: start.max(0),
            opens_bar,
            sounds,
            last: notes[from..to.max(from)].last().map(class),
            before: before.filter(|n| start - n.end() <= near).map(class),
            after: notes.get(to).filter(|n| n.start - end <= near).map(class),
        }
    }
}

fn class(note: &TuneNote) -> usize {
    usize::from(note.key % 12)
}

/// The places of `tune` from the bar its first note is in, or the next one after
/// an upbeat of at most half a bar, to its last note's.
pub fn places(tune: &Tune) -> Vec<Place> {
    let sung = tune.notes.iter().filter(|note| note.length > 0);
    let notes: Vec<TuneNote> = sung.copied().collect();
    let (Some(first), Some(last)) = (notes.first(), notes.last()) else {
        return Vec::new();
    };
    let grid = tune.grid(tune.downbeat);
    let bars = grid.bars(first.start, last.end());
    let mut places = Vec::new();
    for (i, &(start, end)) in bars.iter().enumerate() {
        let full = grid.bar_at(start);
        let middle = grid.moved(start, full / 2);
        if i == 0 && bars.len() > 1 && first.start >= middle {
            continue;
        }
        let near = grid.beat_at(start) / 2;
        let mut place = |start: i64, end: i64, opens_bar| {
            let lasts = grid.between(start, end).max(1);
            places.push(Place::of(&notes, start, end, lasts, opens_bar, near));
        };
        if grid.between(start, end) >= full && grid.is_halved(start, tune.quarter) {
            place(start, middle, true);
            if middle < last.end() {
                place(middle, end, false);
            }
        } else {
            place(start, end, true);
        }
    }
    places
}
