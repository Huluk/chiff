//! Measuring recordings: ported from Tontreffer's
//! `tool/voice_fit/extract.dart`, in its units and windows. Notes are
//! measured at the rate the audio was halved to, where the Dart assumed
//! 22050 Hz: old tables of 48 kHz corpora (such as CSD) read 147 cents flat
//! and are not comparable; those of 44.1 kHz corpora are. WAV and
//! uncompressed AIFF only, where the Dart also read NSP and anything ffmpeg
//! reads.
//!
//! - [`audio`]: WAV or AIFF in, mixed to mono, halved to a working rate;
//! - [`pitch`]: the McLeod detector and a pitch track at a fixed hop;
//! - [`spectrum`]: harmonic levels and the noise between harmonics;
//! - [`held`]: single notes of an instrument at known pitches: their
//!   harmonics, attack and build-up (from Tontreffer's
//!   `tool/sound/measure.dart`);
//! - [`scale`]: scales of them, one file each (not from the Dart);
//! - [`emphasis`]: how their partials change from mf to pp and ff (not from
//!   the Dart);
//! - [`notes`]: held notes cut from singing, each measured;
//! - [`plucked`]: plucked strings left to ring: where their partials lie and
//!   how each dies away (not from the Dart);
//! - [`release`]: strings let go, how fast they are damped and the noise of
//!   the mechanism (not from the Dart);
//! - [`strike`]: struck notes: their attack, and the body sounding along
//!   (not from the Dart).

pub mod audio;
pub mod emphasis;
pub mod held;
pub mod notes;
pub mod pitch;
pub mod plucked;
pub mod release;
pub mod scale;
pub mod spectrum;
pub mod strike;

use std::f64::consts::LN_2;

/// `power` in dB, with a floor far below any signal.
pub fn db(power: f64) -> f64 {
    10.0 * (power + 1e-30).ln() / std::f64::consts::LN_10
}

/// `hz` in cents above `reference`.
pub fn cents(hz: f64, reference: f64) -> f64 {
    1200.0 * (hz / reference).ln() / LN_2
}

/// The middle of `values` once sorted; of an even count the upper of the
/// two middle ones. None if empty.
pub fn median(values: &[f64]) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted.get(sorted.len() / 2).copied()
}

/// Offset of the vertex of the parabola through (-1, a), (0, b), (1, c).
pub fn parabolic_offset(a: f64, b: f64, c: f64) -> f64 {
    let denominator = a - 2.0 * b + c;
    if denominator == 0.0 {
        0.0
    } else {
        0.5 * (a - c) / denominator
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_takes_the_upper_middle() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(&[4.0, 1.0, 3.0, 2.0]), Some(3.0));
        assert_eq!(median(&[]), None);
    }
}
