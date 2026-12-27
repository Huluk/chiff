//! The cello's wood: the resonances its strings sound through.

use super::recorded::MODES;
use crate::synth::filters::{Angle, Biquad, response_on};
use core::f64::consts::PI;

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
        let time = 1.0 / f64::from(rate);
        let mut direct = 0.0;
        let modes = MODES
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
