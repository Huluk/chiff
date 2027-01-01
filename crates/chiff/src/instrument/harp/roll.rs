//! How a hand rolls a chord: when each string sounds and how strongly.

use crate::random::{Random, bell, seed_for};
use crate::sound::{Direction, pitch_order};
use crate::time::Micros;

/// Time from one string to the next as a harpist rolls a chord upwards. A
/// guess: no recording of rolled chords was found to measure. A finger
/// plucks each string, slower than a pick sweeps across a guitar's (7–13
/// ms), so a chord of five notes takes about 0.14 s.
pub(super) const GAP: Micros = Micros(35_000);

/// How many ms each string of a roll comes early or late, by its place, so
/// that the roll of seed 0 does not sound mechanical.
const UNEVENNESS: [i64; 8] = [0, 4, -3, 5, -2, 3, -4, 2];

/// How far rolls of other seeds differ, one standard deviation each: the
/// whole roll's speed and each gap in octaves, each string's level in dB.
/// Chosen by ear, as nothing recorded was at hand.
pub(super) const SPEED: f64 = 0.25;
pub(super) const APART: f64 = 0.45;
pub(super) const LEVEL: f64 = 3.0;

/// When each string at `hz` starts as a harpist rolls them in
/// `direction`, one per string in the order of `hz`, each timed by its
/// place in pitch order: one finger after another. Falling, the highest
/// string takes the first place. Seed 0 is the slowest: no other seed's roll
/// takes longer, so a chord long enough for one is so for all.
pub(crate) fn natural_offsets(hz: &[f64], direction: Direction, seed: u64) -> Vec<Micros> {
    offsets(GAP, hz, direction, seed)
}

/// As [`natural_offsets`], `gap` from one string to the next.
pub(crate) fn offsets(gap: Micros, hz: &[f64], direction: Direction, seed: u64) -> Vec<Micros> {
    let mut places: Vec<i64> = (0..hz.len())
        .map(|place| place as i64 * gap.0 + UNEVENNESS[place % UNEVENNESS.len()] * 1000)
        .collect();
    if seed != 0 {
        varied(&mut places, seed);
    }
    let mut offsets = vec![Micros(0); hz.len()];
    let mut order = pitch_order(hz);
    if direction == Direction::Falling {
        order.reverse();
    }
    for (place, i) in places.into_iter().zip(order) {
        offsets[i] = Micros(place);
    }
    offsets
}

/// The starts `places` of a roll moved as `seed` draws them: the whole by at
/// most four [`SPEED`]s quicker, in gaps of its own.
fn varied(places: &mut [i64], seed: u64) {
    let Some(&whole) = places.last() else {
        return;
    };
    let mut random = Random::new(seed_for(-1, seed as i64));
    // No draw is beyond two standard deviations.
    let whole = whole as f64 * 2f64.powf(-SPEED * (2.0 + bell(&mut random)));
    let mut sum = 0.0;
    let mut sums = vec![0.0];
    for _ in 1..places.len() {
        sum += 2f64.powf(APART * bell(&mut random));
        sums.push(sum);
    }
    for (place, along) in places.iter_mut().zip(sums).skip(1) {
        *place = (whole * along / sum) as i64;
    }
}

/// The level in dB of the string at `place` in pitch order among `count` of a
/// chord, as `seed` draws it.
pub(crate) fn level_db(place: usize, count: usize, seed: u64) -> f64 {
    // Alone there is nothing to be louder than.
    if seed == 0 || count < 2 {
        return 0.0;
    }
    LEVEL * bell(&mut Random::new(seed_for(100 + place as i64, seed as i64)))
}

/// The levels in dB of the strings of a chord whose notes are placed one by one,
/// as `seed` draws them: as [`level_db`], but together as strong as without,
/// where each has the power of `powers`.
pub(crate) fn levels_db(powers: &[f64], seed: u64) -> Vec<f64> {
    let count = powers.len();
    let mut levels: Vec<f64> = (0..count).map(|i| level_db(i, count, seed)).collect();
    if seed != 0 && count > 1 {
        let own = levels.iter().zip(powers);
        let drawn: f64 = own.map(|(db, power)| power * 10f64.powf(db / 10.0)).sum();
        let louder = 10.0 * (drawn / powers.iter().sum::<f64>()).log10();
        levels.iter_mut().for_each(|db| *db -= louder);
    }
    levels
}

/// The time in µs between the strings of a chord whose notes are placed one by
/// one, where a seed other than 0 draws it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Gaps {
    /// From one string to the next, on the whole, at the quickest and the
    /// slowest.
    pub(crate) quickest: i64,
    pub(crate) slowest: i64,
    /// The least and the most of a single gap.
    pub(crate) least: i64,
    pub(crate) most: i64,
}

/// When each of `count` strings starts, `plain` µs apart, or as `seed` draws
/// them within `gaps`: together never later than at its slowest.
pub(crate) fn placed(count: usize, plain: i64, gaps: Gaps, seed: u64) -> Vec<i64> {
    if seed == 0 || count < 2 || gaps.quickest >= gaps.slowest {
        return (0..count as i64).map(|i| i * plain).collect();
    }
    let mut random = Random::new(seed_for(-3, seed as i64));
    // No draw is beyond two standard deviations.
    let quick = 0.25 * (2.0 + bell(&mut random));
    let (quickest, slowest) = (gaps.quickest as f64, gaps.slowest as f64);
    let mean = slowest * (quickest / slowest).powf(quick);
    let own: Vec<f64> = (1..count)
        .map(|_| 2f64.powf(APART * bell(&mut random)))
        .collect();
    let sum: f64 = own.iter().sum();
    let gapped = own.len() as f64;
    let mut start = 0;
    let mut starts = vec![0];
    for own in &own {
        let gap = (mean * own * gapped / sum) as i64;
        start += gap.clamp(gaps.least, gaps.most);
        // Those left have their least, and all end in time.
        let left = (count - 1 - starts.len()) as i64;
        let latest = (count as i64 - 1) * gaps.slowest - left * gaps.least;
        start = start.min(latest);
        starts.push(start);
    }
    starts
}

/// How long after the highest string each other of a chord struck at once is
/// plucked, one standard deviation, in µs, by a seed other than 0. A guess.
pub(crate) const PINCHED: f64 = 3_000.0;

/// How many µs the string at `place` of a chord struck at once is late, as
/// `seed` draws it.
pub(crate) fn late(place: usize, seed: u64) -> i64 {
    if seed == 0 {
        return 0;
    }
    let mut random = Random::new(seed_for(200 + place as i64, seed as i64));
    (PINCHED * bell(&mut random).abs()) as i64
}
