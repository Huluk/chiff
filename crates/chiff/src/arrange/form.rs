//! The form of a tune, heard from its notes alone: how much each sounds like
//! an ending, and what has been played before.

use std::collections::BTreeMap;

use crate::TrackNote;
use crate::arrange::harmony::Harmony;
use crate::arrange::ornaments::Line;
use crate::plan::rules::key_of;

/// How far off a longer note takes from an ending, in beats of the tune.
const AROUND: f64 = 8.0;

/// How much is left of an ending on a weak beat, and on a note that is none of
/// the key's tonic, third and fifth.
const WEAK: f64 = 0.7;
const OPEN: f64 = 0.75;

/// The notes a tune needs before one can fully end a phrase.
const BEGUN: f64 = 4.0;

/// The metric weight under which a beat is weak.
const STRESSED: f64 = 0.5;

/// How many notes are the same tune again.
const SAME: usize = 8;

/// A note played before, as the tune comes back.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Again {
    /// How often the tune there was played before.
    pub(super) times: usize,
    /// The place of the note in the line when it was last played.
    pub(super) last: Option<usize>,
    /// Whether it will be played again.
    pub(super) later: bool,
}

/// How long each note of `line` lasts up to the next one, rests with it.
fn gaps(line: &Line) -> Vec<i64> {
    let next = line.iter().skip(1).map(|(_, note)| Some(note.start.0));
    let notes = line.iter().zip(next.chain([None]));
    let gap = |((_, note), next): (&(usize, &TrackNote), Option<i64>)| {
        next.map_or(note.length.0, |next| next - note.start.0)
            .max(1)
    };
    notes.map(gap).collect()
}

/// How much each note of `line` sounds like the end of a phrase, 0 to 1, and 1
/// for the last: the longer it lasts than most, rests with it, and than others
/// nearby, the more; less on a weak beat, where the tune does not come to rest
/// in the key, and where it has hardly begun.
pub(super) fn endings(line: &Line, weights: &[f64], harmony: &Harmony) -> Vec<f64> {
    let gaps = gaps(line);
    let mut sorted = gaps.clone();
    sorted.sort_unstable();
    let Some(&usual) = sorted.get(sorted.len() / 2) else {
        return Vec::new();
    };
    let usual = usual as f64;
    let reach = (AROUND * usual) as i64;
    let minor = !harmony.key.scale()[usize::from((harmony.key.tonic + 4) % 12)];
    let third = if minor { 3 } else { 4 };
    let ending = |i: usize| {
        if i + 1 == line.len() {
            return 1.0;
        }
        let at = line[i].1.start.0;
        let near = |j: &usize| (line[*j].1.start.0 - at).abs() <= reach;
        let before = (0..i).rev().take_while(near);
        let after = (i..line.len()).take_while(near);
        let longest = before.chain(after).map(|j| gaps[j]).max();
        let gap = gaps[i] as f64;
        let longer = (gap / usual - 1.0).clamp(0.0, 1.0);
        let stands_out = (gap / longest.unwrap_or(1) as f64).powi(2);
        let degree = (key_of(line[i].1.pitch) + 12 - harmony.key.tonic % 12) % 12;
        let rests = [0, third, 7].contains(&degree);
        longer
            * stands_out
            * (i as f64 / BEGUN).min(1.0)
            * if weights[i] < STRESSED { WEAK } else { 1.0 }
            * if rests { 1.0 } else { OPEN }
    };
    (0..line.len()).map(ending).collect()
}

/// How much the note of `line` after `i`, or the same pitch played again after
/// it, sounds like an ending, as `ends` has it; little where `i` does more, as
/// that is the last note then and what follows a new start.
pub(super) fn closes(line: &[(usize, &TrackNote)], ends: &[f64], i: usize) -> f64 {
    let key = |i: usize| line.get(i).map(|(_, note)| key_of(note.pitch));
    let next = ends.get(i + 1).copied().unwrap_or(0.0);
    let again = i + 2 < line.len() && key(i + 1) == key(i + 2);
    let next = next.max(if again { ends[i + 2] } else { 0.0 });
    let own = ends[i];
    if own > next { next * (1.0 - own) } else { next }
}

/// The same where the next note is a step away, else 0.
pub(super) fn closes_by_step(line: &[(usize, &TrackNote)], ends: &[f64], i: usize) -> f64 {
    let key = |i: usize| line.get(i).map(|(_, note)| key_of(note.pitch));
    let step = key(i).zip(key(i + 1)).map(|(key, next)| next.abs_diff(key));
    match step {
        Some(1 | 2) => closes(line, ends, i),
        _ => 0.0,
    }
}

/// Where `line` plays again what it played before: the same keys in the same
/// rhythm, [`SAME`] notes or more.
pub(super) fn repeats(line: &Line) -> Vec<Again> {
    let gaps = gaps(line);
    let mut again = vec![Again::default(); line.len()];
    // Of each stretch of the tune where it was last and how often.
    let mut heard: BTreeMap<Vec<(u8, i64)>, (usize, usize)> = BTreeMap::new();
    for from in 0..(line.len() + 1).saturating_sub(SAME) {
        let beat = gaps[from..from + SAME - 1].iter().min();
        let quarter = (*beat.unwrap_or(&1) as f64 / 4.0).max(1.0);
        let note = |i: usize| {
            // What comes after the stretch is not of it.
            let last = i + 1 == from + SAME;
            let gap = if last {
                0
            } else {
                (gaps[i] as f64 / quarter).round() as i64
            };
            (key_of(line[i].1.pitch), gap)
        };
        let stretch = (from..from + SAME).map(note).collect();
        let Some((last, times)) = heard.get_mut(&stretch) else {
            heard.insert(stretch, (from, 1));
            continue;
        };
        if *last + SAME > from {
            continue;
        }
        for i in 0..SAME {
            let here = &mut again[from + i];
            if here.times < *times {
                here.times = *times;
                here.last = Some(*last + i);
            }
            again[*last + i].later = true;
        }
        (*last, *times) = (from, *times + 1);
    }
    again
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::testing::{melody, twinkle};
    use crate::arrange::{Key, Mode};
    use crate::{Event, Track};

    fn line(track: &Track) -> Line<'_> {
        let notes = track.events.iter().enumerate();
        let notes = notes.filter_map(|(at, event)| match event {
            Event::Note(note) => Some((at, note)),
            _ => None,
        });
        notes.collect()
    }

    fn in_c(track: &Track) -> Vec<f64> {
        let harmony = Harmony::new(Key::new(0, Mode::Major), Vec::new());
        endings(&line(track), &vec![1.0; track.events.len()], &harmony)
    }

    /// Without a rest between them, by their long notes alone.
    #[test]
    fn hears_where_phrases_end() {
        let track = twinkle();
        let ends = in_c(&track);
        for (i, (_, note)) in line(&track).iter().enumerate() {
            let long = note.length.0 > line(&track)[0].1.length.0;
            assert_eq!(ends[i] >= OPEN, long, "{i} {ends:?}");
        }
        assert_eq!(ends.last(), Some(&1.0));
        // One a little longer, near one longer still, hardly ends anything.
        let ends = in_c(&melody(&[
            (60, 1),
            (62, 1),
            (64, 2),
            (62, 1),
            (60, 1),
            (60, 4),
            (62, 1),
            (64, 1),
            (60, 1),
        ]));
        assert!(ends[2] < 0.3 && ends[5] == 1.0, "{ends:?}");
        // Nor does the first long note.
        assert!(in_c(&melody(&[(60, 1), (65, 2), (65, 1), (67, 1), (65, 1)]))[1] < 0.4);
        assert!(in_c(&melody(&[])).is_empty());
    }

    #[test]
    fn hears_the_tune_again() {
        let verse = [
            (60, 1),
            (62, 1),
            (64, 1),
            (65, 1),
            (67, 2),
            (65, 1),
            (64, 1),
            (62, 1),
            (60, 2),
        ];
        let other = [(72, 1), (71, 1), (69, 1)];
        let song = [&verse[..], &other, &verse, &verse].concat();
        let song = melody(&song);
        let again = repeats(&line(&song));
        let first = |i: usize| (again[i].times, again[i].last, again[i].later);
        assert_eq!(first(0), (0, None, true));
        assert_eq!(first(10), (0, None, false));
        assert_eq!(first(12), (1, Some(0), true));
        assert_eq!(first(20), (1, Some(8), true));
        assert_eq!(first(21), (2, Some(12), false));
        assert_eq!(first(29), (2, Some(20), false));
        assert!(
            repeats(&line(&melody(&[(60, 1); 5])))
                .iter()
                .all(|a| *a == Again::default())
        );
    }
}
