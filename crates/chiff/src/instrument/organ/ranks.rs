//! The ranks of pipes behind the stops, and how they are tuned for a key.

use super::{Organ, OrganStop, Registration};
use crate::math::note_of;
use crate::random::{Random, seed_for, seed_of};

/// A rank of pipes: `footage` feet long, sounding 8 / `footage` times
/// the key's pitch, from the key `breaks_from` on, if any, an octave
/// lower.
pub(crate) struct Rank {
    pub(super) footage: f64,
    breaks_from: Option<i32>,
}

const fn rank(footage: f64, breaks_from: Option<i32>) -> Rank {
    Rank {
        footage,
        breaks_from,
    }
}

impl OrganStop {
    pub(crate) const fn ranks(self) -> &'static [Rank] {
        const SIXTEEN: &[Rank] = &[rank(16.0, None)];
        const EIGHT: &[Rank] = &[rank(8.0, None)];
        const FOUR: &[Rank] = &[rank(4.0, None)];
        const QUINT: &[Rank] = &[rank(8.0 / 3.0, None)];
        const TWO: &[Rank] = &[rank(2.0, Some(73))];
        const MIXTURE: &[Rank] = &[
            rank(4.0 / 3.0, Some(84)),
            rank(1.0, Some(72)),
            rank(2.0 / 3.0, Some(79)),
            rank(1.0 / 2.0, Some(67)),
        ];
        match self {
            OrganStop::Gedackt8
            | OrganStop::Principal8
            | OrganStop::Trumpet8
            | OrganStop::Oboe8
            | OrganStop::Krummhorn8 => EIGHT,
            OrganStop::Bourdon16 => SIXTEEN,
            OrganStop::Octave4 | OrganStop::Flute4 => FOUR,
            OrganStop::Quint2_2_3 => QUINT,
            OrganStop::Superoctave2 => TWO,
            OrganStop::MixtureIV => MIXTURE,
        }
    }

    pub(super) const fn index(self) -> usize {
        self as usize
    }
}

/// A rank of a registration as tuned for a key: its stop, its index in
/// the stop, its place among all ranks, the ratio of its pitch to the
/// key's and its phase.
pub(super) struct Tuned {
    pub(super) stop: OrganStop,
    pub(super) index: usize,
    pub(super) place: i64,
    pub(super) ratio: f64,
    pub(super) phase: f64,
}

/// The ranks of `registration` at `key` (see [`key_of`]), drawn for
/// `note`, the pitch's seed, in the order they sound in the tone.
pub(super) fn tune(registration: Registration, key: f64, note: i64) -> Vec<Tuned> {
    let exact = exact_rank(registration);
    let mut unisons: Vec<(f64, f64, f64)> = Vec::new();
    let mut ranks = Vec::new();
    for stop in registration.stops() {
        for (index, rank) in stop.ranks().iter().enumerate() {
            let first = exact == (stop, index);
            let place = (8 * stop.index() + index) as i64;
            let mut random = Random::new(seed_for(place, note));
            let off = if first {
                0.0
            } else {
                let sign = if random.next_bool() { 1.0 } else { -1.0 };
                sign * (1.0 + random.next_double())
            };
            let turned = if first {
                0.0
            } else {
                random.next_double() * 2.0 * core::f64::consts::PI
            };
            let unison = unisons
                .iter()
                .find(|(footage, ..)| *footage == rank.footage);
            let (cents, phase) = match unison {
                None => (off, turned),
                Some(&(_, cents, phase)) => (cents + off / 4.0, phase),
            };
            if unison.is_none() {
                unisons.push((rank.footage, cents, phase));
            }
            let footage = match rank.breaks_from {
                Some(from) if key > f64::from(from) - 0.5 => 2.0 * rank.footage,
                _ => rank.footage,
            };
            ranks.push(Tuned {
                stop,
                index,
                place,
                ratio: 8.0 / footage * 2f64.powf(cents / 1200.0),
                phase,
            });
        }
    }
    ranks
}

/// The rank of `registration` that sounds the pitch exactly: the first of
/// the longest footage, in the order the stops are drawn.
fn exact_rank(registration: Registration) -> (OrganStop, usize) {
    let mut exact = (OrganStop::Gedackt8, usize::MAX);
    let mut longest = 0.0;
    for stop in registration.stops() {
        for (index, rank) in stop.ranks().iter().enumerate() {
            if rank.footage > longest {
                longest = rank.footage;
                exact = (stop, index);
            }
        }
    }
    exact
}

/// Whether a note of `registration` at `hz`, finite, played on `key`
/// (see [`key_of`]), sounds at `rate`: whether the first partial of one
/// of its ranks lies below half of it.
pub(crate) fn sounds(registration: Registration, hz: f64, key: Option<u8>, rate: u32) -> bool {
    tune(registration, key_of(hz, key), seed_of(hz))
        .iter()
        .any(|tuned| hz * tuned.ratio < f64::from(rate) / 2.0)
}

/// The place on the MIDI axis the organ's data by key is read at, for a
/// note at `hz` played on `key`: the key; without one, `hz`'s place.
/// A key outside [`Organ::COMPASS`] is read at its edge key.
pub(crate) fn key_of(hz: f64, key: Option<u8>) -> f64 {
    let (low, high) = (*Organ::COMPASS.start(), *Organ::COMPASS.end());
    if let Some(key) = key {
        return f64::from(key.clamp(low, high));
    }
    let note = note_of(hz);
    if note < f64::from(low) - 0.5 {
        f64::from(low)
    } else if note >= f64::from(high) + 0.5 {
        f64::from(high)
    } else {
        note
    }
}
