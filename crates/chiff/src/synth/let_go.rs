//! Strings let go while they ring: their partials and the soundboard as
//! they stand at any sample of a note, found without rendering up to it;
//! and how a release is levelled as its note.

use core::f64::consts::PI;
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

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
            re: radius * angle.cos(),
            im: radius * angle.sin(),
        }
    }

    fn times(self, o: C) -> C {
        C {
            re: self.re * o.re - self.im * o.im,
            im: self.re * o.im + self.im * o.re,
        }
    }

    fn scaled(self, by: f64) -> C {
        C {
            re: self.re * by,
            im: self.im * by,
        }
    }

    fn square(self) -> f64 {
        self.re * self.re + self.im * self.im
    }

    fn size(self) -> f64 {
        self.square().sqrt()
    }

    fn over(self, o: C) -> C {
        let square = o.square();
        C {
            re: (self.re * o.re + self.im * o.im) / square,
            im: (self.im * o.re - self.re * o.im) / square,
        }
    }
}

/// The force on the bridge of one partial of a string left alone from
/// sample 0 on: −Im(`start` × `pole`ⁿ) at sample n.
#[derive(Clone, Copy)]
pub(crate) struct Swing {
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
        Swing::turning(
            C::polar(size, phase - PI / 2.0),
            (-loss / rate).exp(),
            2.0 * PI * hz / rate,
        )
    }

    fn turning(start: C, radius: f64, angle: f64) -> Swing {
        Swing {
            start,
            pole: C::polar(radius, angle),
            radius,
            angle,
        }
    }

    /// What `resonator` gives left alone, its last two outputs before
    /// sample 0 `last` and, before that, `before`.
    fn of_resonator(resonator: Biquad, (last, before): (f64, f64)) -> Swing {
        let radius = resonator.a2.sqrt();
        let angle = (-resonator.a1 / (2.0 * radius)).acos();
        let swing = Swing::turning(C { re: 0.0, im: 0.0 }, radius, angle);
        let earlier = C {
            re: (before * swing.pole.re - last) / swing.pole.im,
            im: -before,
        };
        Swing {
            start: earlier.times(swing.pole).times(swing.pole),
            ..swing
        }
    }

    /// Its last two samples before sample 0, the last first.
    fn before(&self) -> (f64, f64) {
        let last = self.start.over(self.pole);
        (-last.im, -last.over(self.pole).im)
    }

    /// How far it swings at sample 0.
    pub(crate) fn size(&self) -> f64 {
        self.start.size()
    }

    /// The same partial, swinging `by` times as far.
    pub(crate) fn scaled(&self, by: f64) -> Swing {
        Swing {
            start: self.start.scaled(by),
            ..*self
        }
    }

    /// Its Hz at `rate`.
    pub(crate) fn hz(&self, rate: u32) -> f64 {
        self.angle * f64::from(rate) / (2.0 * PI)
    }

    /// Where it is at sample `n`: `start` × `pole`ⁿ, its real and its imaginary
    /// part.
    pub(crate) fn place(&self, n: usize) -> (f64, f64) {
        let now = self.at(n);
        (now.re, now.im)
    }

    /// The same partial, sample 0 its `n`th.
    pub(crate) fn later(&self, n: usize) -> Swing {
        Swing {
            start: self.at(n),
            ..*self
        }
    }

    /// The same partial, falling faster by the factor `damping` per sample.
    fn damped(&self, damping: f64) -> Swing {
        Swing {
            pole: self.pole.scaled(damping),
            radius: self.radius * damping,
            ..*self
        }
    }

    /// Adds `swings` to `out` from sample 0 on, swinging down `damping`
    /// times faster per sample (a factor) from sample `damped` on, each
    /// until it is below `inaudible`.
    pub(crate) fn add_all(
        swings: &[Swing],
        out: &mut [f64],
        damped: usize,
        damping: f64,
        inaudible: f64,
    ) {
        let (free, after) = out.split_at_mut(damped.min(out.len()));
        add_fading(swings.iter().copied(), free, inaudible);
        if !after.is_empty() {
            let after_that = swings.iter().map(|s| s.later(damped).damped(damping));
            add_fading(after_that, after, inaudible);
        }
    }

    /// Samples until it is below `inaudible`.
    fn lasts(&self, inaudible: f64) -> usize {
        let size = self.size();
        if size <= inaudible {
            0
        } else if self.radius >= 1.0 {
            usize::MAX
        } else {
            ((inaudible / size).ln() / self.radius.ln()).ceil() as usize
        }
    }

    /// `start` × `pole`ⁿ.
    fn at(&self, n: usize) -> C {
        if n == 0 {
            return self.start;
        }
        let n = n as f64;
        self.start
            .times(C::polar(self.radius.powf(n), self.angle * n))
    }
}

/// How far below a sound's start a partial or a resonance is left out as
/// inaudible, a factor.
pub(crate) const INAUDIBLE: f64 = 1e-7;

/// Adds `swings` to `out` from sample 0 on, each until it is below
/// `inaudible`.
///
/// Eight samples of one swing at a time follow from the eight and the
/// sixteen before them: y(n) = 2 Re(p⁸) y(n − 8) − |p⁸|² y(n − 16), p its
/// pole. Each block starts from the swing itself, so that no error adds up.
fn add_fading(swings: impl Iterator<Item = Swing>, out: &mut [f64], inaudible: f64) {
    const LANES: usize = 8;
    const BLOCK: usize = 2048;
    struct Fading {
        lasts: usize,
        /// The swing at the block's start.
        now: C,
        block: C,
        powers: [C; LANES],
        eighth: C,
    }
    let mut fading: Vec<Fading> = swings
        .filter_map(|swing| {
            let lasts = swing.lasts(inaudible).min(out.len());
            if lasts == 0 {
                return None;
            }
            let mut powers = [C::ONE; LANES];
            for k in 1..LANES {
                powers[k] = powers[k - 1].times(swing.pole);
            }
            let block = if lasts > BLOCK {
                let n = BLOCK as f64;
                C::polar(swing.radius.powf(n), swing.angle * n)
            } else {
                C::ONE
            };
            Some(Fading {
                lasts,
                now: swing.start,
                block,
                powers,
                eighth: powers[LANES - 1].times(swing.pole),
            })
        })
        .collect();
    for (from, block) in (0..).step_by(BLOCK).zip(out.chunks_mut(BLOCK)) {
        fading.retain(|swing| swing.lasts > from);
        if fading.is_empty() {
            return;
        }
        for swing in &mut fading {
            let until = block.len().min(swing.lasts - from);
            let next = swing.now.times(swing.eighth);
            let mut now: [f64; LANES] =
                core::array::from_fn(|j| -swing.now.times(swing.powers[j]).im);
            let mut next: [f64; LANES] = core::array::from_fn(|j| -next.times(swing.powers[j]).im);
            let (back, further) = (2.0 * swing.eighth.re, swing.eighth.square());
            let (eights, rest) = block[..until].as_chunks_mut::<LANES>();
            for eight in eights {
                let mut after = [0.0; LANES];
                for j in 0..LANES {
                    eight[j] += now[j];
                    after[j] = back * next[j] - further * now[j];
                }
                (now, next) = (next, after);
            }
            for (value, now) in rest.iter_mut().zip(now) {
                *value += now;
            }
            swing.now = swing.now.times(swing.block);
        }
    }
}

/// Strings ringing freely since sample 0: their partials, and below what
/// they are inaudible.
pub(crate) struct Ringing {
    swings: Vec<Swing>,
    inaudible: f64,
}

/// How fast, per s, the force that held a string aside fades once it is let
/// go: too slowly to be heard through a body.
const RELAXES: f64 = 5.0;

impl Ringing {
    /// `swings`, ringing freely since sample 0, left out below `inaudible`.
    pub(crate) fn free(swings: Vec<Swing>, inaudible: f64) -> Ringing {
        Ringing { swings, inaudible }
    }

    /// Those of `strings` at `rate`, held aside by a force of 1 at the strike
    /// point and let go at sample 0: how they swing around where they come
    /// to rest.
    pub(crate) fn of<'a>(strings: impl IntoIterator<Item = &'a Modes>, rate: u32) -> Ringing {
        let mut swings = Vec::new();
        for modes in strings {
            for k in 0..modes.len() {
                let (radius, angle) =
                    (modes.a2[k].sqrt(), 2.0 * PI * modes.hz[k] / f64::from(rate));
                let force = modes.gain[k] * modes.bridge[k];
                let pole = C::polar(radius, angle);
                let to_rest = C {
                    re: 1.0 - pole.re,
                    im: -pole.im,
                };
                let start = C::polar(force / angle.sin(), angle).over(to_rest);
                swings.push(Swing::turning(start, radius, angle));
            }
        }
        let inaudible = INAUDIBLE * size_of(&swings);
        Ringing { swings, inaudible }
    }

    /// [`Ringing::of`], and what holds them where they come to rest, so that
    /// their force sets in from 0 as they leave the quill; it relaxes.
    pub(crate) fn plucked(strings: &[Modes], rate: u32) -> Ringing {
        let mut ringing = Ringing::of(strings, rate);
        let at_rest = |modes: &Modes| (0..modes.len()).map(|k| modes.held(k)).sum::<f64>();
        let rest: f64 = strings.iter().map(at_rest).sum();
        let start = C { re: 0.0, im: -rest };
        let falls = damping(1.0 / RELAXES, rate);
        ringing.swings.push(Swing::turning(start, falls, 0.0));
        ringing
    }

    /// What it makes the resonances of `board` swing with it, without the
    /// direct path.
    pub(crate) fn carried(&self, board: &Soundboard) -> Ringing {
        let (gains, []) = driven(board, &self.swings, []);
        let swings = self.swings.iter().zip(gains).map(|(s, gain)| Swing {
            start: s.start.times(C {
                re: gain.re - 1.0,
                im: gain.im,
            }),
            ..*s
        });
        Ringing {
            swings: swings.collect(),
            inaudible: self.inaudible,
        }
    }

    /// How many samples it lasts before all of it is inaudible.
    pub(crate) fn lasts(&self) -> usize {
        let lasts = self.swings.iter().map(|s| s.lasts(self.inaudible));
        lasts.max().unwrap_or(0)
    }

    /// The force on the bridge from sample `from` on, `count` samples, all
    /// partials swinging down `damping` times faster per sample (a factor)
    /// from sample `damped` on.
    pub(crate) fn force(&self, from: usize, count: usize, damped: usize, damping: f64) -> Vec<f64> {
        let mut out = vec![0.0; count];
        let now: Vec<Swing> = self.swings.iter().map(|s| s.later(from)).collect();
        let damped = damped.saturating_sub(from);
        Swing::add_all(&now, &mut out, damped, damping, self.inaudible);
        out
    }

    /// What the resonators of `board` last put out before sample `at`, having put out
    /// `states` before sample 0.
    pub(crate) fn states(
        &self,
        board: &Soundboard,
        states: &[(f64, f64)],
        at: usize,
    ) -> Vec<(f64, f64)> {
        let then: Vec<Swing> = self.swings.iter().map(|s| s.later(at)).collect();
        let (_, [first, end]) = driven(board, &self.swings, [&self.swings, &then]);
        let resonators = board.resonators.iter().enumerate();
        let states = resonators.map(|(k, &resonator)| {
            let (last, before) = states.get(k).copied().unwrap_or((0.0, 0.0));
            let apart = (last - first[k].0, before - first[k].1);
            let (last, before) = Swing::of_resonator(resonator, apart).later(at).before();
            (end[k].0 + last, end[k].1 + before)
        });
        states.collect()
    }

    /// What `board` radiates, before its filters, over the samples `span` of
    /// `strings`, each with the factor per sample by which it falls faster
    /// from sample `damped` on; the resonators had last put out `states`
    /// before sample 0.
    ///
    /// Left alone, each partial goes through the board as it is, louder or
    /// softer and turned, and each resonance rings down by itself from
    /// where it stands apart from what the partials make it swing.
    pub(crate) fn on(
        board: &Soundboard,
        states: &[(f64, f64)],
        strings: &[(Ringing, f64)],
        span: core::ops::Range<usize>,
        damped: usize,
    ) -> Vec<f64> {
        let mut out = vec![0.0; span.len()];
        let inaudible = strings.iter().map(|(s, _)| s.inaudible).fold(0.0, f64::max);
        let damped = damped.clamp(span.start, span.end);
        let (free, after) = out.split_at_mut(damped - span.start);

        let swings: Vec<Swing> = strings
            .iter()
            .flat_map(|(s, _)| &s.swings)
            .copied()
            .collect();
        let at_start: Vec<Swing> = swings.iter().map(|s| s.later(span.start)).collect();
        let at_damped: Vec<Swing> = if after.is_empty() {
            Vec::new()
        } else {
            swings.iter().map(|s| s.later(damped)).collect()
        };
        let times = [&swings, &at_damped].map(|s| s.as_slice());
        let (gains, [first, end]) = driven(board, &swings, times);
        let ringing: Vec<Swing> = board
            .resonators
            .iter()
            .enumerate()
            .map(|(k, &resonator)| {
                let (last, before) = states.get(k).copied().unwrap_or((0.0, 0.0));
                let apart = (last - first[k].0, before - first[k].1);
                Swing::of_resonator(resonator, apart).later(span.start)
            })
            .collect();
        let through = |swings: &[Swing], gains: &[C]| -> Vec<Swing> {
            let louder = swings.iter().zip(gains).map(|(s, &gain)| Swing {
                start: s.start.times(gain),
                ..*s
            });
            louder.collect()
        };
        let sounding = through(&at_start, &gains);
        add_fading(
            sounding.into_iter().chain(ringing.iter().copied()),
            free,
            inaudible,
        );
        if !after.is_empty() {
            let dampings = strings
                .iter()
                .flat_map(|(s, damping)| s.swings.iter().map(move |_| *damping));
            let falling: Vec<Swing> = at_damped
                .iter()
                .zip(dampings)
                .map(|(s, damping)| s.damped(damping))
                .collect();
            let (gains, [stands]) = driven(board, &falling, [&falling]);
            let ringing = board.resonators.iter().enumerate().map(|(k, &resonator)| {
                let (last, before) = ringing[k].later(damped - span.start).before();
                let apart = (
                    end[k].0 + last - stands[k].0,
                    end[k].1 + before - stands[k].1,
                );
                Swing::of_resonator(resonator, apart)
            });
            add_fading(
                through(&falling, &gains).into_iter().chain(ringing),
                after,
                inaudible,
            );
        }
        out
    }
}

/// The root of the sum of the squares of how far `swings` swing.
pub(crate) fn size_of(swings: &[Swing]) -> f64 {
    let squares = swings.iter().map(|s| s.start.square());
    squares.sum::<f64>().sqrt()
}

/// The response of `board` with its direct path to each of `swings`; and
/// the last two outputs of each of its resonators, driven for ever by them,
/// before each of `times`, the swings as they stand there.
fn driven<const N: usize>(
    board: &Soundboard,
    swings: &[Swing],
    times: [&[Swing]; N],
) -> (Vec<C>, [Vec<(f64, f64)>; N]) {
    const LANES: usize = 8;
    let mut gains = vec![C::ONE; swings.len()];
    let mut outputs: [Vec<(f64, f64)>; N] = core::array::from_fn(|_| Vec::new());
    for resonators in board.resonators.chunks(LANES) {
        let of = |f: fn(&Biquad) -> f64| -> [f64; LANES] {
            core::array::from_fn(|j| resonators.get(j).map_or(0.0, f))
        };
        let (a1, a2, b0) = (of(|r| r.a1), of(|r| r.a2), of(|r| r.b0));
        let mut last = [[0.0; LANES]; N];
        let mut before = [[0.0; LANES]; N];
        for (i, (swing, gain)) in swings.iter().zip(&mut gains).enumerate() {
            // b0 / (z² + a1 z + a2) at its pole z: two samples late.
            let (z, square) = (swing.pole, swing.pole.times(swing.pole));
            let (mut re, mut im) = ([0.0; LANES], [0.0; LANES]);
            for j in 0..LANES {
                let (x, y) = (square.re + a1[j] * z.re + a2[j], square.im + a1[j] * z.im);
                let share = b0[j] / (x * x + y * y);
                (re[j], im[j]) = (x * share, -y * share);
            }
            let sum = C {
                re: re.iter().sum(),
                im: im.iter().sum(),
            };
            let sum = sum.times(square);
            *gain = C {
                re: gain.re + sum.re,
                im: gain.im + sum.im,
            };
            for ((time, last), before) in times.iter().zip(&mut last).zip(&mut before) {
                let Some(now) = time.get(i).map(|s| s.start) else {
                    continue;
                };
                let next = now.times(z);
                for j in 0..LANES {
                    last[j] -= next.re * im[j] + next.im * re[j];
                    before[j] -= now.re * im[j] + now.im * re[j];
                }
            }
        }
        for ((outputs, last), before) in outputs.iter_mut().zip(last).zip(before) {
            outputs.extend(last.into_iter().zip(before).take(resonators.len()));
        }
    }
    (gains, outputs)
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
    (-1.0 / (seconds * f64::from(rate))).exp()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::body::RESONANCES;

    const RATE: u32 = 24_000;

    /// Two strings of 40 partials each, their slowest fading for seconds.
    fn strings() -> Vec<(Ringing, f64)> {
        let string = |hz: f64, damped: f64| {
            let swings: Vec<Swing> = (1..=40)
                .map(|n| {
                    let n = f64::from(n);
                    Swing::new(1.0 / n, n, n * hz, 0.5 + 0.3 * n * n, RATE)
                })
                .collect();
            let inaudible = INAUDIBLE * size_of(&swings);
            (Ringing::free(swings, inaudible), damping(damped, RATE))
        };
        vec![string(82.4, 0.05), string(196.0, 0.02)]
    }

    fn later(strings: &[(Ringing, f64)], n: usize) -> Vec<(Ringing, f64)> {
        let later = strings.iter().map(|(ringing, damping)| {
            let swings = ringing.swings.iter().map(|s| s.later(n)).collect();
            (Ringing::free(swings, ringing.inaudible), *damping)
        });
        later.collect()
    }

    /// Worked out, the strings ringing on the board are what they are with
    /// the board's resonators driven by their force sample by sample: from
    /// the start, damped, and from any later sample.
    #[test]
    fn rings_as_driven() {
        let board = Soundboard::new(RATE, RESONANCES, Some(6000.0));
        let (count, damped) = (30_000, 20_000);
        let strings = strings();
        let mut force = vec![0.0; count];
        for (ringing, damping) in &strings {
            let one = ringing.force(0, count, damped, *damping);
            for (sum, one) in force.iter_mut().zip(one) {
                *sum += one;
            }
        }
        let driven = board.radiate(&force);
        let most = driven.iter().fold(0.0, |m: f64, x| m.max(x.abs()));
        for start in [0, 700] {
            let free = later(&strings, start);
            let rung = board.radiate_ringing(&force[..start], &free, count, damped);
            assert_eq!(rung.len(), count);
            for (i, (a, b)) in rung.iter().zip(&driven).enumerate() {
                assert!((a - b).abs() < 1e-5 * most, "{start}, {i}: {a} {b}");
            }
        }
        // From a later sample, once the filters have forgotten it.
        let rung = board.radiate_from(&[], &strings, 15_000..count, damped);
        for (i, (a, b)) in rung.iter().zip(&driven[15_000..]).enumerate().skip(2000) {
            assert!((a - b).abs() < 1e-5 * most, "later, {i}: {a} {b}");
        }
    }

    /// A swing is left out from where it is inaudible, not before.
    #[test]
    fn stops_where_inaudible() {
        let swing = Swing::new(1.0, 0.0, 440.0, 10.0, RATE);
        let mut out = vec![0.0; 100_000];
        Swing::add_all(&[swing], &mut out, usize::MAX, 1.0, 1e-3);
        let last = out.iter().rposition(|&x| x != 0.0).unwrap();
        let fallen = (-10.0 * last as f64 / f64::from(RATE)).exp();
        assert!((0.9e-3..1.1e-3).contains(&fallen), "{fallen}");
        for (i, x) in out[..last].iter().enumerate() {
            let t = i as f64 / f64::from(RATE);
            let want = (-10.0 * t).exp() * (2.0 * PI * 440.0 * t).cos();
            assert!((x - want).abs() < 1e-9, "{i}: {x} {want}");
        }
    }
}
