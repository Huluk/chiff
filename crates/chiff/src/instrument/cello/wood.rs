//! The cello's wood: the resonances its strings sound through.

use super::recorded::{MODES, Mode};
use crate::random::Random;
use crate::synth::filters::{Angle, Biquad, response_on};
use core::f64::consts::PI;

/// The finer grain of the wood, too close to be told apart in the recordings:
/// from what Hz to what, how many resonances an octave, their quality, and how
/// strong each is against the measured ones there.
pub(super) const GRAIN: (f64, f64) = (600.0, 9_600.0);
pub(super) const GRAINS: f64 = 36.0;
pub(super) const GRAIN_QUALITY: f64 = 45.0;
pub(super) const GRAIN_LEVEL: f64 = 0.95;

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
