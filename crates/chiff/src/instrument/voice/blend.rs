//! How a voice sings among others: Tontreffer's `singInChoir`,
//! `ChoirBlend` and `inRoom` (`lib/synth/choir.dart` at 9c4d57a1d), for
//! one voice; who sings which note stays with the caller.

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

/// The cents a vibrato share is judged in against [`SWING_CAP`]: the
/// default depth, whatever the singer's own (Tontreffer's setting).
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
pub(super) fn tail(voice: &Voice, rate: u32) -> usize {
    match voice.blend {
        VoiceBlend::Alone => 0,
        VoiceBlend::Lead | VoiceBlend::Among => samples_for(LATEST, rate) as usize,
    }
}

/// `out` from `start` heard in a room of its own drawn from `seed`:
/// [`REFLECTIONS`] copies of it, later ones quieter, dulled, added; it
/// grows by [`LATEST`] at `rate`. `wet` is scratch.
pub(super) fn in_room(out: &mut Vec<f32>, start: usize, seed: i64, rate: u32, wet: &mut Vec<f64>) {
    let length = out.len() - start;
    let tail = samples_for(LATEST, rate) as usize;
    wet.clear();
    wet.resize(length + tail, 0.0);
    // parity: 108
    let mut random = Random::new(seed_for(41, seed));
    let dry = &out[start..];
    for _ in 0..REFLECTIONS {
        let share = random.next_double();
        let delay = ((f64::from(rate) * (EARLIEST + SPREAD * share)).round() as usize).min(tail);
        let sign = if random.next_bool() { 1.0 } else { -1.0 };
        let gain = from_db(QUIETEST_DB - QUIETER_DB * share) * sign;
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
