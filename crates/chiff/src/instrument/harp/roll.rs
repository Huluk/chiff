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
    let mut places: Vec<i64> = (0..hz.len())
        .map(|place| place as i64 * GAP.0 + UNEVENNESS[place % UNEVENNESS.len()] * 1000)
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
pub(super) fn level_db(place: usize, count: usize, seed: u64) -> f64 {
    // Alone there is nothing to be louder than.
    if seed == 0 || count < 2 {
        return 0.0;
    }
    LEVEL * bell(&mut Random::new(seed_for(100 + place as i64, seed as i64)))
}
