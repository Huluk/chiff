//! The singing voice. Its public types are here; the model is in
//! [`model`], the fitted voices in [`kind`], how a note starts in
//! [`onset`].

use core::fmt::Write;
use core::ops::RangeInclusive;

use super::{Capability, InstrumentKind};
use crate::error::Error;
use crate::math;
use crate::pitch::Key;
use crate::random::{Random, seed_for};
use crate::sound::{Step, StepNote};
use crate::synth::modal_string::HIGHEST_PARTIAL;
use crate::synth::render_rate;
use crate::time::Micros;

mod blend;
mod kind;
mod model;
mod onset;
mod run;

pub(crate) use blend::tail;
pub(crate) use model::{note_samples, render_note};
pub(crate) use run::{GLIDE, GLIDE_REACHED, lines, render_run};

/// A singing voice: a [`Singer`] singing a [`Phone`].
///
/// **Unstable**: the voice is still being tuned, and its interface will
/// grow (more of what sets singers apart). Its options and its sound may
/// change in any release; [`crate::revision`] of
/// [`crate::InstrumentKind::Voice`] rises with its sound.
///
/// A note starts as trained singers start one, sliding onto its pitch
/// from a little above or below (none on a note shorter than 150 ms), the
/// vibrato setting in within 100 ms, and ends at its length, faded out
/// over the last 100 ms of it (its room ringing 50 ms past it among
/// others, see [`VoiceBlend`]). Seed 0 is the voice alone; any other seed
/// sings another take, which starts up to 40 ms late (the note still
/// ending at its length; a take that starts later than the note is long
/// gives silence of the note's length, 50 ms longer among others) and
/// swings at a rate, from a point of the cycle and, alone, to a depth of
/// its own, and gives every random course (drift,
/// jitter, shimmer, flutter, the formants' wandering, the breath, the
/// onset) another. A note's pitch is from 1 Hz to below 6 kHz, and below
/// 0.45 of the rate it renders at; any other is [`Error::InvalidPitch`].
/// [`Singer::compass`] is what the singer is made for. Chords and hits are
/// [`Error::Unsupported`], as is a tongued onset.
///
/// A run is sung as legato lines, as in Tontreffer: a note of another
/// pitch, joined by [`crate::Join::Auto`] or [`crate::Join::Slur`], is
/// glided to along a raised cosine over 80 ms, from 20 ms before its start
/// to 60 ms after, each note at its own level; its vowel
/// ([`crate::StepNote::phone`]) glides with the pitch. A line ends at a
/// rest, its notes faded out over the last 80 ms; after a rest, and on a
/// note started anew (`Join::Onset(Onset::Natural)`), a line starts as a
/// note does, approaching its pitch. A repeated pitch starts a line
/// without the approach, as a singer keeps the pitch, the note before
/// ending 50 ms early (a quarter of it where it is at most 100 ms long).
/// Each line comes at note loudness, its peak at most 0.89; every
/// line is sung from the run's seed, so with a seed other than 0 each
/// starts late by the same take. The approach of a line is sized for its
/// first note, or as [`Voice::approach_for`] says. For now a line is not
/// hummed and sung at once: [`Phone::Hum`] on a step, and a vowel on a
/// step of a voice that hums, are [`Error::Unsupported`] `{ .., Phone }`.
///
/// A note can come out up to 2 samples shorter than its length, as in
/// Tontreffer: every even rate from 32 kHz renders at half the rate and
/// loses 1 sample where the count at the full rate is odd, as a plucked
/// tone's, and a seed other than 0 can lose 1 more to the take's late
/// start (600 ms at 44.1 kHz with a nonzero seed: 26458 samples, not
/// 26460).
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
    /// ([`Error::InvalidVibrato`]). The vibrato sets in with the onset,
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
    /// ([`Error::InvalidApproach`]).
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

/// The fitted voice a [`Singer`] starts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Base {
    Male,
    Female,
    #[cfg(test)]
    TontrefferMale,
    #[cfg(test)]
    TontrefferFemale,
}

/// Who sings: a man's or a woman's voice as fitted to groups of singers
/// ([`Singer::male`], [`Singer::female`]), or that of a voice type
/// ([`VoiceType::singer`]), and what sets this singer apart from the
/// others. A value outside the box the voice is tested
/// over (given with each field) is refused when rendering
/// ([`Error::InvalidSinger`] naming the field).
///
/// The fields and what they stand for stay, and new ones may come; how a
/// singer sounds may change with [`crate::revision`] of
/// [`crate::InstrumentKind::Voice`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Singer {
    base: Base,
    /// Factor on every formant of the average man or woman: below 1 for a
    /// longer vocal tract, as deeper voices have. 1; 0.8..=1.25.
    pub formant_scale: f64,
    /// Factor on F2 on top of the formant scale: where the tongue is
    /// placed, front or back. 1; 0.7..=1.2. The formants wander by up to
    /// ±3 % as sung: a vowel whose F1, F2 and F3 at the singer's scales do
    /// not rise by more than that (as F2 of a woman's classical I at
    /// 1.2) is refused when rendering ([`Error::InvalidVowel`]).
    pub f2_scale: f64,
    /// Share of a period in which the folds close: with a softer closure,
    /// as in falsetto, the fundamental stands out more. The fitted
    /// voice's; drawn within 0.05..=0.375.
    closing: f64,
    /// dB by which the harmonics fall off more per octave of harmonic
    /// number, darker; brighter if negative. 0; −12..=12.
    pub tilt_db: f64,
    /// dB on the fundamental alone. 0; drawn within −12..=12.
    h1_boost_db: f64,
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

    fn of(base: Base) -> Singer {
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
    /// its spread. The spreads and the sound may change, and personas may
    /// come to differ in more, the breath and the attack among it. To keep a
    /// persona, keep the singer it was drawn from, its seed and what was set
    /// after, not the fields.
    ///
    /// ```
    /// use chiff::Singer;
    ///
    /// let alto = Singer::female().persona(3).breath(1.2);
    /// assert_eq!(alto, Singer::female().persona(3).breath(1.2));
    /// assert_ne!(alto, Singer::female().persona(4).breath(1.2));
    /// ```
    pub fn persona(self, seed: u64) -> Singer {
        let base = PERSONAS[usize::from(self.kind().female_weight > 0.0)];
        let mut random = Random::new(seed_for(base, seed as i64));
        let first: [f64; 7] = core::array::from_fn(|_| deviate(&mut random));
        // Each trait is drawn again from a sequence of its own, so that none
        // moves another. A new trait comes last, else seeds change people.
        let near = |of: usize, middle: f64, spread: f64, low: f64, high: f64| {
            let middle = middle.clamp(low, high);
            let mut again = Random::new(seed_for(base + 1 + of as i64, seed as i64));
            core::iter::once(first[of])
                .chain((0..64).map(|_| deviate(&mut again)))
                .filter(|off| off.abs() <= 2.0)
                .map(|off| middle + spread * off)
                .find(|value| (low..=high).contains(value))
                .unwrap_or(middle)
        };
        let spread = &self.kind().spread;
        let middle = self.formant_scale.clamp(0.8, 1.25);
        let formant_scale = near(0, middle, spread.formant_scale, 0.8, 1.25);
        let f2_scale = near(1, self.f2_scale, spread.f2_scale, 0.7, 1.2);
        let excess = crate::math::max(1.0, formant_scale / middle);
        let yielded = f2_scale / crate::math::pow(excess, spread.f2_yields);
        let (rate, depth) = (
            self.vibrato_rate.clamp(3.0, 8.0),
            self.vibrato_depth.clamp(0.0, 140.0),
        );
        let (faster, deeper) = (rate / VIBRATO_RATE, depth / VIBRATO_DEPTH);
        Singer {
            formant_scale,
            f2_scale: crate::math::max(0.7, yielded),
            closing: near(2, self.closing, spread.closing, 0.05, 0.375),
            tilt_db: near(3, self.tilt_db, spread.tilt_db, -12.0, 12.0),
            h1_boost_db: near(4, self.h1_boost_db, spread.h1_boost_db, -12.0, 12.0),
            vibrato_rate: near(
                5,
                rate,
                0.5 * faster,
                (4.8 * faster).max(3.0),
                (6.5 * faster).min(8.0),
            ),
            vibrato_depth: near(
                6,
                depth,
                28.0 * deeper,
                (30.0 * deeper).max(0.0),
                (140.0 * deeper).min(140.0),
            ),
            ..self
        }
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

    fn kind(&self) -> &'static kind::Kind {
        kind_of(self.base)
    }

    /// The first field outside the box the voice is tested over, if any.
    fn outside(&self) -> Option<&'static str> {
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

/// A singer's vibrato in Hz and cents, which personas are drawn around: the
/// middle of the singers of VocalSet.
const VIBRATO_RATE: f64 = 5.5;
const VIBRATO_DEPTH: f64 = 85.0;

/// Where the seeds of a man's and a woman's personas start, apart from
/// each other and from those of takes.
const PERSONAS: [i64; 2] = [0x7065_7273, 0x776f_6d65];

/// A number around 0, nearly normal, with a standard deviation of 1: four
/// even draws added up.
fn deviate(random: &mut Random) -> f64 {
    let sum: f64 = (0..4).map(|_| random.next_double() - 0.5).sum();
    sum * crate::math::sqrt(3.0)
}

fn kind_of(base: Base) -> &'static kind::Kind {
    match base {
        Base::Male => &kind::MALE,
        Base::Female => &kind::FEMALE,
        #[cfg(test)]
        Base::TontrefferMale => &kind::TONTREFFER_MALE,
        #[cfg(test)]
        Base::TontrefferFemale => &kind::TONTREFFER_FEMALE,
    }
}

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
/// voice is refused when rendering ([`Error::InvalidVowel`]), as it is
/// for any vowel whose formants do not rise as sung, see
/// [`Singer::f2_scale`].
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

    /// Whether every formant given lies in the box.
    fn within_box(&self) -> bool {
        let within = |hz: f64| (LOWEST_FORMANT..=HIGHEST_FORMANT).contains(&hz);
        within(self.f1) && within(self.f2) && self.f3.is_none_or(within)
    }
}

/// The box of a vowel's formants in Hz.
const LOWEST_FORMANT: f64 = 50.0;
const HIGHEST_FORMANT: f64 = 10_000.0;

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

/// Whether `voice` can sing the phones of `steps`, each in turn: no hum
/// for now, nor a vowel while the voice hums, and a vowel the voice sings
/// ([`sings`]).
pub(crate) fn check_steps(voice: &Voice, steps: &[Step]) -> Result<(), Error> {
    for (at, step) in steps.iter().enumerate() {
        match step {
            Step::Note(StepNote {
                phone: Some(Phone::Hum),
                ..
            }) => {
                return Err(Error::Unsupported {
                    instrument: InstrumentKind::Voice,
                    what: Capability::Phone,
                });
            }
            Step::Note(StepNote { phone: Some(_), .. }) if voice.phone == Phone::Hum => {
                return Err(Error::Unsupported {
                    instrument: InstrumentKind::Voice,
                    what: Capability::Phone,
                });
            }
            Step::Note(StepNote {
                phone: Some(phone), ..
            }) if !sings(voice, *phone) => {
                return Err(Error::InvalidVowel { at: Some(at) });
            }
            _ => {}
        }
    }
    Ok(())
}

/// `voice` as a field of a clip's id: its base, then what differs from
/// the base's or the default, each marked by its letters, numbers as their
/// bits.
pub(crate) fn id_of(voice: &Voice) -> String {
    let singer = &voice.singer;
    let own = Singer::of(singer.base);
    let mut id = String::from(match singer.base {
        Base::Male => "voice_male",
        Base::Female => "voice_female",
        #[cfg(test)]
        Base::TontrefferMale => "voice_tmale",
        #[cfg(test)]
        Base::TontrefferFemale => "voice_tfemale",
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

#[cfg(test)]
mod tests;
