//! How a voice sings among others: Tontreffer's `singInChoir`,
//! `ChoirBlend` and `inRoom` (`lib/synth/choir.dart` at 9c4d57a1d), for
//! one voice; who sings which note stays with the caller.

use core::f64::consts::PI;

use super::onset::Take;
use super::{Voice, VoiceBlend};
use crate::math;
use crate::random::{Random, seed_for};
use crate::signal::from_db;
use crate::synth::filters::{filter_in_place, one_pole_low_pass};
use crate::time::{Micros, samples_for};

/// Factor on the vibrato, and on the approach, of a voice among others.
const SWING: f64 = 0.6;

/// The most the vibrato swings among others, in cents of a share of
/// [`SETTING`]: further, a chord of women's voices wavers.
const SWING_CAP: f64 = 35.0;

/// The cents a vibrato share is judged in against [`SWING_CAP`], whatever
/// the singer's depth (Tontreffer's strong vibrato).
const SETTING: f64 = 70.0;

/// Cents by which a voice among others sings off its pitch at most.
const SCATTER: f64 = 8.0;

/// The room's early reflections: this many, from 8 ms late, 6 dB quieter,
/// to 50 ms late, 16 dB quieter, some inverted, dulled above 5 kHz.
const REFLECTIONS: usize = 6;
const EARLIEST: f64 = 0.008;
const SPREAD: f64 = 0.042;
const LATEST: Micros = Micros(50_000);
const QUIETEST_DB: f64 = -6.0;
const QUIETER_DB: f64 = 10.0;
const DULL_HZ: f64 = 5000.0;

/// How many rooms a voice may draw to find one that keeps its fundamental,
/// and how far around a pitch, in cents, that is judged.
const ROOMS: usize = 64;
const AROUND: [f64; 7] = [-12.0, -8.0, -4.0, 0.0, 4.0, 8.0, 12.0];

/// How a voice's blend changes its note: its pitch by `ratio`, its
/// vibrato by `swing`, its approach by `slide`, heard through a room
/// of its own if `room`.
pub(super) struct Blending {
    pub(super) ratio: Option<f64>,
    pub(super) swing: f64,
    pub(super) slide: f64,
    pub(super) room: bool,
}

impl Blending {
    /// The blending of `voice` in `take`.
    pub(super) fn of(voice: &Voice, take: &Take) -> Blending {
        let swing = swing_for(voice.vibrato);
        match voice.blend {
            VoiceBlend::Alone => Blending {
                ratio: None,
                swing: 1.0,
                slide: 1.0,
                room: false,
            },
            VoiceBlend::Lead => Blending {
                ratio: None,
                swing,
                slide: 1.0,
                room: true,
            },
            VoiceBlend::Among => Blending {
                // parity: 7
                ratio: Some(math::pow(2.0, SCATTER * take.detune / 1200.0)),
                swing,
                slide: SWING,
                room: true,
            },
        }
    }
}

/// The factor on a vibrato of `share` among others: [`SWING`], or less
/// where that would swing further than [`SWING_CAP`].
fn swing_for(share: f64) -> f64 {
    let cents = share * SETTING;
    if cents * SWING > SWING_CAP {
        SWING_CAP / cents
    } else {
        SWING
    }
}

/// How many samples longer at `rate` the room makes a sound of `voice`.
pub(crate) fn tail(voice: &Voice, rate: u32) -> usize {
    match voice.blend {
        VoiceBlend::Alone => 0,
        VoiceBlend::Lead | VoiceBlend::Among => samples_for(LATEST, rate) as usize,
    }
}

/// An early reflection: how late, in seconds, and its gain.
type Reflection = (f64, f64);

/// The room drawn from `seed` for a line of `pitches` in Hz: the first of
/// up to [`ROOMS`] whose reflections leave the fundamental of each at
/// `least_db` or more of its level alone, else the one that comes nearest.
fn room_for(seed: i64, pitches: &[f64], least_db: f64) -> [Reflection; REFLECTIONS] {
    let mut random = Random::new(seed_for(41, seed));
    let mut draw = || {
        core::array::from_fn(|_| {
            let share = random.next_double();
            let sign = if random.next_bool() { 1.0 } else { -1.0 };
            let gain = from_db(QUIETEST_DB - QUIETER_DB * share) * sign;
            (EARLIEST + SPREAD * share, gain)
        })
    };
    let least = math::pow(10.0, least_db / 10.0);
    let mut best = draw();
    let mut kept = kept_of(&best, pitches, 0.0);
    for _ in 1..ROOMS {
        if kept >= least {
            break;
        }
        let room = draw();
        let keeps = kept_of(&room, pitches, kept);
        if keeps > kept {
            (best, kept) = (room, keeps);
        }
    }
    best
}

/// The least share of its power alone that the fundamental of any of
/// `pitches` keeps in `room`, each judged [`AROUND`] it; stops at a pitch
/// that keeps no more than `enough`.
fn kept_of(room: &[Reflection], pitches: &[f64], enough: f64) -> f64 {
    let mut least = f64::INFINITY;
    for &hz in pitches {
        let mut power = 0.0;
        for cents in AROUND {
            let turn = 2.0 * PI * hz * math::pow(2.0, cents / 1200.0);
            let (mut re, mut im) = (1.0, 0.0);
            for &(late, gain) in room {
                re += gain * math::cos(turn * late);
                im += gain * math::sin(turn * late);
            }
            power += re * re + im * im;
        }
        least = math::min(least, power / AROUND.len() as f64);
        if least <= enough {
            break;
        }
    }
    least
}

/// `out` from `start`, a line of `pitches` in Hz, heard in a room of its
/// own drawn from `seed` that keeps their fundamentals ([`room_for`]):
/// [`REFLECTIONS`] copies of it, later ones quieter, dulled, added; it
/// grows by [`LATEST`] at `rate`. `wet` is scratch.
pub(super) fn in_room(
    out: &mut Vec<f32>,
    start: usize,
    pitches: &[f64],
    least_db: f64,
    seed: i64,
    rate: u32,
    wet: &mut Vec<f64>,
) {
    let length = out.len() - start;
    let tail = samples_for(LATEST, rate) as usize;
    wet.clear();
    wet.resize(length + tail, 0.0);
    // parity: 108
    let dry = &out[start..];
    for (late, gain) in room_for(seed, pitches, least_db) {
        let delay = ((f64::from(rate) * late).round() as usize).min(tail);
        for (value, &sample) in wet[delay..].iter_mut().zip(dry) {
            *value += gain * f64::from(sample);
        }
    }
    filter_in_place(one_pole_low_pass(DULL_HZ, rate), wet);
    out.resize(start + length + tail, 0.0);
    for (sample, value) in out[start..].iter_mut().zip(wet.iter()) {
        // parity: 5
        *sample = (value + f64::from(*sample)) as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hz(key: i32) -> f64 {
        440.0 * math::pow(2.0, f64::from(key - 69) / 12.0)
    }

    #[test]
    fn a_room_keeps_the_fundamental_of_every_note() {
        let least = math::pow(10.0, -6.0 / 10.0);
        let mut redrawn = 0;
        for seed in 0..50 {
            for key in 36..=84 {
                let pitch = [hz(key)];
                let first = room_for(seed, &pitch, f64::NEG_INFINITY);
                let room = room_for(seed, &pitch, -6.0);
                assert!(kept_of(&room, &pitch, 0.0) >= least, "{seed} {key}");
                redrawn += u32::from(first != room);
            }
            let line: Vec<f64> = [60, 62, 64, 65, 67].map(hz).to_vec();
            let room = room_for(seed, &line, -6.0);
            assert!(kept_of(&room, &line, 0.0) >= least, "{seed}");
        }
        assert!(redrawn > 0);
    }

    #[test]
    fn a_line_no_room_suits_still_gets_the_best() {
        let line: Vec<f64> = (36..=96).map(hz).collect();
        let first = room_for(1, &line, f64::NEG_INFINITY);
        let best = room_for(1, &line, -6.0);
        assert!(kept_of(&best, &line, 0.0) >= kept_of(&first, &line, 0.0));
    }
}
