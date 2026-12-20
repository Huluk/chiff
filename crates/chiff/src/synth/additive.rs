//! Additive tones, as Tontreffer's `synth/tone_synth.dart`: the part of
//! `synthesizeTone` the plain tone takes.

use core::f64::consts::PI;

use super::rise;
use crate::math;
use crate::signal::peak_of;
use crate::time::{Micros, samples_for};

/// Rate in Hz of the control points of a partial's level without
/// envelopes.
const TONE_CONTROL_RATE: u32 = 200;

/// Partials more than 90 dB below the loudest are left out, as inaudible.
/// The plain tone has none.
const INAUDIBLE: f64 = 3.1622776601683794e-5;

/// Samples between control points at `sample_rate`.
fn control_step(sample_rate: u32) -> usize {
    (f64::from(sample_rate) / f64::from(TONE_CONTROL_RATE)).round() as usize
}

/// The arguments of Tontreffer's `synthesizeTone` that chiff passes: an
/// additive tone at `frequency`, `duration` long at `sample_rate`,
/// harmonic n at `harmonics[n - 1]`, with raised-cosine fades of `attack`
/// and `release`, normalised to `peak`.
pub(crate) struct Tone<'a> {
    pub(crate) frequency: f64,
    pub(crate) sample_rate: u32,
    pub(crate) duration: Micros,
    pub(crate) harmonics: &'a [f64],
    pub(crate) attack: Micros,
    pub(crate) release: Micros,
    pub(crate) peak: f64,
}

impl<'a> Tone<'a> {
    /// The tone with `synthesizeTone`'s defaults: fades of 20 ms, peak 0.8.
    pub(crate) fn new(
        frequency: f64,
        sample_rate: u32,
        duration: Micros,
        harmonics: &'a [f64],
    ) -> Tone<'a> {
        Tone {
            frequency,
            sample_rate,
            duration,
            harmonics,
            attack: Micros::from_millis(20),
            release: Micros::from_millis(20),
            peak: 0.8,
        }
    }
}

/// `tone` as Tontreffer's `synthesizeTone` makes it, appended to `out`:
/// harmonics more than [`INAUDIBLE`] below the loudest and those at or
/// above Nyquist left out. `values` is a work buffer.
pub(crate) fn synthesize_tone(tone: &Tone, values: &mut Vec<f64>, out: &mut Vec<f32>) {
    let &Tone {
        frequency,
        sample_rate,
        duration,
        harmonics,
        attack,
        release,
        peak,
    } = tone;
    let length = samples_for(duration, sample_rate) as usize;
    values.clear();
    values.resize(length, 0.0);
    let step = control_step(sample_rate);
    let loudest = harmonics.iter().fold(0.0, |m, a| math::max(m, a.abs()));
    let audible: Vec<f64> = harmonics
        .iter()
        .map(|&amplitude| {
            if amplitude.abs() < INAUDIBLE * loudest {
                0.0
            } else {
                amplitude
            }
        })
        .collect();
    let gains = vec![None; audible.len()];
    add_partials(
        values,
        sample_rate,
        frequency,
        &audible,
        None,
        None,
        &gains,
        step,
    );
    faded(values, sample_rate, attack, release);
    let gain = peak_gain(values, peak);
    // parity: 7
    scaled(values, math::min(gain, peak_gain(values, peak)), out);
}

/// Adds the harmonics of `hz` to `values`, harmonic n at `amplitudes[n -
/// 1]`, starting at `phases[n - 1]` if given, else at 0. `bend` shifts
/// the frequency by that fraction per sample. The level of harmonic n
/// follows `gains[n - 1]`, if given, one per `step` samples, linearly
/// interpolated in between. Harmonics at or above Nyquist are left out.
///
/// Sine and cosine of the fundamental's phase are taken once per sample,
/// those of the harmonics follow by the recurrence sin((n+1)p) = 2 cos p
/// sin(np) − sin((n−1)p); four samples side by side, as Tontreffer's
/// `_addPartials`.
///
/// The plain tone passes no `bend`, `phases` or `gains`.
// parity: 7
#[allow(clippy::too_many_arguments)]
fn add_partials(
    values: &mut [f64],
    sample_rate: u32,
    hz: f64,
    amplitudes: &[f64],
    bend: Option<&[f64]>,
    phases: Option<&[f64]>,
    gains: &[Option<&[f64]>],
    step: usize,
) {
    let rate = f64::from(sample_rate);
    let mut count = 0;
    for (index, &amplitude) in amplitudes.iter().enumerate() {
        if (index + 1) as f64 * hz >= rate / 2.0 {
            break;
        }
        if amplitude != 0.0 {
            count = index + 1;
        }
    }
    if count == 0 {
        return;
    }
    let mut on_sine = vec![0.0; count];
    let mut on_cosine = vec![0.0; count];
    for n in 0..count {
        let phase = phases.map_or(0.0, |phases| phases[n]);
        on_sine[n] = amplitudes[n] * math::cos(phase);
        on_cosine[n] = amplitudes[n] * math::sin(phase);
    }
    let mut gain = vec![1.0; count];
    let mut slope = vec![0.0; count];
    let omega = 2.0 * PI * hz / rate;
    let length = values.len();
    let after = |phase: f64, i: usize| {
        let next = match bend {
            None => phase + omega,
            Some(bend) => phase + omega * (1.0 + bend[i]),
        };
        if next > PI { next - 2.0 * PI } else { next }
    };

    let mut phase = 0.0;
    let (mut from, mut j) = (0, 0);
    while from < length {
        for n in 0..count {
            if let Some(points) = gains[n] {
                gain[n] = points[j];
                slope[n] = (points[j + 1] - points[j]) / step as f64;
            }
        }
        let to = length.min(from + step);
        let mut i = from;
        while i < to {
            let width = 4.min(to - i);
            let samples = width as f64;
            let p0 = phase;
            let p1 = after(p0, i);
            let p2 = if width > 1 { after(p1, i + 1) } else { p1 };
            let p3 = if width > 2 { after(p2, i + 2) } else { p2 };
            phase = if width > 3 { after(p3, i + 3) } else { p3 };
            let (k0, k1) = (2.0 * math::cos(p0), 2.0 * math::cos(p1));
            let (k2, k3) = (2.0 * math::cos(p2), 2.0 * math::cos(p3));
            let (mut s0, mut s1) = (math::sin(p0), math::sin(p1));
            let (mut s2, mut s3) = (math::sin(p2), math::sin(p3));
            let (mut c0, mut c1, mut c2, mut c3) = (k0 / 2.0, k1 / 2.0, k2 / 2.0, k3 / 2.0);
            let (mut s_before0, mut s_before1, mut s_before2, mut s_before3) = (0.0, 0.0, 0.0, 0.0);
            let (mut c_before0, mut c_before1, mut c_before2, mut c_before3) = (1.0, 1.0, 1.0, 1.0);
            let (mut sum0, mut sum1, mut sum2, mut sum3) = (0.0, 0.0, 0.0, 0.0);
            for n in 0..count {
                let (a, b) = (on_sine[n], on_cosine[n]);
                let (g, lift) = (gain[n], slope[n]);
                sum0 += g * (a * s0 + b * c0);
                sum1 += (g + lift) * (a * s1 + b * c1);
                sum2 += (g + 2.0 * lift) * (a * s2 + b * c2);
                sum3 += (g + 3.0 * lift) * (a * s3 + b * c3);
                gain[n] = g + samples * lift;
                let mut next = k0 * s0 - s_before0;
                s_before0 = s0;
                s0 = next;
                next = k1 * s1 - s_before1;
                s_before1 = s1;
                s1 = next;
                next = k2 * s2 - s_before2;
                s_before2 = s2;
                s2 = next;
                next = k3 * s3 - s_before3;
                s_before3 = s3;
                s3 = next;
                next = k0 * c0 - c_before0;
                c_before0 = c0;
                c0 = next;
                next = k1 * c1 - c_before1;
                c_before1 = c1;
                c1 = next;
                next = k2 * c2 - c_before2;
                c_before2 = c2;
                c2 = next;
                next = k3 * c3 - c_before3;
                c_before3 = c3;
                c3 = next;
            }
            values[i] += sum0;
            if width > 1 {
                values[i + 1] += sum1;
            }
            if width > 2 {
                values[i + 2] += sum2;
            }
            if width > 3 {
                values[i + 3] += sum3;
            }
            i += 4;
        }
        from += step;
        j += 1;
    }
}

/// Appends `values` to `out`, faded out over `release` along a raised
/// cosine and normalised to `peak`: Tontreffer's `finishTone` of a tone
/// rendered at `sample_rate`, without an attack.
pub(crate) fn finish_tone(
    values: &mut [f64],
    sample_rate: u32,
    release: Micros,
    peak: f64,
    out: &mut Vec<f32>,
) {
    faded(values, sample_rate, Micros(0), release);
    scaled(values, peak_gain(values, peak), out);
}

/// `values` with raised-cosine fades of `attack` and `release`, each at
/// most half of them.
fn faded(values: &mut [f64], sample_rate: u32, attack: Micros, release: Micros) {
    let length = values.len();
    let attack_length = (samples_for(attack, sample_rate) as usize).min(length / 2);
    let release_length = (samples_for(release, sample_rate) as usize).min(length / 2);
    for (i, value) in values.iter_mut().enumerate() {
        *value *= envelope(i, length, attack_length, release_length);
    }
}

fn envelope(i: usize, length: usize, fade_in: usize, fade_out: usize) -> f64 {
    let left = length - 1 - i;
    (if i < fade_in {
        rise(i as f64 / fade_in as f64)
    } else {
        1.0
    }) * (if left < fade_out {
        rise(left as f64 / fade_out as f64)
    } else {
        1.0
    })
}

/// The gain that brings the peak of `values` to `peak`, 0 if silent.
fn peak_gain(values: &[f64], peak: f64) -> f64 {
    let max = peak_of(values);
    if max == 0.0 { 0.0 } else { peak / max }
}

/// Appends `values` times `gain` to `out`.
// parity: 5
fn scaled(values: &[f64], gain: f64, out: &mut Vec<f32>) {
    out.extend(values.iter().map(|&v| (v * gain) as f32));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{double, fields, int, libm_matches};
    use crate::instrument::plain_tone::PLAIN_HARMONICS;

    const SYNTH: &str = include_str!("../../fixtures/synth.txt");

    /// The tone before its gain: bit for bit on the fixtures' platform,
    /// elsewhere within 2^-20, relative.
    #[test]
    fn fades_as_dart() {
        let mut checked = 0;
        for line in fields(SYNTH).filter(|line| line[0] == "faded") {
            let mut values = Vec::new();
            let tone = Tone::new(
                double(line[2]),
                int(line[1]) as u32,
                Micros(int(line[3])),
                &PLAIN_HARMONICS,
            );
            synthesize_tone(&tone, &mut values, &mut Vec::new());
            let case = line[..4].join(" ");
            assert_eq!(values.len(), line.len() - 4, "{case}");
            for (k, (&got, want)) in values.iter().zip(&line[4..]).enumerate() {
                assert!(libm_matches(got, double(want)), "{case}, {k}: {got:e}");
            }
            checked += 1;
        }
        assert_eq!(checked, 1);
    }
}
