//! The cello's wood: the resonances its strings sound through.

use crate::random::Random;
use crate::synth::filters::{Angle, Biquad, response_on};
use core::f64::consts::PI;

/// A resonance of the wood: its Hz, its quality, and what it answers in phase
/// with the string and a quarter of a period off.
pub(super) type Mode = (f64, f64, f64, f64);

/// The wood of the cello of the University of Iowa recordings (made in an
/// anechoic chamber, so without a room), as the bridge drives it: the air in
/// the body at 95 Hz, the plates around 200 and 290, a strong one at 420, then
/// ever closer ones up to 2.5 kHz, from where it falls by some 12 dB per octave.
/// Fitted to what 228 notes on four strings (mf and ff) share by frequency,
/// whichever harmonic of whichever note falls there.
pub(super) const MODES: &[Mode] = &[
    (94.8, 12.9, -1.731, -0.185),
    (131.3, 24.5, 0.228, 0.261),
    (150.7, 9.4, 0.429, 0.369),
    (194.8, 7.7, 0.540, 2.698),
    (281.2, 21.9, 0.341, 1.225),
    (322.9, 20.5, -0.224, 0.471),
    (360.9, 40.9, 0.980, -0.339),
    (416.2, 29.7, 3.468, 3.709),
    (430.0, 14.5, -1.356, -1.970),
    (507.5, 24.8, 0.963, 0.045),
    (543.7, 45.0, 1.510, 0.140),
    (581.6, 36.4, 0.401, 0.120),
    (652.1, 24.5, 0.929, 0.505),
    (703.0, 12.2, -0.291, 1.254),
    (787.0, 33.3, -0.168, 0.353),
    (864.3, 45.0, -0.182, -1.108),
    (936.1, 26.7, 1.133, -0.678),
    (1058.6, 13.5, -0.678, 0.641),
    (1111.5, 23.5, -0.565, -0.243),
    (1216.8, 21.2, 0.675, 0.751),
    (1269.3, 6.0, -1.505, -1.611),
    (1428.6, 6.0, 0.761, -1.865),
    (1593.0, 6.8, 2.322, 0.115),
    (1792.7, 45.0, 1.397, 0.289),
    (2030.8, 45.0, -0.883, -1.006),
    (2160.9, 35.6, -0.704, -0.885),
    (2255.6, 28.9, 0.422, -0.427),
    (2555.8, 44.7, 0.020, -0.562),
    (2855.9, 24.8, 0.072, 0.208),
    (3015.0, 32.0, -0.156, 0.146),
    (3492.0, 16.3, 0.020, 0.074),
    (3893.0, 12.1, 0.009, 0.007),
    (4227.0, 8.0, -0.012, 0.019),
    (4734.3, 27.8, 0.002, -0.023),
    (5401.2, 12.9, 0.042, -0.031),
    (5809.6, 9.5, 0.035, -0.024),
    (6307.6, 20.0, 0.024, -0.051),
    (6695.0, 6.0, 0.075, 0.051),
    (7762.4, 13.3, 0.061, -0.039),
    (8115.4, 6.0, -0.008, 0.106),
    (8960.1, 6.0, -0.032, 0.019),
    (10933.2, 6.0, -0.002, 0.036),
];

/// The finer grain of the wood, too close to be told apart in the recordings:
/// from what Hz to what, how many resonances an octave, their quality, and how
/// strong each is against the measured ones there.
const GRAIN: (f64, f64) = (600.0, 9_600.0);
const GRAINS: f64 = 36.0;
const GRAIN_QUALITY: f64 = 45.0;
const GRAIN_LEVEL: f64 = 0.95;

/// The resonances of the grain, drawn once, the same for every cello: one in
/// each 36th of an octave, its phase any.
fn grain(measured: &Wood) -> Vec<Mode> {
    let mut drawn = Random::new(-50);
    let count = (GRAINS * (GRAIN.1 / GRAIN.0).log2()).round() as usize;
    (0..count)
        .map(|i| {
            let hz = GRAIN.0 * ((i as f64 + drawn.next_double()) / GRAINS).exp2();
            let level = GRAIN_LEVEL * (0.6 + 0.8 * drawn.next_double());
            let (sin, cos) = (2.0 * PI * drawn.next_double()).sin_cos();
            let level = level * measured.gain_at(hz);
            (hz, GRAIN_QUALITY, level * cos, level * sin)
        })
        .collect()
}

/// The wood at a sample rate: its resonances side by side, by sampling how
/// each rings after a tap.
pub(super) struct Wood {
    rate: u32,
    modes: Vec<Biquad>,
    /// Half of what all of them answer at once, taken off again: a sampled
    /// ringing starts half a sample too early.
    direct: f64,
}

impl Wood {
    pub(super) fn new(rate: u32) -> Wood {
        let measured = Wood::of(rate, MODES);
        let mut modes = MODES.to_vec();
        modes.extend(
            grain(&measured)
                .iter()
                .filter(|m| m.0 < 0.42 * f64::from(rate)),
        );
        Wood::of(rate, &modes)
    }

    fn of(rate: u32, modes: &[Mode]) -> Wood {
        let time = 1.0 / f64::from(rate);
        let mut direct = 0.0;
        let modes = modes
            .iter()
            .filter(|mode| mode.0 < 0.45 * f64::from(rate))
            .map(|&(hz, q, along, across)| {
                let falls = PI * hz / q;
                let (re, im) = (falls * along * time, falls * across * time);
                let radius = (-falls * time).exp();
                let (sin, cos) = (2.0 * PI * hz * time).sin_cos();
                direct += re;
                Biquad {
                    b0: 2.0 * re,
                    b1: -2.0 * radius * (re * cos + im * sin),
                    b2: 0.0,
                    a1: -2.0 * radius * cos,
                    a2: radius * radius,
                }
            })
            .collect();
        Wood {
            rate,
            modes,
            direct,
        }
    }

    /// How much louder a partial at `hz` leaves the wood than the string
    /// gives it.
    pub(super) fn gain_at(&self, hz: f64) -> f64 {
        let angle = Angle::at(hz, self.rate);
        let (mut re, mut im) = (-self.direct, 0.0);
        for &mode in &self.modes {
            let (r, i) = response_on(mode, angle);
            re += r;
            im += i;
        }
        re.hypot(im)
    }

    /// What the wood radiates driven by `force` on the bridge.
    pub(super) fn radiate(&self, force: &[f64]) -> Vec<f64> {
        let mut out: Vec<f64> = force.iter().map(|&x| -self.direct * x).collect();
        for modes in self.modes.chunks(8) {
            let of = |f: fn(&Biquad) -> f64| -> [f64; 8] {
                core::array::from_fn(|k| modes.get(k).map_or(0.0, f))
            };
            let (b0, b1) = (of(|m| m.b0), of(|m| m.b1));
            let (a1, a2) = (of(|m| m.a1), of(|m| m.a2));
            let (mut last, mut before, mut x1) = ([0.0; 8], [0.0; 8], 0.0);
            for (&x, out) in force.iter().zip(&mut out) {
                let y: [f64; 8] = core::array::from_fn(|k| {
                    b0[k] * x + b1[k] * x1 - a1[k] * last[k] - a2[k] * before[k]
                });
                *out += ((y[0] + y[4]) + (y[2] + y[6])) + ((y[1] + y[5]) + (y[3] + y[7]));
                (before, last, x1) = (last, y, x);
            }
        }
        out
    }
}
