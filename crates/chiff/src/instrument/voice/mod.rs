//! The singing voice. Its public types are here, in `singer.rs` and in
//! `phone.rs`; the model is in `model.rs`, the fitted voices in
//! `kind.rs`, how a note starts in `onset.rs`.

mod phone;
mod singer;

// What does the work, private to this module.
mod blend;
mod check;
mod id;
mod kind;
mod model;
mod onset;
mod persona;
mod run;
#[cfg(test)]
mod tests;
#[cfg(feature = "tuning")]
pub(crate) mod tuning;

pub use phone::{Phone, Vowel, VowelFormants, VowelSet};
pub use singer::{Singer, VoiceType};

pub(crate) use blend::tail;
pub(crate) use check::{check, check_steps, pitch_limit, sings};
pub(crate) use id::{id_of, phone_id};
pub(crate) use model::{RELEASE, attack_point, note_samples, render_note};
pub(crate) use run::{GLIDE, GLIDE_REACHED, lines, render_run, run_attack_points};

use crate::time::Micros;

/// A singing voice: a [`Singer`] singing a [`Phone`].
///
/// **Unstable**: the voice is still being tuned, and its interface will
/// grow (more of what sets singers apart). Its options and its sound may
/// change in any release; [`crate::revision`] of
/// [`crate::InstrumentKind::Voice`] rises with its sound.
///
/// A note starts as trained singers start one, sliding onto its pitch
/// from a little above or below (none on a note shorter than 150 ms), the
/// vibrato setting in within 100 ms, and is sung for its length, fading out
/// over 100 ms after it (its room ringing 50 ms longer among others, see
/// [`VoiceBlend`]). Seed 0 is the voice alone; any other seed
/// sings another take, which starts up to 40 ms late (the note
/// still let go at its length) and
/// swings at a rate, from a point of the cycle and, alone, to a depth of
/// its own, and gives every random course (drift,
/// jitter, shimmer, flutter, the formants' wandering, the breath, the
/// onset) another. A note's pitch is from 1 Hz to below 6 kHz, and below
/// 0.45 of the rate it renders at; any other is [`crate::Error::InvalidPitch`].
/// [`Singer::compass`] is what the singer is made for. Chords and hits are
/// [`crate::Error::Unsupported`], as is a tongued onset.
///
/// A run is sung as legato lines, as in Tontreffer: a note of another
/// pitch, joined by [`crate::Join::Auto`] or [`crate::Join::Slur`], is
/// glided to along a raised cosine over 80 ms, from 20 ms before its start
/// to 60 ms after, each note at its own level; its vowel
/// ([`crate::StepNote::phone`]) glides with the pitch. A line ends at a
/// rest, fading out over 80 ms after its last note; after a rest, and on a
/// note started anew (`Join::Onset(Onset::Natural)`), a line starts as a
/// note does, approaching its pitch. A repeated pitch starts a line
/// without the approach, as a singer keeps the pitch, the note before
/// ending 50 ms early (a quarter of it where it is at most 100 ms long).
/// Each line comes at note loudness, its peak at most 0.89; every
/// line is sung from the run's seed, so with a seed other than 0 each
/// starts late by the same take. The approach of a line is sized for its
/// first note, or as [`Voice::approach_for`] says. For now a line is not
/// hummed and sung at once: [`Phone::Hum`] on a step, and a vowel on a
/// step of a voice that hums, are [`crate::Error::Unsupported`] `{ .., Phone }`.
///
/// Fitted in Tontreffer to groups of singers in VocalSet, KUG-VQS, the
/// Choral Singing Dataset and Cantoría, see [`Singer::male`]; the
/// recordings are not part of chiff. See CREDITS.md.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Voice {
    /// Who sings.
    pub singer: Singer,
    /// What is sung; by default [`Vowel::A`].
    pub phone: Phone,
    /// The formants of the named vowels; by default
    /// [`VowelSet::Contemporary`].
    pub vowel_set: VowelSet,
    /// How deep the vibrato swings, as a share of the singer's
    /// [`Singer::vibrato_depth`], from 0 (straight) to 1 (the default); see
    /// [`Voice::vibrato`].
    pub vibrato: f64,
    /// How the voice sings among others; by default [`VoiceBlend::Alone`].
    pub blend: VoiceBlend,
    /// The approach onto the pitch sized as for a note this long; `None`
    /// (the default): the note's own length; `Some(Micros(0))`: no
    /// approach. See [`Voice::approach_for`].
    pub approach_for: Option<Micros>,
    /// The harmonics above 4 kHz as fitted, up to 10 kHz or 1 kHz below the
    /// rendering's Nyquist frequency, but never below 6.5 kHz: else none
    /// above 6.5 kHz. For the five vowels alone. Not public: it buzzes.
    high_band: bool,
}

impl Voice {
    /// `singer` singing A in the contemporary vowels, with its full
    /// vibrato, alone.
    pub fn new(singer: Singer) -> Voice {
        Voice {
            singer,
            phone: Phone::Vowel(Vowel::A),
            vowel_set: VowelSet::default(),
            vibrato: 1.0,
            blend: VoiceBlend::default(),
            approach_for: None,
            high_band: false,
        }
    }

    pub fn singer(self, singer: Singer) -> Voice {
        Voice { singer, ..self }
    }

    /// What is sung: a vowel (`Vowel::O`) or the hum.
    pub fn phone(self, phone: impl Into<Phone>) -> Voice {
        Voice {
            phone: phone.into(),
            ..self
        }
    }

    pub fn vowel_set(self, vowel_set: VowelSet) -> Voice {
        Voice { vowel_set, ..self }
    }

    /// The notes sung with `share` of the singer's vibrato depth, from 0 to
    /// 1: 1, the default, swings by ±[`Singer::vibrato_depth`] cents (85 by
    /// default). A share outside 0..=1, or NaN, is refused when rendering
    /// ([`crate::Error::InvalidVibrato`]). The vibrato sets in with the onset,
    /// within 100 ms, and deepens over one cycle; the harmonics slide along
    /// the formants as it swings.
    pub fn vibrato(self, share: f64) -> Voice {
        Voice {
            vibrato: share,
            ..self
        }
    }

    /// How the voice sings among others; see [`VoiceBlend`].
    pub fn blend(self, blend: VoiceBlend) -> Voice {
        Voice { blend, ..self }
    }

    /// The approach onto the pitch sized as for a note `length` long, so
    /// a longer note starts as a shorter one does: none below 150 ms,
    /// smaller below 800 ms, so the mean pitch over the note (at most its
    /// first 800 ms) moves by at most 1 cent. A `length` of 0 starts the
    /// note on its pitch; a negative one is refused when rendering
    /// ([`crate::Error::InvalidApproach`]).
    pub fn approach_for(self, length: Micros) -> Voice {
        Voice {
            approach_for: Some(length),
            ..self
        }
    }

    /// The voice with its high band, for tuning it.
    #[cfg(any(test, feature = "tuning"))]
    #[doc(hidden)]
    pub fn __high_band(self, high_band: bool) -> Voice {
        Voice { high_band, ..self }
    }
}

/// How a voice sings among others, each voice of a choir a sound of its
/// own: who sings which note, and the mix, are the caller's. Voices that
/// sing together keep apart, so harmonics they share beat rather than
/// cancel: each swings less, sounds through a room of its own, and all
/// but the one others are measured against sing a little off their
/// pitch. Give each voice a seed of its own (as Tontreffer, by its pitch),
/// so each starts, swings and lies off its pitch otherwise.
///
/// A blend other than [`VoiceBlend::Alone`] swings 0.6 times as deep,
/// but never more than half the singer's depth (at a share above 5/6;
/// ±42.5 cents of the default 85), and hears the voice through six early
/// reflections of its own, drawn from the seed: 8–50 ms late, 6–16 dB
/// quieter the later they come, some inverted, dulled above 5 kHz. Its
/// sound rings 50 ms past the note's or run's length, so its samples are
/// that much longer. In a run every line is blended alike, from the
/// run's seed. The values are Tontreffer's, chosen by ear.
///
/// **Unstable**: the voice is still being tuned, and its interface will
/// grow (more of what sets singers apart). Its options and its sound may
/// change in any release; [`crate::revision`] of
/// [`crate::InstrumentKind::Voice`] rises with its sound.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum VoiceBlend {
    /// By itself.
    #[default]
    Alone,
    /// The voice others are measured against: on its pitch, its approach
    /// as alone. **Unstable**, as the voice.
    Lead,
    /// Among others: up to ±8 cents off its pitch, drawn from the seed
    /// (seed 0 sings on it), and its approach 0.6 of alone. **Unstable**,
    /// as the voice.
    Among,
}
