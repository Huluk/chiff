//! A body for struck and plucked strings: a soundboard, a swell that
//! lets the tone build up, and a burst of noise at its start.

use core::f64::consts::PI;

use crate::math;
use crate::random::{Random, seed_for, seed_of};
use crate::signal::{from_db, rms_of};
use crate::synth::filters::{
    Angle, Biquad, butterworth, filter_all_in_place, filter_in_place, magnitude_at, resonator,
    response_on,
};
use crate::synth::modal_string::{HIGHEST_PARTIAL, Modes, resonate_from};
use crate::synth::white_noise;
use crate::time::{Micros, samples_for};

/// Soundboard after Bank's parallel second-order filters: up to a given
/// number of resonators near log-spaced frequencies from [`LOWEST`] Hz
/// to 10 kHz, with constant quality [`Q`] and peak gains of random sign
/// up to [`RESONANCE`], next to the direct path. A second-order
/// high-pass at [`LOWEST`] Hz, and a low-pass where given, shape the
/// radiation; below [`LOWEST`] the board hardly radiates, so it has no
/// resonances there.
pub(crate) struct Soundboard {
    sample_rate: u32,
    pub(crate) resonators: Vec<Biquad>,
    filters: Vec<Biquad>,
    /// Whether the board is silent once its resonators have died away
    /// ([`Soundboard::ending`]), rather than going on to the bit.
    ends: bool,
}

const Q: f64 = 60.0;
const RESONANCE: f64 = 0.5;
const LOWEST: f64 = 160.0;

impl Soundboard {
    /// The board at `sample_rate` with `count` resonators placed, those
    /// below [`HIGHEST_PARTIAL`] of the rate kept, and a second-order
    /// low-pass at `low_pass` Hz, if given.
    pub(crate) fn new(sample_rate: u32, count: u32, low_pass: Option<f64>) -> Soundboard {
        let rate = f64::from(sample_rate);
        let mut random = Random::new(5);
        let mut resonators = Vec::new();
        for j in 0..count {
            let place = (f64::from(j) + random.next_double()) / f64::from(count);
            let hz = LOWEST * math::pow(10_000.0 / LOWEST, place);
            let size = RESONANCE * (0.5 + 0.5 * random.next_double());
            let peak = size * if random.next_bool() { 1.0 } else { -1.0 };
            if hz < HIGHEST_PARTIAL * rate {
                resonators.push(resonator(hz, hz / Q, sample_rate, Some(peak)));
            }
        }
        let mut filters = vec![butterworth(LOWEST, sample_rate, true)];
        filters.extend(low_pass.map(|hz| butterworth(hz, sample_rate, false)));
        Soundboard {
            sample_rate,
            resonators,
            filters,
            ends: false,
        }
    }

    /// A board of `resonators` next to the direct path, with nothing to shape
    /// what it radiates.
    pub(crate) fn of(sample_rate: u32, resonators: Vec<Biquad>) -> Soundboard {
        Soundboard {
            sample_rate,
            resonators,
            filters: Vec::new(),
            ends: false,
        }
    }

    /// The board, silent once its resonators have died away after the
    /// force on it. Otherwise it goes on in numbers so small that a
    /// processor takes many times as long over each: far below anything
    /// heard, but all that is left of a note that has died away.
    pub(crate) fn ending(self) -> Soundboard {
        Soundboard { ends: true, ..self }
    }

    /// The last two outputs of each resonator driven by `force` from
    /// silence.
    pub(crate) fn states_after(&self, force: &[f64]) -> Vec<(f64, f64)> {
        let after = |resonators: &[Biquad]| {
            let of = |f: fn(&Biquad) -> f64| -> [f64; 8] {
                core::array::from_fn(|j| resonators.get(j).map_or(0.0, f))
            };
            let (a1, a2, b0) = (of(|r| r.a1), of(|r| r.a2), of(|r| r.b0));
            let (mut last, mut before) = ([0.0; 8], [0.0; 8]);
            for &x in force {
                let y = core::array::from_fn(|j| b0[j] * x - a1[j] * last[j] - a2[j] * before[j]);
                (last, before) = (y, last);
            }
            last.into_iter().zip(before).take(resonators.len())
        };
        self.resonators.chunks(8).flat_map(after).collect()
    }

    /// Magnitude of the response at `hz`.
    pub(crate) fn gain_at(&self, hz: f64) -> f64 {
        let mut gain = self.resonance_at(hz);
        for &filter in &self.filters {
            gain *= magnitude_at(filter, hz, self.sample_rate);
        }
        gain
    }

    /// Magnitude of the resonances with the direct path at `hz`, without
    /// the filters.
    fn resonance_at(&self, hz: f64) -> f64 {
        let (mut re, mut im) = (1.0, 0.0);
        let angle = Angle::at(hz, self.sample_rate);
        for &r in &self.resonators {
            let (r_re, r_im) = response_on(r, angle);
            re += r_re;
            im += r_im;
        }
        math::sqrt(re * re + im * im)
    }

    /// Halves in dB how far the resonances raise or lower the partials of
    /// `modes`, which they still ring through. Otherwise neighbouring notes
    /// jump in brightness and in the fundamental, as their partials meet
    /// or miss a resonance.
    pub(crate) fn even(&self, modes: &mut Modes) {
        let rate = f64::from(self.sample_rate);
        for k in 0..modes.len() {
            if modes.hz[k] < HIGHEST_PARTIAL * rate {
                modes.bridge[k] /= math::sqrt(self.resonance_at(modes.hz[k]));
            }
        }
    }

    /// [`Soundboard::even`], but takes all of it off the fundamental: where
    /// the few partials of a high note stand about as strong, one that meets
    /// the gap between two resonances gives its place to the next.
    pub(crate) fn even_fundamental(&self, modes: &mut Modes) {
        self.even(modes);
        if let Some(&hz) = modes.hz.first() {
            modes.bridge[0] /= math::sqrt(self.resonance_at(hz));
        }
    }

    /// Sound radiated by `force` on the bridge.
    pub(crate) fn radiate(&self, force: &[f64]) -> Vec<f64> {
        self.radiate_from(force, &[])
    }

    /// [`Soundboard::radiate`], its resonators sounding already, each
    /// from its last two outputs in `states`; its filters silent before.
    pub(crate) fn radiate_from(&self, force: &[f64], states: &[(f64, f64)]) -> Vec<f64> {
        let column = |of: fn(&Biquad) -> f64| self.resonators.iter().map(of).collect::<Vec<f64>>();
        let mut out = force.to_vec();
        let direct = vec![1.0; self.resonators.len()];
        resonate_from(
            force,
            &mut out,
            &column(|r| r.a1),
            &column(|r| r.a2),
            &column(|r| r.b0),
            &direct,
            0,
            states,
            self.ends,
        );
        filter_all_in_place(&self.filters, &mut out);
        out
    }
}

/// Lets `sound` at `rate` swell in: it starts at `from` of its level
/// and reaches it over `time` along a raised cosine. Where `above` is
/// given, only the part below `above` Hz swells; the part above starts
/// at once.
pub(crate) fn swell_in(sound: &mut [f64], rate: u32, time: Micros, from: f64, above: Option<f64>) {
    let length = sound.len().min(samples_for(time, rate) as usize);
    if length == 0 {
        return;
    }
    let high = match above {
        Some(hz) => {
            let mut high = sound[..length].to_vec();
            filter_in_place(butterworth(hz, rate, true), &mut high);
            high
        }
        None => vec![0.0; length],
    };
    for (i, value) in sound[..length].iter_mut().enumerate() {
        let rise = 0.5 - 0.5 * math::cos(PI * i as f64 / length as f64);
        *value = high[i] + (*value - high[i]) * (from + (1.0 - from) * rise);
    }
}

/// The root mean square of the first 0.3 s of `sound` at `rate`.
pub(crate) fn loud_of(sound: &[f64], rate: u32) -> f64 {
    rms_of(sound, (0.3 * f64::from(rate)).round() as usize)
}

/// A burst of noise at the start of a note: from [`Burst::lowest`] to
/// [`Burst::highest`] Hz, falling by 24 dB per octave above, rising
/// within 1 ms and fading with a time constant of [`Burst::fade`].
pub(crate) struct Burst {
    pub(crate) lowest: f64,
    pub(crate) highest: f64,
    pub(crate) fade: Micros,
}

impl Burst {
    /// The burst for the start of `sound`, a note at `frequency` at
    /// `rate`, and the gain that puts its first 30 ms `level` dB below
    /// the first 0.3 s of `sound`. The noise differs from pitch to pitch
    /// and from seed to seed; seed 0 gives the noise of the pitch alone.
    pub(crate) fn noise(
        &self,
        sound: &[f64],
        frequency: f64,
        seed: u64,
        rate: u32,
        level: f64,
    ) -> (Vec<f64>, f64) {
        let noise = self.unlevelled(sound.len(), frequency, seed, rate);
        let gain = Burst::gain(&noise, loud_of(sound, rate), rate, level);
        (noise, gain)
    }

    /// The gain that puts the first 30 ms of `noise`, a burst before its
    /// gain, `level` dB below a note of `loud` ([`loud_of`]).
    pub(crate) fn gain(noise: &[f64], loud: f64, rate: u32, level: f64) -> f64 {
        let first = rms_of(noise, (0.03 * f64::from(rate)).round() as usize);
        // A burst of a sample or two is silent.
        if first > 0.0 {
            from_db(-level) * loud / first
        } else {
            0.0
        }
    }

    /// How many samples it lasts at `rate`.
    pub(crate) fn samples(&self, rate: u32) -> usize {
        (8.0 * (self.fade.0 as f64 / 1e6) * f64::from(rate)).round() as usize
    }

    /// The burst before its gain, as [`Burst::noise`] gives it for a sound
    /// of `samples`: one for more samples starts the same.
    pub(crate) fn unlevelled(
        &self,
        samples: usize,
        frequency: f64,
        seed: u64,
        rate: u32,
    ) -> Vec<f64> {
        let sample_rate = f64::from(rate);
        let time = self.fade.0 as f64 / 1e6;
        let length = samples.min(self.samples(rate));
        let rise = sample_rate / 1000.0;
        let mut noise = white_noise(length, seed_for(seed_of(frequency), seed as i64));
        for (i, value) in noise.iter_mut().enumerate() {
            let i = i as f64;
            *value *= math::exp(-i / (time * sample_rate)) * if i < rise { i / rise } else { 1.0 };
        }
        let dull = butterworth(self.highest, rate, false);
        filter_all_in_place(
            &[butterworth(self.lowest, rate, true), dull, dull],
            &mut noise,
        );
        noise
    }
}
