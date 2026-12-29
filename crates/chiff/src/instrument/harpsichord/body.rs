//! The harpsichord's body: its soundboard, the swell of the plucked tone
//! and the thud of key and jack.

use crate::synth::body::{self, Burst, RESONANCES, Soundboard};
use crate::time::Micros;

/// The soundboard with its [`RESONANCES`] and no low-pass.
pub(super) fn soundboard(sample_rate: u32) -> Soundboard {
    Soundboard::new(sample_rate, RESONANCES, None)
}

/// The board without resonances: the direct path and the high-pass,
/// for partials above them.
pub(super) fn direct(sample_rate: u32) -> Soundboard {
    Soundboard::new(sample_rate, &[], None)
}

/// Share of its level at which the body of the plucked tone starts,
/// −20 dB.
const SWELL_FROM: f64 = 0.1;

/// Hz above which the click of the quill starts at once, not swelling.
const SWELL_ABOVE: f64 = 2000.0;

/// Lets `sound` at `rate` swell in below [`SWELL_ABOVE`]: that part
/// starts at [`SWELL_FROM`] of its level and reaches it over `time` along
/// a raised cosine; the part above starts at once.
pub(super) fn swell_in(sound: &mut [f64], rate: u32, time: Micros) {
    body::swell_in(sound, rate, time, SWELL_FROM, Some(SWELL_ABOVE));
}

/// The thud of key and jack: noise from 25 to 500 Hz. How fast it fades is
/// chosen by ear next to the Italian harpsichord of VCSL (Versilian Studios,
/// CC0), whose thud fades fastest, see `tuning/harpsichord`.
pub(super) const THUD: Burst = Burst {
    lowest: 25.0,
    highest: 500.0,
    fade: Micros(52_000),
};

/// Adds the thud of key and jack to the start of `sound`, a note at
/// `frequency` at `rate`: [`THUD`], over its first 30 ms `level` dB
/// below the first 0.3 s of `sound`. The noise differs from pitch to
/// pitch and from seed to seed; at seed 0 it is Tontreffer's, which has
/// no seed. A note of one sample has no thud. Returns the noise's gain, 0
/// without one.
pub(super) fn add_thud(sound: &mut [f64], frequency: f64, seed: u64, rate: u32, level: f64) -> f64 {
    let (noise, gain) = THUD.noise(sound, frequency, seed, rate, level);
    if !gain.is_finite() {
        return 0.0;
    }
    for (value, &thud) in sound.iter_mut().zip(&noise) {
        *value += gain * thud;
    }
    gain
}
