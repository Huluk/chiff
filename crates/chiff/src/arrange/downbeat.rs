//! Where the first bar line of a tune is, by how its notes lie in the bars.

use crate::arrange::metre::lasting;
use crate::arrange::tune::{Tune, TuneError};

/// What a bar line at the end of a phrase counts, and one at the end of the
/// tune besides; and how much the place in the bar of the last note.
const ENDS_PHRASE: f64 = 1.2;
const ENDS_TUNE: f64 = 2.0;
const LAST_NOTE: f64 = 1.5;

/// The first bar line of `tune`: 0, or where an upbeat before it ends. For
/// [`Tune::downbeat`], which is not read here.
///
/// It is a beat or half of one within the first bar, that which puts long notes
/// and the ends of phrases on the strongest places; 0 if no other is better.
/// Without notes and in chant it is 0. A tune that is not as [`Tune`] says is
/// refused.
pub fn downbeat(tune: &Tune) -> Result<i64, TuneError> {
    tune.check()?;
    let Some(last) = tune.notes.last().filter(|_| tune.chant.is_none()) else {
        return Ok(0);
    };
    let grid = tune.grid(0);
    let beat = grid.beat();
    let step = if beat % (tune.quarter / 2) == 0 {
        beat / 2
    } else {
        beat
    };
    // No bar line after the tune.
    let places = (0..grid.bar().min(last.end() + 1)).step_by(step as usize);
    let mut best = (0, score(tune, 0));
    for place in places.skip(1) {
        let score = score(tune, place);
        if score > best.1 + 1e-9 {
            best = (place, score);
        }
    }
    Ok(best.0)
}

/// How well the notes of `tune` lie in bars from `downbeat` on.
fn score(tune: &Tune, downbeat: i64) -> f64 {
    let grid = tune.grid(downbeat);
    let last = tune.notes.len() - 1;
    let of_note = |(i, note): (usize, &crate::arrange::TuneNote)| {
        let length = lasting(note.length, grid.beat_at(note.start));
        let mut score = grid.weight_of_note(note.start, note.length) * length;
        let ends_bar = grid.is_bar_line(note.end());
        if (note.phrase_end || i == last) && ends_bar {
            score += ENDS_PHRASE;
        }
        if i == last {
            score += LAST_NOTE * grid.weight(note.start);
            if ends_bar {
                score += ENDS_TUNE;
            }
        }
        score
    };
    tune.notes.iter().enumerate().map(of_note).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::metre::Metre;
    use crate::arrange::tune::{Chant, TuneNote};

    const Q: i64 = 480;

    fn tune(notes: &[(u8, i64)]) -> Tune {
        let mut at = 0;
        let notes = notes.iter().map(|&(key, length)| {
            let start = at;
            at += length;
            TuneNote::new(key, start, length)
        });
        Tune::new(notes.collect(), Q)
    }

    #[test]
    fn finds_the_end_of_an_upbeat() {
        let bars = [(60, 2 * Q), (64, Q), (67, Q), (60, 4 * Q)];
        assert_eq!(downbeat(&tune(&bars)), Ok(0));
        for upbeat in [Q / 2, Q] {
            let song = tune(&[&[(55, upbeat)][..], &bars].concat());
            assert_eq!(downbeat(&song), Ok(upbeat));
            assert_eq!(downbeat(&song.downbeat(2 * Q)), Ok(upbeat));
        }
        let waltz = [(67, Q), (72, 2 * Q), (71, Q), (72, 3 * Q)];
        let waltz = tune(&waltz).metre(Metre::new(3, 4));
        assert_eq!(downbeat(&waltz), Ok(Q));
    }

    #[test]
    fn stays_at_the_start_without_bars_or_notes() {
        let song = tune(&[(55, Q), (60, 2 * Q), (64, Q), (67, Q), (60, 4 * Q)]);
        assert_eq!(downbeat(&song), Ok(Q));
        assert_eq!(downbeat(&song.chant(Chant::default())), Ok(0));
        assert_eq!(downbeat(&tune(&[])), Ok(0));
        assert_eq!(downbeat(&tune(&[(60, -1)])), Err(TuneError::Note { at: 0 }));
    }

    #[test]
    fn ends_with_bars_of_any_length() {
        let song = tune(&[(60, Q), (64, Q), (67, 2 * Q)]);
        for metre in [Metre::new(u32::MAX, 1), Metre::new(u32::MAX, 4)] {
            assert!((0..=4 * Q).contains(&downbeat(&song.clone().metre(metre)).unwrap()));
        }
    }
}
