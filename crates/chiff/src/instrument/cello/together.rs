//! Two strings at once under one bow: what a harmony's strings do while its line is
//! bowed.

use core::fmt::Write;

use super::bow::{Bowed, Stroke, noted};
use crate::time::{Micros, samples_for};

/// A note on a string while a note of the line is bowed, from that one's start for
/// `length`. Where the line goes on to another note on the same bow, one of the same
/// pitch there goes on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Stop {
    pub(crate) hz: f64,
    pub(crate) string: usize,
    /// Whether no finger is on it.
    pub(crate) open: bool,
    pub(crate) length: Micros,
    /// How loud it is beside a note alone.
    pub(crate) share: f64,
    /// Whether another leads it.
    pub(crate) under: bool,
}

impl Stop {
    /// Writes it to an id.
    pub(super) fn write_id(&self, id: &mut String) {
        let mark = match (self.open, self.under) {
            (false, false) => "",
            (true, false) => "o",
            (false, true) => "u",
            (true, true) => "ou",
        };
        let _ = write!(
            id,
            "_{}{mark}_{:016x}_{}_{:016x}",
            self.string,
            self.hz.to_bits(),
            self.length.0,
            self.share.to_bits()
        );
    }
}

/// Whether a string swings on from `last` into `next`.
pub(super) fn goes_on(last: &[Stop], next: &[Stop]) -> bool {
    last.iter()
        .any(|a| next.iter().any(|b| (a.string, a.hz) == (b.string, b.hz)))
}

/// The bows of `line` with the `stops` of each of its notes, at `rate`.
pub(super) fn strokes(line: &[Bowed], stops: &[Vec<Stop>], rate: u32) -> Vec<Stroke> {
    let mut bows: Vec<Stroke> = Vec::new();
    for (k, (note, stops)) in line.iter().zip(stops).enumerate() {
        if k == 0 || !note.slurred {
            bows.push(Stroke {
                start: note.start,
                end: note.end,
                joined: note.joined,
                fresh: note.fresh,
                first: noted(note),
                last: noted(note),
                parts: Vec::new(),
            });
        }
        let bow = bows.last_mut().expect("a bow");
        bow.end = note.end;
        bow.joined = note.joined;
        bow.last = noted(note);
        for stop in stops {
            let long = samples_for(stop.length, rate) as usize;
            // As the line's, where as long.
            let end = if note.written + long >= note.written_end {
                note.end
            } else {
                (note.written + long).clamp(note.start, note.end)
            };
            let on = bow
                .parts
                .iter_mut()
                .rev()
                .find(|p| p[0].string == stop.string);
            let on = on.filter(|part| part[part.len() - 1].end == note.start);
            let played = Bowed {
                hz: stop.hz,
                string: stop.string,
                open: stop.open,
                share: stop.share,
                under: stop.under,
                end,
                // A string that the bow comes to on its way is not caught anew.
                slurred: note.slurred || note.start > bow.start,
                ..*note
            };
            match on {
                Some(part) => {
                    let last = part.last_mut().expect("a note");
                    if last.hz == stop.hz {
                        last.end = end;
                    } else {
                        part.push(played);
                    }
                }
                None => bow.parts.push(vec![played]),
            }
        }
    }
    bows
}
