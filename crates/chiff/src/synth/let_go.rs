//! Strings let go while they ring: their partials and the soundboard as
//! they stand at any sample of a note, found without rendering up to it;
//! and how a release is levelled as its note.

use core::f64::consts::PI;
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use crate::math;
use crate::renderer::Scratch;
use crate::synth::additive::{finish_tone, peak_gain};
use crate::synth::body::Soundboard;
use crate::synth::filters::Biquad;
use crate::synth::loudness::note_loudness_gain_of;
use crate::synth::modal_string::Modes;
use crate::synth::rise;
use crate::time::Micros;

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

/// The force on the bridge of one partial of a string left alone from
/// sample 0 on: `rest` − Im(`start` × `pole`ⁿ) at sample n.
pub(crate) struct Swing {
    rest: f64,
    start: C,
    pole: C,
    radius: f64,
    angle: f64,
}

impl Swing {
    /// A partial at `hz` of a string let go at sample 0: a cosine from
    /// `phase` on of `size`, falling by `loss` per s.
    pub(crate) fn new(size: f64, phase: f64, hz: f64, loss: f64, rate: u32) -> Swing {
        let rate = f64::from(rate);
        let (radius, angle) = (math::exp(-loss / rate), 2.0 * PI * hz / rate);
        Swing {
            rest: 0.0,
            start: C::polar(size, phase - PI / 2.0),
            pole: C::polar(radius, angle),
            radius,
            angle,
        }
    }

    /// How far it swings at sample 0.
    pub(crate) fn size(&self) -> f64 {
        math::sqrt(self.start.re * self.start.re + self.start.im * self.start.im)
    }

    /// The same partial, sample 0 its `n`th.
    pub(crate) fn later(&self, n: usize) -> Swing {
        Swing {
            start: self.at(n),
            ..*self
        }
    }

    /// Adds `swings` to `out` from sample 0 on, swinging down `damping`
    /// times faster per sample (a factor) from sample `damped` on, each
    /// eight until all of them are below `inaudible`.
    pub(crate) fn add_all(
        swings: &[Swing],
        out: &mut [f64],
        damped: usize,
        damping: f64,
        inaudible: f64,
    ) {
        const BLOCK: usize = 256;
        let (free, after) = out.split_at_mut(damped.min(out.len()));
        for swings in swings.chunks(8) {
            let of = |f: &dyn Fn(&Swing) -> f64| -> [f64; 8] {
                core::array::from_fn(|j| swings.get(j).map_or(0.0, f))
            };
            let (mut re, mut im) = (of(&|s| s.start.re), of(&|s| s.start.im));
            let (mut p, mut q) = (of(&|s| s.pole.re), of(&|s| s.pole.im));
            for part in [&mut *free, &mut *after] {
                for block in part.chunks_mut(BLOCK) {
                    if (0..8).all(|j| re[j].abs().max(im[j].abs()) < inaudible) {
                        break;
                    }
                    for out in block {
                        *out -= (im[0] + im[1] + im[2] + im[3]) + (im[4] + im[5] + im[6] + im[7]);
                        for j in 0..8 {
                            (re[j], im[j]) =
                                (re[j] * p[j] - im[j] * q[j], re[j] * q[j] + im[j] * p[j]);
                        }
                    }
                }
                p = p.map(|p| p * damping);
                q = q.map(|q| q * damping);
            }
        }
    }

    /// `start` × `pole`ⁿ.
    fn at(&self, n: usize) -> C {
        let n = n as f64;
        self.start
            .times(C::polar(math::pow(self.radius, n), self.angle * n))
    }
}

/// Partials this far below the strongest are left out of a force: far less
/// than the rounding of its sum.
const LOST: f64 = 1e-30;

/// The partials of strings ringing freely since sample 0, and the last two
/// outputs of each resonator of their soundboard before it (none: silent).
pub(crate) struct Ringing {
    swings: Vec<Swing>,
    board: Vec<(f64, f64)>,
}

impl Ringing {
    /// `swings`, ringing freely since sample 0, where each resonator of the
    /// soundboard had last put out `board`.
    pub(crate) fn free(swings: Vec<Swing>, board: Vec<(f64, f64)>) -> Ringing {
        Ringing { swings, board }
    }

    /// Those of `strings` at `rate`, let go of the quill at sample 0: what
    /// [`Modes::ring`] gives driven by a force of 1 throughout.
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
        Ringing {
            swings: swings.collect(),
            board: Vec::new(),
        }
    }

    /// What `board` radiates over the samples `span` of `strings`, each its
    /// swings, ringing freely since sample 0, and the factor per sample by
    /// which it falls faster from sample `damped` on; the resonators had last
    /// put out `states` before sample 0.
    pub(crate) fn on(
        board: &Soundboard,
        mut states: Vec<(f64, f64)>,
        strings: impl Iterator<Item = (Vec<Swing>, f64)>,
        span: core::ops::Range<usize>,
        damped: usize,
    ) -> Vec<f64> {
        let mut force = vec![0.0; span.len()];
        let mut sum = vec![(0.0, 0.0); states.len()];
        for (swings, damping) in strings {
            let free = Ringing::free(swings, core::mem::take(&mut states));
            let ringing = free.force(span.start, span.len(), damped, damping);
            for (value, more) in force.iter_mut().zip(ringing) {
                *value += more;
            }
            for (state, more) in sum.iter_mut().zip(free.board_before(board, span.start)) {
                *state = (state.0 + more.0, state.1 + more.1);
            }
        }
        board.radiate_from(&force, &sum)
    }

    /// The force on the bridge from sample `from` on, `count` samples, all
    /// partials swinging down `damping` times faster per sample (a factor)
    /// from sample `damped` on.
    pub(crate) fn force(&self, from: usize, count: usize, damped: usize, damping: f64) -> Vec<f64> {
        const BLOCK: usize = 256;
        let mut out = vec![self.swings.iter().map(|s| s.rest).sum(); count];
        let free = damped.saturating_sub(from).min(count);
        let now: Vec<C> = self.swings.iter().map(|s| s.at(from)).collect();
        let size = |c: &C| c.re.abs().max(c.im.abs());
        let lost = LOST * now.iter().map(size).fold(0.0, f64::max);
        for (swings, now) in self.swings.chunks(8).zip(now.chunks(8)) {
            let of = |f: fn(&Swing) -> f64| -> [f64; 8] {
                core::array::from_fn(|j| swings.get(j).map_or(0.0, f))
            };
            let mut re: [f64; 8] = core::array::from_fn(|j| now.get(j).map_or(0.0, |c| c.re));
            let mut im: [f64; 8] = core::array::from_fn(|j| now.get(j).map_or(0.0, |c| c.im));
            let (mut p, mut q) = (of(|s| s.pole.re), of(|s| s.pole.im));
            for part in [0..free, free..count] {
                for block in out[part].chunks_mut(BLOCK) {
                    if (0..8).all(|j| re[j].abs().max(im[j].abs()) <= lost) {
                        break;
                    }
                    for out in block {
                        *out -= im.iter().sum::<f64>();
                        for j in 0..8 {
                            (re[j], im[j]) =
                                (re[j] * p[j] - im[j] * q[j], re[j] * q[j] + im[j] * p[j]);
                        }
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
        let rest: f64 = self.swings.iter().map(|s| s.rest).sum();
        // Driven for ever, each would swing with the partials alone: its
        // last two outputs then before sample 0, and before sample `n`.
        let mut driven: Vec<[f64; 4]> = board
            .resonators
            .iter()
            .map(|&resonator| [rest * response(resonator, C::ONE).re; 4])
            .collect();
        for swing in &self.swings {
            let (start, now, pole) = (swing.start, swing.at(n), swing.pole);
            for (driven, &resonator) in driven.iter_mut().zip(&board.resonators) {
                let once = response(resonator, pole).over(pole);
                let twice = once.over(pole);
                driven[0] -= start.times(once).im;
                driven[1] -= start.times(twice).im;
                driven[2] -= now.times(once).im;
                driven[3] -= now.times(twice).im;
            }
        }
        // As it stands otherwise at sample 0, it also rings down from there.
        let states = driven.iter().zip(&board.resonators).enumerate();
        states
            .map(|(i, (&[first, second, last, before], &resonator))| {
                let stood = self.board.get(i).copied().unwrap_or((0.0, 0.0));
                let ring = |n| ring_down(resonator, stood.0 - first, stood.1 - second, n);
                (last + ring(n + 1), before + ring(n))
            })
            .collect()
    }
}

/// The gains that set a note to its level: to its peak, then to note
/// loudness; and what the noises of its release are levelled by, none for a
/// chord on a keyboard, whose notes each have their own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Level {
    pub(crate) to_peak: f64,
    pub(crate) to_loudness: f64,
    pub(crate) start: Option<Start>,
}

/// What the noises of a note are levelled by: the root mean square of its
/// first 0.3 s, and the gain of the noise it starts with, 0 without one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Start {
    pub(crate) loud: f64,
    pub(crate) noise: f64,
}

/// The levels of the notes and chords rendered so far, by
/// [`crate::plan::level_key`]: a release takes its note's from here, which
/// is found by rendering the note anew otherwise.
#[derive(Debug, Default)]
pub(crate) struct Levels(Mutex<HashMap<String, Level>>);

impl Levels {
    pub(crate) fn get(&self, key: &str) -> Option<Level> {
        let levels = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        levels.get(key).copied()
    }

    pub(crate) fn keep(&self, key: String, level: Level) {
        let mut levels = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        levels.insert(key, level);
    }
}

impl Level {
    /// The one `scratch` holds, else the one `find` gives, held from then
    /// on.
    pub(crate) fn held(scratch: &mut Scratch, find: impl FnOnce(&mut Scratch) -> Level) -> Level {
        let level = scratch.level.unwrap_or_else(|| find(scratch));
        scratch.level = Some(level);
        level
    }

    /// Those [`finish_tone`] and note loudness give the note `sound`, which
    /// starts as `start` says, `release` its fade and `peak` its peak.
    pub(crate) fn of(
        mut sound: Vec<f64>,
        start: Option<Start>,
        sample_rate: u32,
        release: Micros,
        peak: f64,
        scratch: &mut Scratch,
    ) -> Level {
        let mut levelled = Vec::new();
        finish_tone(&mut sound, sample_rate, release, peak, &mut levelled);
        Level {
            to_peak: peak_gain(&sound, peak),
            to_loudness: note_loudness_gain_of(&levelled, sample_rate, &mut scratch.values),
            start,
        }
    }

    /// Appends `sound` at this level to `out`, its last `fade` samples
    /// faded out by a raised cosine.
    pub(crate) fn finish(&self, sound: &[f64], fade: usize, out: &mut Vec<f32>) {
        out.extend(sound.iter().enumerate().map(|(i, &value)| {
            let left = sound.len() - 1 - i;
            let fading = if left < fade {
                rise(left as f64 / fade as f64)
            } else {
                1.0
            };
            // Rounded as the note is.
            let peaked = (value * fading * self.to_peak) as f32;
            (f64::from(peaked) * self.to_loudness) as f32
        }));
    }
}

/// The factor per sample at `rate` by which a string damped to 1/e in
/// `seconds` falls; 1 at infinity, a string without a damper.
pub(crate) fn damping(seconds: f64, rate: u32) -> f64 {
    math::exp(-1.0 / (seconds * f64::from(rate)))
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
