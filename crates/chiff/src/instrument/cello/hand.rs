//! Which strings a harmony lies on: what the hand of one cellist can hold, each
//! note on a string of its own for as long as it sounds.

use super::strings::{VOICES, string_of};
use super::{key_on, no_finger};
use crate::instrument::Cello;

/// How many semitones apart two fingers on neighbouring strings reach: in the lower
/// positions, and with the thumb on the strings, from so many semitones above the
/// open string on.
pub(super) const SPAN: (f64, f64) = (4.0, 5.0);
pub(super) const THUMB: f64 = 7.0;

/// The highest a finger of a chord goes, in semitones above the open string.
pub(super) const HIGHEST: f64 = 24.0;

/// How many semitones higher a hand goes rather than play the lower note on the higher
/// string.
pub(super) const CROSSED: f64 = 10.0;

/// Rounding, in semitones.
const NEAR: f64 = 0.5;

/// The strings of the notes of a harmony at `hz`, one for each, `together` the places
/// of those that sound at a time, time by time; or the time of the first that one hand
/// cannot hold. Of all ways the one with the hand lowest on the strings, so a note by
/// itself lies where a melody has it.
pub(crate) fn strings(
    cello: &Cello,
    hz: &[f64],
    together: &[Vec<usize>],
) -> Result<Vec<usize>, usize> {
    let keys: Vec<f64> = hz.iter().map(|&hz| key_on(cello, hz)).collect();
    // For each time the ways to play it: the strings, what they and those before
    // cost, and which way of the time before they come from.
    let mut times: Vec<Vec<(Vec<usize>, f64, usize)>> = Vec::new();
    for (at, notes) in together.iter().enumerate() {
        let before = at.checked_sub(1).map(|at| (&together[at], &times[at]));
        let mut ways = Vec::new();
        for (strings, cost) in ways_to_play(&keys, notes) {
            let Some((last, came)) = before else {
                ways.push((strings, cost, 0));
                continue;
            };
            let stays = |from: &[usize]| {
                notes.iter().zip(&strings).all(|(note, string)| {
                    let held = last.iter().position(|n| n == note);
                    held.is_none_or(|k| from[k] == *string)
                })
            };
            let best = came
                .iter()
                .enumerate()
                .filter(|(_, (from, ..))| stays(from))
                .min_by(|(_, a), (_, b)| a.1.total_cmp(&b.1));
            if let Some((from, (_, so_far, _))) = best {
                ways.push((strings, so_far + cost, from));
            }
        }
        if ways.is_empty() {
            return Err(at);
        }
        times.push(ways);
    }
    let mut on = vec![0; hz.len()];
    let Some(last) = times.last() else {
        return Ok(on);
    };
    let mut way = (0..last.len())
        .min_by(|&a, &b| last[a].1.total_cmp(&last[b].1))
        .expect("a way to play it");
    for (ways, notes) in times.iter().zip(together).rev() {
        let (strings, _, from) = &ways[way];
        for (&note, &string) in notes.iter().zip(strings) {
            on[note] = string;
        }
        way = *from;
    }
    Ok(on)
}

/// The ways to play `notes` of `keys` at once: the string of each and what they cost.
fn ways_to_play(keys: &[f64], notes: &[usize]) -> Vec<(Vec<usize>, f64)> {
    // How high the finger is.
    let up = |note: usize, string: usize| keys[note] - VOICES[string].lowest;
    let on = |note: usize| (0..VOICES.len()).filter(move |&s| up(note, s) >= -NEAR);
    match *notes {
        // Below the lowest string, too, on that.
        [note] if string_of(keys[note]) == 0 => vec![(vec![0], up(note, 0))],
        [note] => on(note).map(|s| (vec![s], up(note, s))).collect(),
        [a, b] => on(a)
            .flat_map(|s| on(b).map(move |t| (s, t)))
            .filter(|&(s, t)| s.abs_diff(t) == 1 && holds(up(a, s), up(b, t)))
            .map(|(s, t)| {
                let crossed = (keys[a] < keys[b]) != (s < t);
                let more = if crossed { CROSSED } else { 0.0 };
                (vec![s, t], up(a, s) + up(b, t) + more)
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Whether a hand holds two neighbouring strings so high.
fn holds(a: f64, b: f64) -> bool {
    let (low, high) = (a.min(b), a.max(b));
    let open = low < NEAR;
    let span = if low >= THUMB - NEAR { SPAN.1 } else { SPAN.0 };
    high <= HIGHEST + NEAR && (open || high - low < span + NEAR)
}

/// Whether the note at `hz` sounds the open `string`, one of a chord if `together`.
pub(crate) fn is_open(cello: &Cello, hz: f64, string: usize, together: bool) -> bool {
    let key = key_on(cello, hz);
    no_finger(key) || together && key - VOICES[string].lowest < NEAR
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The strings of `keys` at the times of `together`, 0 the C string.
    fn on(keys: &[u8], together: &[Vec<usize>]) -> Result<Vec<usize>, usize> {
        let hz: Vec<f64> = keys
            .iter()
            .map(|&key| 440.0 * ((f64::from(key) - 69.0) / 12.0).exp2())
            .collect();
        strings(&Cello::default(), &hz, together)
    }

    #[test]
    fn plays_two_notes_on_neighbouring_strings() {
        let chord = |low: u8, high: u8| on(&[low, high], &[vec![0, 1]]);
        // The open strings; C4 and E4 on the D and the A string; the sixth D3 B3.
        assert_eq!(chord(43, 50), Ok(vec![1, 2]));
        assert_eq!(chord(60, 64), Ok(vec![2, 3]));
        assert_eq!(chord(50, 59), Ok(vec![2, 3]));
        // Both on the C string; too high; the octave D2 D3 too wide but with the thumb.
        assert_eq!(chord(36, 40), Err(0));
        assert_eq!(chord(36, 69), Err(0));
        assert_eq!(chord(38, 50), Err(0));
        assert_eq!(chord(57, 69), Ok(vec![2, 3]));
    }

    #[test]
    fn keeps_a_held_note_on_its_string() {
        // D3 held under A3, then over C3.
        let keys = [50, 57, 48];
        assert_eq!(on(&keys, &[vec![0, 1], vec![0, 2]]), Ok(vec![2, 3, 1]));
        // A3 by itself lies on the A string, but not before D4 over it.
        assert_eq!(on(&[57], &[vec![0]]), Ok(vec![3]));
        assert_eq!(on(&[57, 62], &[vec![0], vec![0, 1]]), Ok(vec![2, 3]));
        // Held C4 is on the D string for E4, so not on the A string for G3.
        let keys = [60, 64, 44];
        assert_eq!(on(&keys, &[vec![0, 1], vec![0, 2]]), Err(1));
    }

    #[test]
    fn refuses_three_at_once() {
        assert_eq!(on(&[43, 50, 57], &[vec![0], vec![0, 1, 2]]), Err(1));
    }
}
