//! Three lower voices under a melody, as a hymn has them: bass, tenor and
//! alto, led from chord to chord.
//!
//! Of all ways to spread the chords over the voices the most natural is
//! searched, each voice paying for its moves, the voices for lying low, high
//! or far apart. The costs are fitted to hymns of the Open Hymnal Project
//! (see `CREDITS.md`).

use crate::arrange::harmony::Quality;
use crate::arrange::left_hand::UNDER_MELODY;

/// The keys of the bass, the tenor and the alto, each above the one before.
pub(crate) type Voices = [u8; 3];

/// What the bass pays for the third, the fifth and the seventh of a chord
/// instead of its root: 0.8 more than fitted, so that as many chords are
/// over their roots as in the hymns.
const BASS_ON_THIRD: f64 = 2.7;
const BASS_ON_FIFTH: f64 = 3.9;
const BASS_ON_SEVENTH: f64 = 2.3;

/// What the bass pays more on the first and the last chord, which 19 hymns
/// of 20 have over their roots.
const INVERTED_END: f64 = 3.0;

/// What a chord without its fifth costs. It always has its root, third and
/// seventh.
const NO_FIFTH: f64 = 1.3;

/// What the bass, the tenor and the alto pay for each semitone they move.
const MOVES: [f64; 3] = [0.18, 0.34, 0.25];

/// What a semitone costs that the bass lies below and above its register,
/// and the tenor above its own.
const BASS: (f64, f64) = (46.0, 53.0);
const BASS_LOW: f64 = 0.4;
const BASS_HIGH: f64 = 0.24;
const TENOR: f64 = 60.0;
const TENOR_HIGH: f64 = 0.54;

/// What each semitone over a fifth costs between the melody and the alto,
/// and between the alto and the tenor.
const CLOSE: f64 = 7.0;
const UNDER_MELODY_FAR: f64 = 0.47;
const UNDER_ALTO_FAR: f64 = 0.62;

/// What two voices pay for moving in parallel fifths or octaves.
const PARALLEL: f64 = 1.4;

/// The keys of the bass, the lowest of the tenor, and how far the alto lies
/// under the melody, the tenor under the alto and the bass under the tenor
/// at most: as good as all chords of the hymns.
const BASSES: core::ops::RangeInclusive<u8> = 38..=60;
const LOWEST_TENOR: u8 = 48;
const FARTHEST: [u8; 3] = [24, 12, 16];

/// The highest sopranos of the hymns, but for one in a hundred. A melody
/// above is accompanied as one there.
const HIGHEST_MELODY: u8 = 76;

/// The voices of each of `chords` (its root as a pitch class, and what it
/// has above) under the lowest key of the melody over it; none where they
/// find no room under it. `awaited` is the pitch class of each chord, if any, that a
/// voice above is still to come to from a suspension: the bass then has the root, and
/// tenor and alto wait for that note.
pub(crate) fn lead(
    chords: &[(u8, Quality)],
    melody: &[u8],
    awaited: &[Option<u8>],
) -> Vec<Option<Voices>> {
    // Each way to play each chord: its voices, what the best way there
    // costs, and the way before on that.
    let mut chain: Vec<Vec<(Voices, f64, Option<usize>)>> = Vec::with_capacity(chords.len());
    for (i, (&(root, quality), &over)) in chords.iter().zip(melody).enumerate() {
        let is_end = i == 0 || i + 1 == chords.len();
        let before = chain.last().map_or(&[][..], |ways| ways);
        let awaited = awaited.get(i).copied().flatten();
        let ways = ways(root, quality, over, awaited)
            .into_iter()
            .map(|(voices, mut cost)| {
                if is_end && voices[0] % 12 != root {
                    cost += INVERTED_END;
                }
                let (paid, from) = before
                    .iter()
                    .enumerate()
                    .map(|(i, (from, paid, _))| (paid + move_cost(*from, voices), Some(i)))
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .unwrap_or((0.0, None));
                (voices, paid + cost, from)
            })
            .collect();
        chain.push(ways);
    }
    let mut led = vec![None; chain.len()];
    let mut on: Option<usize> = None;
    for (ways, led) in chain.iter().zip(&mut led).rev() {
        let cheapest = || (0..ways.len()).min_by(|&a, &b| ways[a].1.total_cmp(&ways[b].1));
        let way = on.or_else(cheapest);
        *led = way.map(|i| ways[i].0);
        on = way.and_then(|i| ways[i].2);
    }
    led
}

/// The voices a chord can have under a melody down to `over`, and what each
/// costs by itself; `awaited` as in [`lead()`].
fn ways(root: u8, quality: Quality, over: u8, awaited: Option<u8>) -> Vec<(Voices, f64)> {
    let [_, third, fifth, top] = quality;
    let seventh = (top != 12).then_some(top);
    let above = |key: u8| (key + 12 - root) % 12;
    let awaited = awaited.map(above);
    let is_in = |&key: &u8| quality.contains(&above(key)) && key + UNDER_MELODY <= over;
    let over = over.min(HIGHEST_MELODY);
    let ceiling = over.saturating_sub(UNDER_MELODY);
    let mut ways = Vec::new();
    for alto in (over.saturating_sub(FARTHEST[2])..=ceiling).filter(is_in) {
        for tenor in (LOWEST_TENOR.max(alto.saturating_sub(FARTHEST[1]))..alto).filter(is_in) {
            let lowest = tenor.saturating_sub(FARTHEST[0]).max(*BASSES.start());
            for bass in (lowest..tenor.min(BASSES.end() + 1)).filter(is_in) {
                let voices = [bass, tenor, alto];
                let has = |note: u8| voices.iter().any(|&key| above(key) == note);
                let has_or_awaits = |note: u8| has(note) || (note != 0 && awaited == Some(note));
                if !has(0) || !has_or_awaits(third) || !seventh.is_none_or(has_or_awaits) {
                    continue;
                }
                // The dissonance is reckoned from the root in the bass.
                let is_awaited = |&key: &u8| awaited == Some(above(key));
                if awaited.is_some() && (above(bass) != 0 || voices[1..].iter().any(is_awaited)) {
                    continue;
                }
                let on = above(bass);
                let mut cost = match on {
                    0 => 0.0,
                    _ if on == third => BASS_ON_THIRD,
                    _ if on == fifth => BASS_ON_FIFTH,
                    _ => BASS_ON_SEVENTH,
                };
                if !has(fifth) {
                    cost += NO_FIFTH;
                }
                let [low, middle, high] = voices.map(f64::from);
                cost += BASS_LOW * (BASS.0 - low).max(0.0)
                    + BASS_HIGH * (low - BASS.1).max(0.0)
                    + TENOR_HIGH * (middle - TENOR).max(0.0)
                    + UNDER_MELODY_FAR * (f64::from(over) - high - CLOSE).max(0.0)
                    + UNDER_ALTO_FAR * (high - middle - CLOSE).max(0.0);
                ways.push((voices, cost));
            }
        }
    }
    ways
}

/// What the voices pay to move `from` one chord `to` the next.
fn move_cost(from: Voices, to: Voices) -> f64 {
    let mut cost = 0.0;
    for i in 0..3 {
        cost += MOVES[i] * f64::from(from[i].abs_diff(to[i]));
        for j in i + 1..3 {
            let apart = (to[j] - to[i]) % 12;
            let moves = from[i] != to[i] && from[j] != to[j];
            if moves && matches!(apart, 0 | 7) && (from[j] - from[i]) % 12 == apart {
                cost += PARALLEL;
            }
        }
    }
    cost
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAJOR: Quality = [0, 4, 7, 12];
    const SEVENTH: Quality = [0, 4, 7, 10];

    /// C, F, G7 and C as a hymn closes: small steps above, shared notes
    /// kept, the bass on the roots.
    #[test]
    fn leads_a_cadence() {
        let chords = [(0, MAJOR), (5, MAJOR), (7, SEVENTH), (0, MAJOR)];
        let led = lead(&chords, &[72, 72, 71, 72], &[]);
        let led: Vec<Voices> = led.into_iter().map(Option::unwrap).collect();
        let roots: Vec<u8> = led.iter().map(|v| v[0] % 12).collect();
        assert_eq!(roots, [0, 5, 7, 0], "{led:?}");
        for pair in led.windows(2) {
            for voice in [1, 2] {
                assert!(pair[0][voice].abs_diff(pair[1][voice]) <= 4, "{led:?}");
            }
        }
        // The same chord again moves nothing.
        let same = lead(&[(0, MAJOR); 3], &[72, 76, 72], &[]);
        assert!(same.iter().all(|v| *v == same[0]), "{same:?}");
    }

    #[test]
    fn stays_under_any_melody() {
        for over in 0..=127 {
            for (root, quality) in [(0, MAJOR), (6, SEVENTH), (11, [0, 3, 6, 12])] {
                let led = lead(&[(root, quality)], &[over], &[]);
                match led[0] {
                    Some([bass, tenor, alto]) => {
                        assert!(bass < tenor && tenor < alto && alto + UNDER_MELODY <= over);
                    }
                    None => assert!(over < 62, "{over}"),
                }
            }
        }
        // It goes on after a chord without room.
        let led = lead(&[(0, MAJOR); 3], &[72, 40, 72], &[]);
        assert!(led[0].is_some() && led[1].is_none() && led[2].is_some());
    }
}
