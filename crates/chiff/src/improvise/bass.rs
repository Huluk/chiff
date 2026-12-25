//! A bass line that moves under a melody, one note at a time, as a
//! harpsichordist's left hand plays it.
//!
//! The likeliest line is searched note by note: a note is likely by its place
//! in the chord and by how the line comes to it. The amounts are fitted to
//! harpsichord pieces of the Mutopia Project (see `CREDITS.md`).

use crate::improvise::left_hand::Quality;

/// Where a note of the line falls: its chord, whether it is the first over
/// it, and the highest key it may have.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub(crate) chord: (u8, Quality),
    pub(crate) first: bool,
    pub(crate) ceiling: u8,
}

/// How likely, as a logarithm, the third, the fifth, the seventh of a chord
/// and any other note are against its root: first over the chord, and later.
const FIRST: [f64; 4] = [-0.6, -1.5, -0.4, -3.2];
const LATER: [f64; 4] = [-0.2, -0.3, -0.4, -2.0];

/// A note out of the key.
const OUT_OF_KEY: f64 = -1.1;

/// Each semitone below and above the register of the line.
const REGISTER: (f64, f64) = (45.0, 60.0);
const LOW: f64 = -0.2;
const HIGH: f64 = -0.1;

/// The moves, against a step: the same key again, a third, an octave, and
/// others but a fourth and a fifth, which are as likely; and each semitone.
const SAME: f64 = -1.0;
const THIRD: f64 = -0.1;
const OCTAVE: f64 = 0.3;
const OTHER: f64 = -0.4;
const SEMITONE: f64 = -0.1;

/// A leap to or from a note out of the chord.
const LEAP_OUT_OF_CHORD: f64 = -0.9;

/// Back to the note before the last, and a step on after a step the same
/// way. Fitted, they are 0.6 and 1.7; the likeliest line of all then steps
/// twice as often as those of the pieces, so they are set for lines that
/// move as those do.
const BACK: f64 = -0.4;
const ONWARD: f64 = 1.2;

/// The keys of the line.
const KEYS: core::ops::RangeInclusive<u8> = 36..=67;

/// How many of the best lines so far are followed up.
const LINES: usize = 16;

/// The notes of the scales above their tonics: major, and minor with both
/// its sevenths.
const MAJOR_SCALE: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
const MINOR_SCALE: [u8; 8] = [0, 2, 3, 5, 7, 8, 10, 11];

/// A key: its tonic's pitch class, and whether it is minor.
pub(crate) type Tonality = (u8, bool);

/// A line so far: how likely it is, its last two notes, and the way it goes
/// on from.
#[derive(Clone, Copy)]
struct Line {
    likely: f64,
    last: u8,
    before: Option<u8>,
    from: usize,
}

/// The keys of the likeliest line over `places`; none where the first of
/// them, or any later, leaves no room.
pub(crate) fn line(places: &[Place], tonality: Tonality) -> Option<Vec<u8>> {
    let mut steps: Vec<Vec<Line>> = Vec::with_capacity(places.len());
    for (i, place) in places.iter().enumerate() {
        let keys = *KEYS.start()..=place.ceiling.min(*KEYS.end());
        let mut lines = Vec::new();
        for key in keys {
            let own = by_itself(key, *place, tonality);
            let Some(before) = i.checked_sub(1) else {
                lines.push(Line {
                    likely: own,
                    last: key,
                    before: None,
                    from: 0,
                });
                continue;
            };
            let chord = places[before].chord;
            for (from, line) in steps[before].iter().enumerate() {
                let out =
                    in_chord(line.last, chord) == Some(3) || in_chord(key, place.chord) == Some(3);
                lines.push(Line {
                    likely: line.likely + own + coming(line, key, out),
                    last: key,
                    before: Some(line.last),
                    from,
                });
            }
        }
        // Stable, so that of equals the lowest comes first.
        lines.sort_by(|a, b| b.likely.total_cmp(&a.likely));
        lines.truncate(LINES);
        if lines.is_empty() {
            return None;
        }
        steps.push(lines);
    }
    let mut keys = Vec::with_capacity(steps.len());
    let mut at = 0;
    for lines in steps.iter().rev() {
        keys.push(lines[at].last);
        at = lines[at].from;
    }
    keys.reverse();
    Some(keys)
}

/// What a key is to a chord: none its root, 0 its third, 1 its fifth, 2 its
/// seventh, 3 no note of it.
fn in_chord(key: u8, (root, quality): (u8, Quality)) -> Option<usize> {
    let above = (key + 12 - root) % 12;
    match above {
        0 => None,
        _ => Some(quality[1..].iter().position(|&q| q == above).unwrap_or(3)),
    }
}

/// How likely `key` is at `place`, whatever is before it.
fn by_itself(key: u8, place: Place, (tonic, minor): Tonality) -> f64 {
    let roles = if place.first { FIRST } else { LATER };
    let mut likely = in_chord(key, place.chord).map_or(0.0, |role| roles[role]);
    let above = (key + 12 - tonic) % 12;
    let scale = if minor {
        &MINOR_SCALE[..]
    } else {
        &MAJOR_SCALE[..]
    };
    if !scale.contains(&above) {
        likely += OUT_OF_KEY;
    }
    let key = f64::from(key);
    likely + LOW * (REGISTER.0 - key).max(0.0) + HIGH * (key - REGISTER.1).max(0.0)
}

/// How likely `line` moves on to `key`; `out`: one of the two notes is out of
/// its chord.
fn coming(line: &Line, key: u8, out: bool) -> f64 {
    let far = key.abs_diff(line.last);
    let mut likely = SEMITONE * f64::from(far);
    likely += match far {
        0 => SAME,
        1 | 2 | 5 | 7 => 0.0,
        3 | 4 => THIRD,
        12 => OCTAVE,
        _ => OTHER,
    };
    if out && far > 2 {
        likely += LEAP_OUT_OF_CHORD;
    }
    if let Some(before) = line.before {
        let stepped = matches!(line.last.abs_diff(before), 1 | 2);
        if far > 0 && key == before {
            likely += BACK;
        }
        if stepped && matches!(far, 1 | 2) && (key > line.last) == (line.last > before) {
            likely += ONWARD;
        }
    }
    likely
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAJOR: Quality = [0, 4, 7, 12];
    const SEVENTH: Quality = [0, 4, 7, 10];

    fn over(chords: &[(u8, Quality)], notes: usize, ceiling: u8) -> Vec<Place> {
        let place = |i: usize| Place {
            chord: chords[i / notes],
            first: i.is_multiple_of(notes),
            ceiling,
        };
        (0..chords.len() * notes).map(place).collect()
    }

    /// C, F, G7 and C, four notes each.
    #[test]
    fn moves_from_root_to_root() {
        let chords = [(0, MAJOR), (5, MAJOR), (7, SEVENTH), (0, MAJOR)];
        let line = line(&over(&chords, 4, 67), (0, false)).unwrap();
        for (four, (root, _)) in line.chunks(4).zip(chords) {
            assert_eq!(four[0] % 12, root, "{line:?}");
        }
        let far = |pair: &[u8]| pair[0].abs_diff(pair[1]);
        let steps = line.windows(2).filter(|pair| matches!(far(pair), 1 | 2));
        assert!(steps.count() >= 4, "{line:?}");
        assert!(line.windows(2).all(|pair| far(pair) <= 12), "{line:?}");
        assert!(line.iter().all(|key| MAJOR_SCALE.contains(&(key % 12))));
    }

    #[test]
    fn stays_under_its_ceiling() {
        let chords = [(0, MAJOR), (7, SEVENTH)];
        for ceiling in 0..=127 {
            match line(&over(&chords, 3, ceiling), (0, false)) {
                Some(line) => assert!(line.iter().all(|&key| key <= ceiling)),
                None => assert!(ceiling < 36, "{ceiling}"),
            }
        }
    }
}
