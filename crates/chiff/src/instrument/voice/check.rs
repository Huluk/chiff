//! What a voice can sing.

use super::{Phone, Singer, Voice, Vowel, VowelFormants, model};
use crate::error::Error;
use crate::math;
use crate::synth::modal_string::HIGHEST_PARTIAL;
use crate::synth::render_rate;
use crate::time::Micros;

/// Whether `voice` can be sung: its vibrato, its singer, its phone
/// ([`sings`]), then the length its approach is sized for.
pub(crate) fn check(voice: &Voice) -> Result<(), Error> {
    if !(0.0..=1.0).contains(&voice.vibrato) {
        return Err(Error::InvalidVibrato {
            vibrato: voice.vibrato,
        });
    }
    if let Some(field) = voice.singer.outside() {
        return Err(Error::InvalidSinger { field });
    }
    if !sings(voice, voice.phone) {
        return Err(Error::InvalidVowel { at: None });
    }
    match voice.approach_for {
        Some(approach) if approach.0 < 0 => Err(Error::InvalidApproach { approach }),
        _ => Ok(()),
    }
}

/// Whether `voice` sings `phone`: its formants given in the box, and
/// rising as sung with room for their wandering.
pub(crate) fn sings(voice: &Voice, phone: Phone) -> bool {
    if let Phone::Vowel(Vowel::Formants(formants)) = phone
        && !formants.within_box()
    {
        return false;
    }
    let [f1, f2, f3] = model::sung_formants(voice, phone);
    let (up, down) = (1.0 + model::WANDER_DEPTH, 1.0 - model::WANDER_DEPTH);
    f1 * up < f2 * down && f2 * up < f3 * down
}

/// The lowest pitch a voice cannot sing at any rate, short of its highest
/// harmonic, above which a line fades to nothing.
const HIGHEST_HZ: f64 = 6000.0;

/// The lowest pitch a voice cannot sing at `rate`: [`HIGHEST_HZ`], or
/// [`HIGHEST_PARTIAL`] of the rate it renders at ([`render_rate`]) if lower.
pub(crate) fn pitch_limit(rate: u32) -> f64 {
    math::min(HIGHEST_HZ, HIGHEST_PARTIAL * f64::from(render_rate(rate)))
}

impl Singer {
    /// The first field outside the box the voice is tested over, if any.
    pub(super) fn outside(&self) -> Option<&'static str> {
        let within = |value: f64, low: f64, high: f64| (low..=high).contains(&value);
        let fields = [
            ("formant_scale", within(self.formant_scale, 0.8, 1.25)),
            ("f2_scale", within(self.f2_scale, 0.7, 1.2)),
            ("tilt_db", within(self.tilt_db, -12.0, 12.0)),
            ("breath", within(self.breath, 0.0, 3.0)),
            ("vibrato_rate", within(self.vibrato_rate, 3.0, 8.0)),
            ("vibrato_depth", within(self.vibrato_depth, 0.0, 140.0)),
            (
                "attack",
                (Micros::from_millis(5)..=Micros::from_millis(300)).contains(&self.attack),
            ),
        ];
        fields
            .into_iter()
            .find_map(|(field, inside)| (!inside).then_some(field))
    }
}

/// The box of a vowel's formants in Hz.
const LOWEST_FORMANT: f64 = 50.0;
const HIGHEST_FORMANT: f64 = 10_000.0;

impl VowelFormants {
    /// Whether every formant given lies in the box.
    fn within_box(&self) -> bool {
        let within = |hz: f64| (LOWEST_FORMANT..=HIGHEST_FORMANT).contains(&hz);
        within(self.f1) && within(self.f2) && self.f3.is_none_or(within)
    }
}
