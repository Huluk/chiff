//! What a voice sings.

/// A sound a voice holds: a vowel or the hum; consonants may follow.
///
/// **Unstable**: the voice is still being tuned, and its interface will
/// grow (more of what sets singers apart). Its options and its sound may
/// change in any release; [`crate::revision`] of
/// [`crate::InstrumentKind::Voice`] rises with its sound.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phone {
    /// A vowel. Every phone, the named vowels and the hum included, is
    /// judged as this singer sings it, after the singer's scales (see
    /// [`VowelFormants`]).
    Vowel(Vowel),
    /// Humming: the lips closed, the sound let out through the nose, on
    /// the formants of U: an antiformant takes out the middle (Fujimura
    /// 1962), the harmonics darker, setting in within 20 ms and swelling
    /// over 80 ms.
    Hum,
}

impl From<Vowel> for Phone {
    fn from(vowel: Vowel) -> Phone {
        Phone::Vowel(vowel)
    }
}

/// A vowel: one of five as sung in the voice's [`VowelSet`], or the
/// caller's own by its formants.
///
/// **Unstable**: the voice is still being tuned, and its interface will
/// grow (more of what sets singers apart). Its options and its sound may
/// change in any release; [`crate::revision`] of
/// [`crate::InstrumentKind::Voice`] rises with its sound.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Vowel {
    A,
    E,
    I,
    O,
    U,
    /// The caller's own vowel by its formants in Hz, before the singer's
    /// formant and F2 scales; F4 the fitted voice's, the formants above
    /// shared with the five. Without an F3 given, the voice's vowel set
    /// gives it (see [`VowelFormants`]).
    Formants(VowelFormants),
}

/// The formants of a vowel in Hz: F1, F2 and, if given, F3; without one,
/// F3 is taken from the singer's five vowels in the voice's vowel set by
/// how near their F1 and F2 lie (a vowel's own F1 and F2 give its own
/// F3). F1 and F2, and an F3 given, lie within 50 Hz to 10 kHz; else the
/// voice is refused when rendering ([`crate::Error::InvalidVowel`]), as it is
/// for any vowel whose formants do not rise as sung, see
/// [`crate::Singer::f2_scale`].
///
/// Formants given are judged as this singer sings them, after the
/// singer's formant and F2 scales: the order of F1, F2 and F3 is judged
/// after scaling, so what is accepted depends on the singer. The check
/// comes before F1 is raised to follow a high note, so a vowel can still
/// end with F1 above F2 on high notes (as a woman's classical U and O at
/// F2 scale 0.7 from about C5).
///
/// **Unstable**: the voice is still being tuned, and its interface will
/// grow (more of what sets singers apart). Its options and its sound may
/// change in any release; [`crate::revision`] of
/// [`crate::InstrumentKind::Voice`] rises with its sound.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VowelFormants {
    pub f1: f64,
    pub f2: f64,
    pub f3: Option<f64>,
}

impl VowelFormants {
    pub fn new(f1: f64, f2: f64) -> VowelFormants {
        VowelFormants { f1, f2, f3: None }
    }

    pub fn f3(self, hz: f64) -> VowelFormants {
        VowelFormants {
            f3: Some(hz),
            ..self
        }
    }
}

/// The formants a voice sings the five vowels with.
///
/// **Unstable**: the voice is still being tuned, and its interface will
/// grow (more of what sets singers apart). Its options and its sound may
/// change in any release; [`crate::revision`] of
/// [`crate::InstrumentKind::Voice`] rises with its sound.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum VowelSet {
    /// Fitted to classically trained singers.
    Classical,
    /// Halfway, in log frequency, between those first fitted and the
    /// classical ones.
    #[default]
    Contemporary,
}
