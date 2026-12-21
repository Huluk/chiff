//! Formants: the resonances of a tract, and their response in cascade.

use crate::math;

/// A resonance at `hz` with `bandwidth` in Hz.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Formant {
    pub(crate) hz: f64,
    pub(crate) bandwidth: f64,
}

/// The gain and phase of `formants` and `antiformants` in cascade at
/// `hz`, each a second-order resonance or notch with a gain of 1 at 0 Hz.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "for the formants of a model not yet ported")
)]
pub(crate) fn formant_response(
    hz: f64,
    formants: &[Formant],
    antiformants: &[Formant],
) -> (f64, f64) {
    let (mut gain, mut phase) = (1.0, 0.0);
    for &Formant { hz: f, bandwidth } in formants {
        let (re, im) = (f * f - hz * hz, bandwidth * hz);
        // parity: 7
        gain *= f * f / math::sqrt(re * re + im * im);
        phase -= math::atan2(im, re);
    }
    for &Formant { hz: f, bandwidth } in antiformants {
        let (re, im) = (f * f - hz * hz, bandwidth * hz);
        gain *= math::sqrt(re * re + im * im) / (f * f);
        phase += math::atan2(im, re);
    }
    (gain, phase)
}

/// The gain of [`formant_response`].
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "for the formants of a model not yet ported")
)]
pub(crate) fn formant_gain(hz: f64, formants: &[Formant], antiformants: &[Formant]) -> f64 {
    formant_response(hz, formants, antiformants).0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{double, fields, libm_matches};

    const SYNTH: &str = include_str!("../../fixtures/synth.txt");

    /// Formants written `hz-bits:bandwidth-bits,..`, or `-` for none.
    fn formants_of(field: &str) -> Vec<Formant> {
        if field == "-" {
            return Vec::new();
        }
        field
            .split(',')
            .map(|formant| {
                let (hz, bandwidth) = formant.split_once(':').unwrap();
                Formant {
                    hz: double(hz),
                    bandwidth: double(bandwidth),
                }
            })
            .collect()
    }

    /// Below, at and above the formants, with and without an antiformant,
    /// against Dart's `formantResponse`.
    #[test]
    fn responds_as_dart() {
        let mut checked = 0;
        for line in fields(SYNTH).filter(|line| line[0] == "response") {
            let (formants, antiformants) = (formants_of(line[2]), formants_of(line[3]));
            let hz = double(line[1]);
            let (gain, phase) = formant_response(hz, &formants, &antiformants);
            assert!(libm_matches(gain, double(line[4])), "{hz}: gain {gain}");
            assert!(libm_matches(phase, double(line[5])), "{hz}: phase {phase}");
            assert_eq!(formant_gain(hz, &formants, &antiformants), gain);
            checked += 1;
        }
        assert_eq!(checked, 5);
        assert_eq!(formant_response(0.0, &formants_of("-"), &[]), (1.0, 0.0));
    }
}
