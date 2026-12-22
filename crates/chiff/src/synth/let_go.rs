//! Strings let go while they ring: their partials and the soundboard as
//! they stand at any sample of a note, found without rendering up to it.

use core::f64::consts::PI;

use crate::math;
use crate::synth::body::Soundboard;
use crate::synth::filters::Biquad;
use crate::synth::modal_string::Modes;

/// A complex number.
#[derive(Clone, Copy)]
struct C {
    re: f64,
    im: f64,
}

impl C {
    const ONE: C = C { re: 1.0, im: 0.0 };

    /// `radius` at `angle`.
    fn polar(radius: f64, angle: f64) -> C {
        C {
            re: radius * math::cos(angle),
            im: radius * math::sin(angle),
        }
    }

    fn times(self, o: C) -> C {
        C {
            re: self.re * o.re - self.im * o.im,
            im: self.re * o.im + self.im * o.re,
        }
    }

    fn over(self, o: C) -> C {
        let square = o.re * o.re + o.im * o.im;
        C {
            re: (self.re * o.re + self.im * o.im) / square,
            im: (self.im * o.re - self.re * o.im) / square,
        }
    }
}

/// The force on the bridge of one partial of a string let go of the quill
/// at sample 0: `rest` − Im(`start` × `pole`ⁿ) at sample n, what
/// [`Modes::ring`] gives driven by a force of 1 throughout.
struct Swing {
    rest: f64,
    start: C,
    pole: C,
    radius: f64,
    angle: f64,
}

impl Swing {
    /// `start` × `pole`ⁿ.
    fn at(&self, n: usize) -> C {
        let n = n as f64;
        self.start
            .times(C::polar(math::pow(self.radius, n), self.angle * n))
    }
}

/// The partials of strings ringing since sample 0.
pub(crate) struct Ringing(Vec<Swing>);

impl Ringing {
    /// Those of `strings` at `rate`.
    pub(crate) fn of(strings: &[Modes], rate: u32) -> Ringing {
        let swings = strings.iter().flat_map(|modes| {
            (0..modes.len()).map(move |k| {
                let (radius, angle) = (
                    math::sqrt(modes.a2[k]),
                    2.0 * PI * modes.hz[k] / f64::from(rate),
                );
                let force = modes.gain[k] * modes.bridge[k];
                let pole = C::polar(radius, angle);
                let to_rest = C {
                    re: 1.0 - pole.re,
                    im: -pole.im,
                };
                let turn = C::polar(force / math::sin(angle), angle);
                Swing {
                    rest: force / (1.0 + modes.a1[k] + modes.a2[k]),
                    start: turn.over(to_rest),
                    pole,
                    radius,
                    angle,
                }
            })
        });
        Ringing(swings.collect())
    }

    /// The force on the bridge from sample `from` on, `count` samples, all
    /// partials swinging down `damping` times faster per sample (a factor)
    /// from sample `damped` on.
    pub(crate) fn force(&self, from: usize, count: usize, damped: usize, damping: f64) -> Vec<f64> {
        let mut out = vec![self.0.iter().map(|s| s.rest).sum(); count];
        let free = damped.saturating_sub(from).min(count);
        for swings in self.0.chunks(8) {
            let of = |f: &dyn Fn(&Swing) -> f64| -> [f64; 8] {
                core::array::from_fn(|j| swings.get(j).map_or(0.0, f))
            };
            let (mut re, mut im) = (of(&|s| s.at(from).re), of(&|s| s.at(from).im));
            let (mut p, mut q) = (of(&|s| s.pole.re), of(&|s| s.pole.im));
            for part in [0..free, free..count] {
                for out in &mut out[part] {
                    *out -= im.iter().sum::<f64>();
                    for j in 0..8 {
                        (re[j], im[j]) = (re[j] * p[j] - im[j] * q[j], re[j] * q[j] + im[j] * p[j]);
                    }
                }
                p = p.map(|p| p * damping);
                q = q.map(|q| q * damping);
            }
        }
        out
    }

    /// The last two outputs of each resonator of `board`, driven by these
    /// partials since sample 0, before sample `n`.
    pub(crate) fn board_before(&self, board: &Soundboard, n: usize) -> Vec<(f64, f64)> {
        let rest: f64 = self.0.iter().map(|s| s.rest).sum();
        let now: Vec<C> = self.0.iter().map(|s| s.at(n)).collect();
        board
            .resonators
            .iter()
            .map(|&resonator| {
                // Driven for ever, it would swing with the partials alone;
                // silent up to sample 0, it also rings down from there.
                let still = rest * response(resonator, C::ONE).re;
                let (mut first, mut last) = ([still; 2], [still; 2]);
                for (swing, &now) in self.0.iter().zip(&now) {
                    let once = response(resonator, swing.pole).over(swing.pole);
                    let twice = once.over(swing.pole);
                    for (k, back) in [once, twice].into_iter().enumerate() {
                        first[k] -= swing.start.times(back).im;
                        last[k] -= now.times(back).im;
                    }
                }
                let ring = |n| ring_down(resonator, -first[0], -first[1], n);
                (last[0] + ring(n + 1), last[1] + ring(n))
            })
            .collect()
    }
}

/// The response of a resonator without zeros to `pole`ⁿ.
fn response(resonator: Biquad, pole: C) -> C {
    let square = pole.times(pole);
    let numerator = C {
        re: resonator.b0 * square.re,
        im: resonator.b0 * square.im,
    };
    numerator.over(C {
        re: square.re + resonator.a1 * pole.re + resonator.a2,
        im: square.im + resonator.a1 * pole.im,
    })
}

/// What a resonator left alone gives `n` samples after `y2`, `y1` the
/// sample after that.
fn ring_down(resonator: Biquad, y1: f64, y2: f64, n: usize) -> f64 {
    let radius = math::sqrt(resonator.a2);
    let angle = math::acos(-resonator.a1 / (2.0 * radius));
    let n = n as f64;
    let sine = (y1 / radius - y2 * math::cos(angle)) / math::sin(angle);
    math::pow(radius, n) * (y2 * math::cos(angle * n) + sine * math::sin(angle * n))
}
