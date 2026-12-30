//! How a hand crosses the strings: when each sounds and how strongly.

use core::f64::consts::PI;

use crate::instrument::GuitarAttack;
use crate::random::{Random, seed_for};
use crate::sound::{Direction, pitch_order};
use crate::time::Micros;

use super::kinds::GuitarString;

/// Time in ms from one string to the next as a pick sweeps down across
/// them, from the first pair on: midway, in proportion, between the medians
/// of 52 chords of four to six strings by one player (NoiseCollector) and
/// of 811 down-strokes by six others (GuitarSet).
const PICK_GAPS: [f64; 5] = [11.5, 9.0, 8.5, 8.5, 6.5];

/// The same as a thumb brushes across them. A guess by ear: no recording
/// labelled as a strum with the fingers was at hand.
const THUMB_GAPS: [f64; 5] = [20.0; 5];

/// An up-stroke's gaps against a down-stroke's: 163 up-strokes of GuitarSet
/// take 6.6 ms from string to string, its down-strokes 8.4.
const UP: f64 = 0.8;

/// How much faster in octaves a stroke is per unit of emphasis. In GuitarSet
/// a stroke 1 dB stronger is 0.025 octaves faster (median of 31 takes), and
/// the strongest lie some 8 dB above the middle.
const HASTE: f64 = 0.2;

/// How far strokes differ, one standard deviation each: the whole stroke's
/// speed and each gap in octaves, each string's level in dB, and where the
/// hand strikes, as a share of its distance from the bridge. The first three
/// from the same recordings, less what their players' tempo adds; the last
/// a guess.
const SPEED: f64 = 0.22;
const GAP: f64 = 0.25;
const LEVEL: f64 = 1.8;
const PLACE: f64 = 0.07;

/// What the seed draws for one string of a stroke, or a note alone; seed 0
/// the middle of each.
#[derive(Clone, Copy)]
pub(super) struct Drawn {
    /// Its level in dB.
    pub(super) level: f64,
    /// Where it is plucked, against the usual distance from the bridge.
    pub(super) place: f64,
}

pub(super) fn drawn(string: usize, seed: u64) -> Drawn {
    if seed == 0 {
        return Drawn {
            level: 0.0,
            place: 1.0,
        };
    }
    let mut hand = Random::new(seed_for(-1, seed as i64));
    let mut own = Random::new(seed_for(100 + string as i64, seed as i64));
    Drawn {
        level: LEVEL * bell(&mut own),
        place: 1.0 + PLACE * bell(&mut hand) + 0.5 * PLACE * bell(&mut own),
    }
}

/// When each string at `hz` starts as `attack` strokes them in
/// `direction` with `seed`, in the order of `hz`; `emphasis` their mean.
pub(super) fn offsets(
    attack: GuitarAttack,
    hz: &[f64],
    direction: Direction,
    emphasis: f64,
    seed: u64,
) -> Vec<Micros> {
    let gaps = match attack {
        GuitarAttack::Pick => PICK_GAPS,
        GuitarAttack::Finger => THUMB_GAPS,
    };
    let mut random = Random::new(seed_for(-2, seed as i64));
    let mut varied = |by: f64| {
        if seed == 0 {
            1.0
        } else {
            2f64.powf(by * bell(&mut random))
        }
    };
    let speed = varied(SPEED) * 2f64.powf(-HASTE * emphasis);
    let mut order = pitch_order(hz);
    let turn = match direction {
        Direction::Rising => 1.0,
        Direction::Falling => {
            order.reverse();
            UP
        }
    };
    let mut offsets = vec![Micros(0); hz.len()];
    let mut ms: f64 = 0.0;
    for (i, &note) in order.iter().enumerate() {
        offsets[note] = Micros((1000.0 * ms).round() as i64);
        ms += gaps[i.min(gaps.len() - 1)] * speed * turn * varied(GAP);
    }
    offsets
}

/// The fewest notes a hand grips as a whole, across strings next to each other.
const GRIP: usize = 4;

/// The frets a hand reaches from its first finger's on, and the highest it holds
/// beside an open string.
const REACH: f64 = 3.0;
const BESIDE_OPEN: f64 = 5.0;

/// The string each of `keys` is played on, by its place in `strings`: as
/// [`lowest_on_the_neck`] says, unless that skips a string a hand gripping the
/// chord would not.
pub(super) fn strings_of(keys: &[f64], strings: &[GuitarString; 6]) -> Vec<usize> {
    let lowest = lowest_on_the_neck(keys, strings);
    let order = pitch_order(keys);
    let skipped = |on: &[usize]| match (order.first(), order.last()) {
        (Some(&low), Some(&high)) => (on[high] + 1).saturating_sub(on[low] + order.len()),
        _ => 0,
    };
    let count = keys.len();
    if !(GRIP..=strings.len()).contains(&count) || skipped(&lowest) == 0 {
        return lowest;
    }
    // Each way to leave strings out, one bit a string.
    let ways = (0u32..1 << strings.len()).filter(|way| way.count_ones() as usize == count);
    let grips = ways.filter_map(|way| {
        let mut on = vec![0; count];
        let struck = (0..strings.len()).filter(|string| way >> string & 1 == 1);
        for (&note, string) in order.iter().zip(struck) {
            on[note] = string;
        }
        let fret = |note: usize| (keys[note] - strings[on[note]].open).round();
        let frets: Vec<f64> = (0..count).map(fret).collect();
        is_held(&frets).then(|| (skipped(&on), frets.iter().sum::<f64>(), on))
    });
    grips
        .filter(|grip| grip.0 < skipped(&lowest))
        .min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
        .map_or(lowest, |grip| grip.2)
}

/// Whether a hand can hold `frets`, 0 an open string.
fn is_held(frets: &[f64]) -> bool {
    let held = || frets.iter().copied().filter(|&fret| fret > 0.0);
    let highest = held().fold(0.0, f64::max);
    let first = held().fold(f64::INFINITY, f64::min);
    let open = frets.contains(&0.0);
    frets.iter().all(|&fret| fret >= 0.0)
        && highest <= first + REACH
        && !(open && highest > BESIDE_OPEN)
}

/// From the highest of `keys` down, each on the string where it lies lowest on the
/// neck, or the next lower one if a higher note has that. With more notes
/// than strings are left, the lowest share the lowest.
fn lowest_on_the_neck(keys: &[f64], strings: &[GuitarString; 6]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..keys.len()).collect();
    order.sort_by(|&a, &b| keys[b].total_cmp(&keys[a]));
    let mut on = vec![0; keys.len()];
    let mut free = strings.len();
    for note in order {
        let lowest = strings.partition_point(|s| s.open <= keys[note] + 0.5);
        on[note] = lowest.min(free).saturating_sub(1);
        free = on[note];
    }
    on
}

/// A number from a bell curve of standard deviation 1, drawn again beyond 2.
fn bell(random: &mut Random) -> f64 {
    loop {
        let (a, b) = (1.0 - random.next_double(), random.next_double());
        let value = (-2.0 * a.ln()).sqrt() * (2.0 * PI * b).cos();
        if value.abs() <= 2.0 {
            return value;
        }
    }
}
