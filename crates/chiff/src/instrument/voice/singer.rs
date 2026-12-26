//! Who sings.

use core::ops::RangeInclusive;

use super::kind::{Base, Kind, kind_of};
use super::persona::{VIBRATO_DEPTH, VIBRATO_RATE};
use crate::pitch::Key;
use crate::time::Micros;

/// Who sings: a man's or a woman's voice as fitted to groups of singers
/// ([`Singer::male`], [`Singer::female`]), or that of a voice type
/// ([`VoiceType::singer`]), and what sets this singer apart from the
/// others. A value outside the box the voice is tested
/// over (given with each field) is refused when rendering
/// ([`crate::Error::InvalidSinger`] naming the field).
///
/// The fields and what they stand for stay, and new ones may come; how a
/// singer sounds may change with [`crate::revision`] of
/// [`crate::InstrumentKind::Voice`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Singer {
    pub(super) base: Base,
    /// Factor on every formant of the average man or woman: below 1 for a
    /// longer vocal tract, as deeper voices have. 1; 0.8..=1.25.
    pub formant_scale: f64,
    /// Factor on F2 on top of the formant scale: where the tongue is
    /// placed, front or back. 1; 0.7..=1.2. The formants wander by up to
    /// ±3 % as sung: a vowel whose F1, F2 and F3 at the singer's scales do
    /// not rise by more than that (as F2 of a woman's classical I at
    /// 1.2) is refused when rendering ([`crate::Error::InvalidVowel`]).
    pub f2_scale: f64,
    /// Share of a period in which the folds close: with a softer closure,
    /// as in falsetto, the fundamental stands out more. The fitted
    /// voice's; drawn within 0.05..=0.375.
    pub(super) closing: f64,
    /// dB by which the harmonics fall off more per octave of harmonic
    /// number, darker; brighter if negative. 0; −12..=12.
    pub tilt_db: f64,
    /// dB on the fundamental alone. 0; drawn within −12..=12.
    pub(super) h1_boost_db: f64,
    /// Factor on the fitted voice's breath. 1; 0..=3.
    pub breath: f64,
    /// The vibrato's rate in Hz, which each take of a seed other than 0
    /// moves by up to 0.3 Hz. 5.5; 3..=8.
    pub vibrato_rate: f64,
    /// How far the vibrato swings each way at its full share, in cents. 85;
    /// 0..=140. Alone, a take of a seed other than 0 moves it by up to 0.35
    /// of itself, to 140 at most.
    pub vibrato_depth: f64,
    /// How long a note takes to set in. 60 ms; 5..=300 ms.
    pub attack: Micros,
}

impl Singer {
    /// The average man's voice, fitted in Tontreffer to sung long tones,
    /// arpeggios and scales of eleven men in VocalSet (C3–F4), refitted over
    /// VocalSet, the Choral Singing Dataset and Cantoría; its high notes and
    /// high band (not sung yet) to the straight long tones of seven of them,
    /// its classical vowels to seven classically trained men in VocalSet and
    /// two in KUG-VQS, its formants 0.93 of those, where the men of VocalSet
    /// lie. Made for C1 to F6.
    pub fn male() -> Singer {
        Singer::of(Base::Male)
    }

    /// The average woman's voice, fitted as [`Singer::male`] to nine women in
    /// VocalSet (C4–F5), its high notes and high band to seven of them, its
    /// classical vowels to seven women in VocalSet and four in KUG-VQS. It
    /// is made for F2 to F6.
    pub fn female() -> Singer {
        Singer::of(Base::Female)
    }

    pub(super) fn of(base: Base) -> Singer {
        let kind = kind_of(base);
        Singer {
            base,
            formant_scale: 1.0,
            f2_scale: 1.0,
            closing: kind.closing,
            tilt_db: 0.0,
            h1_boost_db: 0.0,
            breath: 1.0,
            vibrato_rate: VIBRATO_RATE,
            vibrato_depth: VIBRATO_DEPTH,
            attack: Micros::from_millis(60),
        }
    }

    /// Somebody else with this singer's kind of voice, drawn from `seed`, the
    /// same whenever asked, a man's and a woman's of one seed unlike each
    /// other: the formant scales, the tilt, how softly the folds close and
    /// how strong the fundamental is moved from this singer's by about as
    /// much as singers differ in VocalSet, and a vibrato of 4.8–6.5 Hz and
    /// 30–140 cents, or as much around this singer's own where it is set
    /// (none for a singer without). Each is drawn by itself, so nobody
    /// recorded is rebuilt; every value stays in its box. The breath and the
    /// attack stay this singer's.
    ///
    /// Within a [`crate::revision`] of [`crate::InstrumentKind::Voice`] a
    /// seed gives the same singer. In a later one they keep their character:
    /// to which side of this singer each trait lies, and about how far for
    /// its spread; only from revision 6 to 7 every seed came to draw somebody
    /// else. The spreads and the sound may change, and personas may come to
    /// differ in more, the breath and the attack among it. To keep a persona,
    /// keep the singer it was drawn from, its seed and what was set after,
    /// not the fields.
    ///
    /// ```
    /// use chiff::Singer;
    ///
    /// let alto = Singer::female().persona(3).breath(1.2);
    /// assert_eq!(alto, Singer::female().persona(3).breath(1.2));
    /// assert_ne!(alto, Singer::female().persona(4).breath(1.2));
    /// ```
    pub fn persona(self, seed: u64) -> Singer {
        self.drawn(seed)
    }

    /// The keys the singer is made for, as MIDI note numbers (60 is C4):
    /// a man's C1 to F6 (24..=89), a woman's F2 to F6 (41..=89). A guide:
    /// pitches beyond are sung too, up to the voice's limit
    /// ([`crate::Instrument`]), further from any singer the further out. A
    /// person's own range, narrower, is the caller's to keep;
    /// [`VoiceType::range`] gives a type's.
    pub fn compass(&self) -> RangeInclusive<u8> {
        if self.kind().female_weight == 0.0 {
            Key::C1.midi()..=Key::F6.midi()
        } else {
            Key::F2.midi()..=Key::F6.midi()
        }
    }

    pub fn formant_scale(self, formant_scale: f64) -> Singer {
        Singer {
            formant_scale,
            ..self
        }
    }

    pub fn f2_scale(self, f2_scale: f64) -> Singer {
        Singer { f2_scale, ..self }
    }

    pub fn tilt_db(self, tilt_db: f64) -> Singer {
        Singer { tilt_db, ..self }
    }

    pub fn breath(self, breath: f64) -> Singer {
        Singer { breath, ..self }
    }

    pub fn vibrato_rate(self, hz: f64) -> Singer {
        Singer {
            vibrato_rate: hz,
            ..self
        }
    }

    pub fn vibrato_depth(self, cents: f64) -> Singer {
        Singer {
            vibrato_depth: cents,
            ..self
        }
    }

    pub fn attack(self, attack: Micros) -> Singer {
        Singer { attack, ..self }
    }

    pub(super) fn kind(&self) -> &'static Kind {
        kind_of(self.base)
    }
}

/// A type of voice as choirs divide them: where its singers' formants lie,
/// and the notes it is comfortable on.
///
/// The step from bass to tenor (7 %) and from alto to soprano (3.5 %) was
/// measured between the sections of the Choral Singing Dataset, checked
/// against Cantoría and singers of VocalSet, and rounded; baritone and
/// mezzo lie between by convention. The types overlap: some tenors are
/// darker than some basses.
///
/// ```
/// use chiff::VoiceType;
///
/// let alto = VoiceType::Alto.singer().persona(3);
/// assert!(VoiceType::Alto.range().contains(&60));
/// # let _ = alto;
/// ```
///
/// The types and what they stand for stay; their formants may be measured
/// anew, and [`crate::revision`] of [`crate::InstrumentKind::Voice`] then
/// rises.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VoiceType {
    Bass,
    Baritone,
    Tenor,
    Alto,
    Mezzo,
    Soprano,
}

impl VoiceType {
    /// Every type, from the lowest to the highest.
    pub const ALL: [VoiceType; 6] = [
        VoiceType::Bass,
        VoiceType::Baritone,
        VoiceType::Tenor,
        VoiceType::Alto,
        VoiceType::Mezzo,
        VoiceType::Soprano,
    ];

    /// A singer of this type: [`Singer::male`] or [`Singer::female`] with the
    /// type's formants. [`Singer::persona`] draws people of the type around
    /// it, a bass's formants at 0.97 of a baritone's, a tenor's at 1.03, an
    /// alto's at 0.965 of a soprano's and a mezzo's at 0.98. A baritone is
    /// [`Singer::male`], a soprano [`Singer::female`]. One seed draws alike
    /// for the types of one sex, so singers who sing together need seeds of
    /// their own.
    pub fn singer(self) -> Singer {
        match self {
            VoiceType::Bass => Singer::male().formant_scale(0.90 / 0.93),
            VoiceType::Baritone => Singer::male(),
            VoiceType::Tenor => Singer::male().formant_scale(0.96 / 0.93),
            VoiceType::Alto => Singer::female().formant_scale(0.965),
            VoiceType::Mezzo => Singer::female().formant_scale(0.98),
            VoiceType::Soprano => Singer::female(),
        }
    }

    /// The keys the type is comfortable on, as MIDI note numbers (60 is
    /// C4), by convention: bass C2 to E4, baritone G2 to G4, tenor C3 to
    /// C5, alto F3 to F5, mezzo A3 to A5, soprano C4 to C6. A guide to who
    /// sings what: its singers are made for all of [`Singer::compass`].
    pub fn range(self) -> RangeInclusive<u8> {
        match self {
            VoiceType::Bass => 36..=64,
            VoiceType::Baritone => 43..=67,
            VoiceType::Tenor => 48..=72,
            VoiceType::Alto => 53..=77,
            VoiceType::Mezzo => 57..=81,
            VoiceType::Soprano => 60..=84,
        }
    }
}
