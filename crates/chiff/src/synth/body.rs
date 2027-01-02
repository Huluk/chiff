//! A body for struck and plucked strings: a soundboard, a swell that
//! lets the tone build up, and a burst of noise at its start.

use core::f64::consts::PI;

use crate::random::{seed_for, seed_of};
use crate::signal::{from_db, rms_of};
use crate::synth::filters::{
    Angle, Biquad, butterworth, filter_all_in_place, filter_in_place, magnitude_at, resonator,
    response_on,
};
use crate::synth::let_go::Ringing;
use crate::synth::modal_string::{HIGHEST_PARTIAL, Modes};
use crate::synth::white_noise;
use crate::time::{Micros, samples_for};

/// Soundboard after Bank's parallel second-order filters: resonators of
/// constant quality [`Q`] next to the direct path. A second-order
/// high-pass at [`LOWEST`] Hz, and a low-pass where given, shape the
/// radiation; below [`LOWEST`] the board hardly radiates, so it has no
/// resonances there.
pub(crate) struct Soundboard {
    sample_rate: u32,
    pub(crate) resonators: Vec<Biquad>,
    filters: Vec<Biquad>,
}

const Q: f64 = 60.0;
const LOWEST: f64 = 160.0;

/// The resonances of a soundboard, in Hz and peak gain: drawn once, one in
/// each 120th of the octaves from [`LOWEST`] Hz to 10 kHz, its gain 0.25 to
/// 0.5 of either sign. The piano and the harpsichord are fitted with them.
pub(crate) const RESONANCES: &[(f64, f64)] = &[
    (161.08, -0.419),
    (169.37, 0.422),
    (171.90, 0.492),
    (181.23, -0.324),
    (185.33, 0.314),
    (193.36, 0.421),
    (199.14, -0.451),
    (209.33, -0.376),
    (216.26, 0.500),
    (224.34, -0.445),
    (229.16, 0.327),
    (236.12, 0.291),
    (244.94, -0.325),
    (256.61, -0.258),
    (266.73, 0.320),
    (273.63, -0.463),
    (283.36, -0.480),
    (290.39, 0.261),
    (304.12, 0.452),
    (311.58, -0.359),
    (326.78, -0.283),
    (337.64, -0.391),
    (351.54, 0.321),
    (357.87, 0.295),
    (371.55, -0.429),
    (387.16, 0.327),
    (400.98, 0.381),
    (410.38, 0.491),
    (434.12, 0.314),
    (436.80, 0.269),
    (460.82, -0.324),
    (472.38, -0.264),
    (489.03, -0.296),
    (500.45, 0.492),
    (522.76, -0.443),
    (549.41, -0.307),
    (555.10, -0.391),
    (592.18, 0.420),
    (612.26, -0.291),
    (633.78, -0.393),
    (646.65, -0.412),
    (661.70, 0.429),
    (684.84, 0.374),
    (705.64, -0.473),
    (729.37, 0.477),
    (761.36, 0.365),
    (792.11, 0.452),
    (831.83, -0.317),
    (861.25, -0.341),
    (890.27, 0.385),
    (921.10, 0.354),
    (950.78, -0.351),
    (981.09, 0.386),
    (1014.48, 0.434),
    (1039.43, 0.476),
    (1080.01, 0.265),
    (1128.11, -0.263),
    (1161.47, -0.485),
    (1184.54, -0.442),
    (1229.64, 0.383),
    (1284.75, 0.427),
    (1345.47, 0.497),
    (1401.00, -0.284),
    (1408.20, -0.289),
    (1489.09, -0.376),
    (1521.52, -0.476),
    (1567.12, -0.327),
    (1615.49, 0.325),
    (1704.34, -0.476),
    (1730.97, -0.432),
    (1838.92, -0.451),
    (1873.27, 0.483),
    (1964.32, -0.378),
    (2040.35, -0.346),
    (2098.54, 0.447),
    (2174.79, 0.285),
    (2232.63, -0.442),
    (2322.60, -0.365),
    (2396.95, -0.428),
    (2504.51, -0.398),
    (2586.70, 0.313),
    (2611.91, 0.357),
    (2723.65, -0.496),
    (2858.87, -0.272),
    (2917.68, -0.286),
    (3069.62, 0.276),
    (3172.49, 0.436),
    (3253.49, 0.280),
    (3408.31, -0.369),
    (3458.26, -0.382),
    (3557.57, 0.253),
    (3699.37, -0.347),
    (3832.48, 0.436),
    (4014.40, 0.474),
    (4188.56, -0.332),
    (4259.74, -0.432),
    (4411.11, 0.269),
    (4580.84, -0.478),
    (4822.28, 0.454),
    (4869.28, 0.349),
    (5190.83, 0.274),
    (5321.07, -0.298),
    (5498.83, -0.306),
    (5690.28, -0.284),
    (5839.42, 0.361),
    (6001.29, 0.316),
    (6371.86, 0.439),
    (6537.28, 0.316),
    (6684.67, -0.275),
    (6939.38, 0.305),
    (7198.35, -0.284),
    (7524.05, -0.299),
    (7830.84, -0.437),
    (7925.20, -0.378),
    (8381.87, 0.407),
    (8561.78, 0.399),
    (8956.26, 0.495),
    (9276.52, -0.452),
    (9506.12, 0.315),
    (9952.04, 0.371),
];

impl Soundboard {
    /// The board at `sample_rate` with a resonator for each of `resonances`,
    /// in Hz and peak gain, those below [`HIGHEST_PARTIAL`] of the rate kept, and a second-order
    /// low-pass at `low_pass` Hz, if given.
    pub(crate) fn new(
        sample_rate: u32,
        resonances: &[(f64, f64)],
        low_pass: Option<f64>,
    ) -> Soundboard {
        let rate = f64::from(sample_rate);
        let resonators = resonances
            .iter()
            .filter(|&&(hz, _)| hz < HIGHEST_PARTIAL * rate)
            .map(|&(hz, peak)| resonator(hz, hz / Q, sample_rate, Some(peak)))
            .collect();
        let mut filters = vec![butterworth(LOWEST, sample_rate, true)];
        filters.extend(low_pass.map(|hz| butterworth(hz, sample_rate, false)));
        Soundboard {
            sample_rate,
            resonators,
            filters,
        }
    }

    /// A board of `resonators` next to the direct path, with nothing to shape
    /// what it radiates.
    pub(crate) fn of(sample_rate: u32, resonators: Vec<Biquad>) -> Soundboard {
        Soundboard {
            sample_rate,
            resonators,
            filters: Vec::new(),
        }
    }

    /// Sound radiated by `start` on the bridge, then by `strings` ringing
    /// freely from its end on, each with the factor per sample by which it
    /// falls faster from sample `damped` on: `count` samples in all.
    pub(crate) fn radiate_ringing(
        &self,
        start: &[f64],
        strings: &[(Ringing, f64)],
        count: usize,
        damped: usize,
    ) -> Vec<f64> {
        let mut out = start.to_vec();
        let states = self.drive(start, &mut out);
        let span = 0..count - start.len();
        out.extend(Ringing::on(
            self,
            &states,
            strings,
            span,
            damped - start.len(),
        ));
        filter_all_in_place(&self.filters, &mut out);
        out
    }

    /// Sound radiated by `strings` ringing freely since sample 0 over the
    /// samples `span`, damped as in [`Soundboard::radiate_ringing`], the
    /// resonators having last put out `states` before sample 0; its filters
    /// silent before.
    pub(crate) fn radiate_from(
        &self,
        states: &[(f64, f64)],
        strings: &[(Ringing, f64)],
        span: core::ops::Range<usize>,
        damped: usize,
    ) -> Vec<f64> {
        let mut out = Ringing::on(self, states, strings, span, damped);
        filter_all_in_place(&self.filters, &mut out);
        out
    }

    /// Adds what each resonator gives driven by `force` from silence to
    /// `out`; returns its last two outputs.
    pub(crate) fn drive(&self, force: &[f64], out: &mut [f64]) -> Vec<(f64, f64)> {
        self.drive_on(&[], force, out)
    }

    /// The same, the resonators having last put out `states` before.
    pub(crate) fn drive_on(
        &self,
        states: &[(f64, f64)],
        force: &[f64],
        out: &mut [f64],
    ) -> Vec<(f64, f64)> {
        let mut drive = |(chunk, resonators): (usize, &[Biquad])| {
            let of = |f: fn(&Biquad) -> f64| -> [f64; 8] {
                core::array::from_fn(|j| resonators.get(j).map_or(0.0, f))
            };
            let (a1, a2, b0) = (of(|r| r.a1), of(|r| r.a2), of(|r| r.b0));
            let stood = |j: usize| states.get(8 * chunk + j).copied().unwrap_or((0.0, 0.0));
            let mut last: [f64; 8] = core::array::from_fn(|j| stood(j).0);
            let mut before: [f64; 8] = core::array::from_fn(|j| stood(j).1);
            for (&x, out) in force.iter().zip(&mut *out) {
                let y: [f64; 8] =
                    core::array::from_fn(|j| b0[j] * x - a1[j] * last[j] - a2[j] * before[j]);
                *out += ((y[0] + y[4]) + (y[2] + y[6])) + ((y[1] + y[5]) + (y[3] + y[7]));
                (last, before) = (y, last);
            }
            last.into_iter().zip(before).take(resonators.len())
        };
        let chunks = self.resonators.chunks(8).enumerate();
        chunks.flat_map(&mut drive).collect()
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
        (re * re + im * im).sqrt()
    }

    /// Halves in dB how far the resonances raise or lower the partials of
    /// `modes`, which they still ring through. Otherwise neighbouring notes
    /// jump in brightness and in the fundamental, as their partials meet
    /// or miss a resonance.
    pub(crate) fn even(&self, modes: &mut Modes) {
        let rate = f64::from(self.sample_rate);
        for k in 0..modes.len() {
            if modes.hz[k] < HIGHEST_PARTIAL * rate {
                modes.bridge[k] /= self.resonance_at(modes.hz[k]).sqrt();
            }
        }
    }

    /// [`Soundboard::even`], but takes all of it off the fundamental: where
    /// the few partials of a high note stand about as strong, one that meets
    /// the gap between two resonances gives its place to the next.
    pub(crate) fn even_fundamental(&self, modes: &mut Modes) {
        self.even(modes);
        if let Some(&hz) = modes.hz.first() {
            modes.bridge[0] /= self.resonance_at(hz).sqrt();
        }
    }

    /// Sound radiated by `force` on the bridge.
    pub(crate) fn radiate(&self, force: &[f64]) -> Vec<f64> {
        let mut out = force.to_vec();
        self.drive(force, &mut out);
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
        let rise = 0.5 - 0.5 * (PI * i as f64 / length as f64).cos();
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
#[derive(Clone, Copy)]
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
        let falls = (-1.0 / (time * sample_rate)).exp();
        let mut left = 1.0;
        for (i, value) in noise.iter_mut().enumerate() {
            let i = i as f64;
            *value *= left * if i < rise { i / rise } else { 1.0 };
            left *= falls;
        }
        let dull = butterworth(self.highest, rate, false);
        filter_all_in_place(
            &[butterworth(self.lowest, rate, true), dull, dull],
            &mut noise,
        );
        noise
    }
}
