//! Legato tones: notes gliding into one another, each a raised cosine
//! in pitch from the note before, and a note's approach onto its pitch.

use super::rise;
use crate::math;
use crate::time::Micros;

/// A note of a legato tone: gliding to `frequency` over `glide` and
/// reaching it at `end`, from the tone's start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PitchStep {
    pub(crate) frequency: f64,
    pub(crate) end: Micros,
    pub(crate) glide: Micros,
}

/// The start of a note off its pitch: `cents` away, gliding onto it over
/// `glide` along a raised cosine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Approach {
    pub(crate) cents: f64,
    pub(crate) glide: Micros,
}

/// A glide from `from` to `to` Hz between `start` and `end`, `glide`
/// seconds long.
struct Span {
    from: f64,
    to: f64,
    start: f64,
    end: f64,
    glide: f64,
}

fn seconds(time: Micros) -> f64 {
    time.0 as f64 / 1e6
}

/// The glides between `steps`, one into each but the first.
fn spans(steps: &[PitchStep]) -> impl Iterator<Item = Span> + '_ {
    steps.windows(2).map(|pair| {
        let (end, glide) = (seconds(pair[1].end), seconds(pair[1].glide));
        Span {
            from: pair[0].frequency,
            to: pair[1].frequency,
            start: end - glide,
            end,
            glide,
        }
    })
}

/// The frequency `seconds` into the glide of `span`, whose frequencies
/// are above 0 Hz.
fn glide_at(span: &Span, ratio: f64, seconds: f64) -> f64 {
    span.from * math::pow(ratio, rise((seconds - span.start) / span.glide))
}

/// The frequency at `seconds` into a tone at `frequency` that glides
/// through `steps`.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "for moving formants, not yet ported")
)]
pub(crate) fn frequency_at(frequency: f64, steps: &[PitchStep], seconds: f64) -> f64 {
    let Some(last) = steps.last() else {
        return frequency;
    };
    for span in spans(steps) {
        if seconds <= span.start {
            return span.from;
        }
        if seconds < span.end && span.glide > 0.0 {
            return glide_at(&span, span.to / span.from, seconds);
        }
    }
    last.frequency
}

/// [`frequency_at`] for each of `length` samples at `sample_rate`, the
/// same values: each steady stretch filled at once, only the glides
/// computed per sample.
pub(crate) fn frequencies_at(
    frequency: f64,
    steps: &[PitchStep],
    length: usize,
    sample_rate: u32,
) -> Vec<f64> {
    let Some(last) = steps.last() else {
        return vec![frequency; length];
    };
    let rate = f64::from(sample_rate);
    let mut out = Vec::with_capacity(length);
    for span in spans(steps) {
        while out.len() < length && out.len() as f64 / rate <= span.start {
            out.push(span.from);
        }
        if span.glide > 0.0 {
            let ratio = span.to / span.from;
            while out.len() < length && (out.len() as f64 / rate) < span.end {
                out.push(glide_at(&span, ratio, out.len() as f64 / rate));
            }
        }
    }
    out.resize(length, last.frequency);
    out
}

/// What `by_step` holds at `seconds` into a legato tone whose `steps`
/// each have their own, going from one to the next by `blend` as the
/// pitch glides; steps beyond `by_step` keep its last. `by_step` is
/// not empty.
pub(crate) fn by_step_at<T: Clone>(
    by_step: &[T],
    steps: &[PitchStep],
    seconds: f64,
    blend: impl Fn(&T, &T, f64) -> T,
) -> T {
    let mut current = &by_step[0];
    for (step, next) in steps.iter().zip(by_step).skip(1) {
        let (end, glide) = (self::seconds(step.end), self::seconds(step.glide));
        let start = end - glide;
        if seconds <= start {
            return current.clone();
        }
        if seconds < end && glide > 0.0 {
            return blend(current, next, rise((seconds - start) / glide));
        }
        current = next;
    }
    current.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{double, fields, int, libm_matches};

    const SYNTH: &str = include_str!("../../fixtures/synth.txt");

    /// Steps written `hz-bits:end-us:glide-us,..`.
    fn steps_of(field: &str) -> Vec<PitchStep> {
        field
            .split(',')
            .map(|step| {
                let parts: Vec<&str> = step.split(':').collect();
                PitchStep {
                    frequency: double(parts[0]),
                    end: Micros(int(parts[1])),
                    glide: Micros(int(parts[2])),
                }
            })
            .collect()
    }

    /// Each sample, and the same at each sample's time, against Dart's
    /// `frequenciesAt`.
    #[test]
    fn glides_as_dart() {
        let mut checked = 0;
        for line in fields(SYNTH).filter(|line| line[0] == "glided") {
            let rate = int(line[1]) as u32;
            let (hz, steps) = (double(line[2]), steps_of(line[3]));
            let count = int(line[4]) as usize;
            let got = frequencies_at(hz, &steps, count, rate);
            assert_eq!(got.len(), line.len() - 5);
            for (i, (&got, want)) in got.iter().zip(&line[5..]).enumerate() {
                let want = double(want);
                let at = frequency_at(hz, &steps, i as f64 / f64::from(rate));
                assert!(libm_matches(got, want), "{i}: {got} against {want}");
                assert_eq!(at.to_bits(), got.to_bits(), "{i}");
            }
            checked += 1;
        }
        assert_eq!(checked, 2);
        assert_eq!(frequencies_at(220.0, &[], 3, 1000), [220.0; 3]);
        assert_eq!(frequency_at(220.0, &[], 1.0), 220.0);
    }

    /// Against Dart's `byStepAt` of [0, 1, 5] blended linearly, with a
    /// step more than values.
    #[test]
    fn steps_as_dart() {
        let line = fields(SYNTH).find(|line| line[0] == "stepped").unwrap();
        let steps = steps_of(line[1]);
        for pair in &line[2..] {
            let (at, want) = pair.split_once(':').unwrap();
            let got = by_step_at(&[0.0, 1.0, 5.0], &steps, double(at), |a, b, t| {
                a + (b - a) * t
            });
            assert!(libm_matches(got, double(want)), "{at}: {got}");
        }
        assert_eq!(line.len(), 35);
    }
}
