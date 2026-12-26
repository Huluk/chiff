//! What the voice's recipe (`tuning/voice`) sees of the constants and the
//! model here.

use super::Singer;
use super::model::glottal_harmonics;
use super::persona::{RATE_SPREAD, VIBRATO_RATE};
use crate::synth::formant::{Formant, formant_gain};

const VOWELS: [char; 5] = ['a', 'e', 'i', 'o', 'u'];

/// The constants of the voice `singer` starts from as named numbers, its
/// formants as first fitted, before its middle scales them.
pub fn constants(singer: &Singer) -> Vec<(String, f64)> {
    let kind = singer.kind();
    let mut fields = Vec::new();
    for (vowel, formants) in VOWELS.iter().zip(kind.fitted()) {
        for (hz, k) in formants.iter().zip(1..) {
            fields.push((format!("{vowel}.f{k}"), *hz));
        }
    }
    let higher = kind.fitted_higher().into_iter().zip(5..);
    for (Formant { hz, bandwidth }, k) in higher {
        fields.push((format!("higher.f{k}"), hz));
        fields.push((format!("higher.b{k}"), bandwidth));
    }
    for (hz, k) in kind.bandwidths.iter().zip(1..) {
        fields.push((format!("bandwidth.b{k}"), *hz));
    }
    fields.extend(
        [
            ("opening", kind.opening),
            ("closing", kind.closing),
            ("tilt", kind.tilt),
            ("fundamental_share", kind.fundamental_share),
            ("top_hz", kind.top_hz),
            ("spread.formant_scale", kind.spread.formant_scale),
            ("spread.f2_scale", kind.spread.f2_scale),
            ("spread.closing", kind.spread.closing),
            ("spread.tilt_db", kind.spread.tilt_db),
            ("spread.vibrato_hz", RATE_SPREAD),
            ("vibrato_hz", VIBRATO_RATE),
        ]
        .map(|(name, value)| (name.to_string(), value)),
    );
    fields
}

/// The amplitudes of the first `count` harmonics of the folds' pulse, opening
/// over `opening` of a period and closing over `closing`.
pub fn pulse(count: usize, opening: f64, closing: f64) -> Vec<f64> {
    let harmonics = glottal_harmonics(count, opening, closing);
    harmonics.iter().map(|h| h.amplitude).collect()
}

/// The gain at `hz` of `formants`, each its Hz and bandwidth, in cascade.
pub fn gain(hz: f64, formants: &[(f64, f64)]) -> f64 {
    let formants = formants
        .iter()
        .map(|&(hz, bandwidth)| Formant { hz, bandwidth });
    formant_gain(hz, &formants.collect::<Vec<_>>(), &[])
}
