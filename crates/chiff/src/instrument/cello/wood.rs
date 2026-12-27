//! The cello's wood: the resonances its strings sound through.

use super::recorded::{MODES, Mode};
use crate::random::Random;
use crate::signal::from_db;
use crate::synth::filters::{Angle, Biquad, response_on};
use core::f64::consts::PI;

/// The many finer resonances of the wood, its top and back and the air in it,
/// that ring on after those measured: from what Hz to what, how many an octave,
/// how strong all of them are beside the measured ones in dB, up to 200 Hz and from
/// 400 Hz on: they cancel out here and there, and at the bottom such a gap would
/// swallow a note's fundamental; and how long they ring, in seconds for a fall by a factor of e, at 80, 400 and 2000 Hz.
pub(super) const FINE: (f64, f64) = (80.0, 2_600.0);
pub(super) const FINES: f64 = 40.0;
pub(super) const FINE_LEVEL: (f64, f64) = (-16.0, -5.0);
pub(super) const FINE_RINGS: (f64, f64, f64) = (0.12, 0.09, 0.04);

/// The finer resonances, drawn once, the same for every cello, each in a phase
/// of its own.
fn fine(measured: &Wood) -> Vec<Mode> {
    let mut drawn = Random::new(-58);
    let count = (FINES * (FINE.1 / FINE.0).log2()).round() as usize;
    (0..count)
        .map(|i| {
            let hz = FINE.0 * ((i as f64 + drawn.next_double()) / FINES).exp2();
            let along = (hz / 400.0).ln() / 5.0f64.ln();
            let (low, mid, high) = FINE_RINGS;
            let rings = if along < 0.0 {
                mid + (mid - low) * along
            } else {
                mid + (high - mid) * along.min(1.0)
            };
            let up = ((hz / 200.0).log2()).clamp(0.0, 1.0);
            let level = FINE_LEVEL.0 + (FINE_LEVEL.1 - FINE_LEVEL.0) * up;
            // Each stands for the Hz up to the next.
            let wide = hz * core::f64::consts::LN_2 / FINES;
            let own = 0.6 + 0.8 * drawn.next_double();
            let level = measured.gain_at(hz) * from_db(level) * (wide * rings).sqrt() * own;
            let (sin, cos) = (2.0 * PI * drawn.next_double()).sin_cos();
            (hz, PI * hz * rings, level * cos, level * sin)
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
        modes.extend(fine(&measured));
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
