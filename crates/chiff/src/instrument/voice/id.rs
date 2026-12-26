//! A voice as part of a clip's id.

use core::fmt::Write;

use super::kind::Base;
use super::{Phone, Singer, Voice, VoiceBlend, Vowel, VowelFormants, VowelSet};

/// `voice` as a field of a clip's id: its base, then what differs from
/// the base's or the default, each marked by its letters, numbers as their
/// bits.
pub(crate) fn id_of(voice: &Voice) -> String {
    let singer = &voice.singer;
    let own = Singer::of(singer.base);
    let mut id = String::from(match singer.base {
        Base::Male => "voice_male",
        Base::Female => "voice_female",
    });
    let numbers = [
        ("fs", singer.formant_scale, own.formant_scale),
        ("f2", singer.f2_scale, own.f2_scale),
        ("cl", singer.closing, own.closing),
        ("ti", singer.tilt_db, own.tilt_db),
        ("h1", singer.h1_boost_db, own.h1_boost_db),
        ("br", singer.breath, own.breath),
        ("vr", singer.vibrato_rate, own.vibrato_rate),
        ("vd", singer.vibrato_depth, own.vibrato_depth),
        ("v", voice.vibrato, 1.0),
    ];
    for (mark, value, default) in numbers {
        if value.to_bits() != default.to_bits() {
            let _ = write!(id, "_{mark}{:016x}", value.to_bits());
        }
    }
    if singer.attack != own.attack {
        let _ = write!(id, "_at{}", singer.attack.0);
    }
    if voice.vowel_set == VowelSet::Classical {
        id.push_str("_classical");
    }
    match voice.blend {
        VoiceBlend::Alone => {}
        VoiceBlend::Lead => id.push_str("_lead"),
        VoiceBlend::Among => id.push_str("_among"),
    }
    if let Some(length) = voice.approach_for {
        let _ = write!(id, "_ap{}", length.0);
    }
    if voice.high_band {
        id.push_str("_high");
    }
    let _ = write!(id, "_p{}", phone_id(voice.phone));
    id
}

/// `phone` as part of a clip's id: its letter, `hum`, or its formants'
/// bits.
pub(crate) fn phone_id(phone: Phone) -> String {
    match phone {
        Phone::Hum => "hum".into(),
        Phone::Vowel(Vowel::A) => "a".into(),
        Phone::Vowel(Vowel::E) => "e".into(),
        Phone::Vowel(Vowel::I) => "i".into(),
        Phone::Vowel(Vowel::O) => "o".into(),
        Phone::Vowel(Vowel::U) => "u".into(),
        Phone::Vowel(Vowel::Formants(VowelFormants { f1, f2, f3 })) => {
            let mut id = format!("{:016x}_{:016x}", f1.to_bits(), f2.to_bits());
            if let Some(f3) = f3 {
                let _ = write!(id, "_{:016x}", f3.to_bits());
            }
            id
        }
    }
}
