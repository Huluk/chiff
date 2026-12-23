//! The two fitted voices a [`crate::Singer`] starts from: Tontreffer's
//! `VoiceType.male` and `.female` (`lib/synth/voice_type.dart` at
//! 9c4d57a1d), each fitted to a group of singers, none to one alone.

use crate::math;
use crate::synth::formant::Formant;
use crate::synth::lerp;

use super::VowelSet;

/// Levels in dB at pitches in Hz, rising in pitch, see [`level_at`].
pub(super) type PitchLevels = [(f64, f64)];

/// The level of `levels` at `hz`: between two of its pitches along the
/// octaves, below the first and above the last that of the nearest, 0 dB
/// if it has none.
pub(super) fn level_at(levels: &PitchLevels, hz: f64) -> f64 {
    let Some(&(first_hz, first_db)) = levels.first() else {
        return 0.0;
    };
    if hz <= first_hz {
        return first_db;
    }
    for pair in levels.windows(2) {
        let ((low, bottom), (high, top)) = (pair[0], pair[1]);
        if hz < high {
            return lerp(bottom, top, math::ln(hz / low) / math::ln(high / low));
        }
    }
    levels[levels.len() - 1].1
}

/// A smooth change from chest to head voice as the pitch rises from
/// `low_hz` to `high_hz`: the folds closing more softly, at
/// `head_closing`, the fundamental `head_h1_boost_db` stronger and the
/// harmonics falling off by `head_tilt` dB per octave.
pub(super) struct Register {
    pub(super) low_hz: f64,
    pub(super) high_hz: f64,
    pub(super) head_closing: f64,
    pub(super) head_h1_boost_db: f64,
    pub(super) head_tilt: f64,
}

/// How a voice sings its high notes as fitted to them: F1 at least
/// `head_f1` times the note where it is fully in head voice, and its
/// breath and its jitter and shimmer lowered by `breath_db` and
/// `unsteady_db` at each pitch.
pub(super) struct HighNotes {
    pub(super) head_f1: f64,
    pub(super) breath_db: &'static PitchLevels,
    pub(super) unsteady_db: &'static PitchLevels,
}

/// How a voice wavers as it holds a note: the harmonics' levels by up to
/// `flutter`, the pitch by up to `drift_cents` slowly and each period's
/// length by up to `jitter_cents` and level by up to `shimmer`; in the
/// vibrato the harmonics brighten by n ^ `vibrato_tilt`, and a take
/// swings up to `depth_spread` of the depth deeper or shallower, starting
/// anywhere within `swing_from` of a cycle.
pub(super) struct Waver {
    pub(super) flutter: f64,
    pub(super) drift_cents: f64,
    /// Whether a long note comes back to its pitch, or stays as far off it
    /// as it drifted over its first 0.8 s.
    pub(super) drift_settles: bool,
    pub(super) jitter_cents: f64,
    pub(super) shimmer: f64,
    pub(super) vibrato_tilt: f64,
    pub(super) depth_spread: f64,
    pub(super) swing_from: f64,
}

/// The standard deviations singers of a voice differ by around it, less
/// the scatter within one singer, see [`super::Singer::persona`].
pub(super) struct Spread {
    pub(super) formant_scale: f64,
    pub(super) f2_scale: f64,
    /// The power of the formants' excess over their middle by which the F2
    /// scale is lowered, chosen by ear: 0 for not at all.
    pub(super) f2_yields: f64,
    pub(super) closing: f64,
    pub(super) tilt_db: f64,
    pub(super) h1_boost_db: f64,
}

/// The harmonics above `anchor_hz` up to `top_hz`: each at least the
/// formants' gain at `anchor_hz`, raised by `slope_db` per octave above
/// it and by the offset of its vowel (A, E, I, O, U) in each set, in dB at
/// the note.
pub(super) struct HighBand {
    pub(super) anchor_hz: f64,
    pub(super) top_hz: f64,
    pub(super) slope_db: f64,
    pub(super) classical: [&'static PitchLevels; 5],
    pub(super) contemporary: [&'static PitchLevels; 5],
}

/// A fitted voice: the formants F1–F4 of its vowels A, E, I, O, U as fitted,
/// where the middle of its singers lies as a factor on every formant here
/// (read them by [`Kind::formants_in`], [`Kind::fourth`] and
/// [`Kind::higher`]), their bandwidths, three higher formants shared by all
/// vowels, the shape of its vocal-fold pulse, its breath, its register, its
/// high notes, its classical vowels (F1–F5), its high band, how it wavers and
/// how far its singers differ.
pub(super) struct Kind {
    formants: [[f64; 4]; 5],
    pub(super) middle: f64,
    pub(super) bandwidths: [f64; 4],
    higher: [Formant; 3],
    /// F4 of a vowel given by its formants.
    f4: f64,
    /// 0 for men, 1 for women: where the hum's numbers lie between theirs.
    pub(super) female_weight: f64,
    pub(super) opening: f64,
    pub(super) closing: f64,
    pub(super) breath: f64,
    pub(super) top_hz: f64,
    pub(super) tilt: f64,
    pub(super) fundamental_share: f64,
    pub(super) register: Register,
    pub(super) high_notes: HighNotes,
    classical: [[f64; 5]; 5],
    pub(super) high_band: HighBand,
    pub(super) waver: Waver,
    /// How much of its level alone, in dB, a room of its own leaves the
    /// fundamental at least, where a room can.
    pub(super) room_keeps_db: f64,
    pub(super) spread: Spread,
}

impl Kind {
    /// The formants F1–F5 in Hz of vowel `vowel` (0 for A to 4 for U) in
    /// `set` for the middle singer: from the classical ones as fitted, or
    /// for the contemporary ones their geometric mean with those first
    /// fitted (F5 the first higher one).
    pub(super) fn formants_in(&self, set: VowelSet, vowel: usize) -> [f64; 5] {
        let fitted = self.classical[vowel];
        let formants = match set {
            VowelSet::Classical => fitted,
            VowelSet::Contemporary => {
                let first = self.formants[vowel];
                let today = [first[0], first[1], first[2], first[3], self.higher[0].hz];
                core::array::from_fn(|k| math::sqrt(today[k] * fitted[k]))
            }
        };
        formants.map(|hz| self.middle * hz)
    }

    /// F4 in Hz of a vowel given by its formants, for the middle singer.
    pub(super) fn fourth(&self) -> f64 {
        self.middle * self.f4
    }

    /// The three formants above F4 shared by all vowels, for the middle
    /// singer.
    pub(super) fn higher(&self) -> [Formant; 3] {
        self.higher.map(|formant| Formant {
            hz: self.middle * formant.hz,
            bandwidth: formant.bandwidth,
        })
    }

    /// The high band's offsets in `set`.
    pub(super) fn band_offsets(&self, set: VowelSet) -> &[&'static PitchLevels; 5] {
        match set {
            VowelSet::Classical => &self.high_band.classical,
            VowelSet::Contemporary => &self.high_band.contemporary,
        }
    }
}

/// Times the note below which F1 does not go: singers raise it to stay
/// above the note, else the vowel is lost.
pub(super) const F1_ABOVE: f64 = 1.1;

const fn formant(hz: f64, bandwidth: f64) -> Formant {
    Formant { hz, bandwidth }
}

/// Fitted to sung long tones, arpeggios and scales of eleven men in
/// VocalSet (C3–F4), refitted with the formants from VocalSet only (the
/// Choral Singing Dataset and Cantoría fed the pulse and tilt) and chosen
/// by ear: F1 and F2 per vowel within 25 % of the first fit (U within
/// 15 %), a firmer closure, 2 dB per octave brighter. The
/// bandwidths of F1 to F4 (0.6 of Tontreffer's) and how it wavers fitted to the straight long tones of seven men in
/// VocalSet, its vibrato to their scales and arpeggios. Its high notes
/// fitted to the same long tones: breath 15 dB lower from D♯4 up, less
/// from C3 on. Its high band fitted to the same seven men at C3, C4 and
/// F4: the level of each 1-Bark band at 4.4–10 kHz as their median, one
/// offset per vowel and set. Its classical vowels fitted to seven
/// classically trained men in VocalSet and two in KUG-VQS at C3–D4. The
/// middle of its singers lies below the tables: eight of nine men in
/// VocalSet were fitted at 0.77 to 0.93 of them.
pub(super) const MALE: Kind = Kind {
    formants: [
        [710.0, 1410.0, 2710.0, 3430.0],
        [510.0, 1940.0, 2660.0, 3430.0],
        [260.0, 2150.0, 2830.0, 3460.0],
        [530.0, 1060.0, 2590.0, 3210.0],
        [260.0, 920.0, 2370.0, 3040.0],
    ],
    middle: 0.93,
    bandwidths: [48.0, 132.0, 156.0, 138.0],
    higher: [
        formant(4720.0, 230.0),
        formant(4900.0, 600.0),
        formant(6200.0, 800.0),
    ],
    f4: 3350.0,
    female_weight: 0.0,
    opening: 0.495,
    closing: 0.13,
    breath: 0.08,
    top_hz: 6500.0,
    tilt: -2.0,
    fundamental_share: 0.1,
    // F4 to G5.
    register: Register {
        low_hz: 349.23,
        high_hz: 783.99,
        head_closing: 0.36,
        head_h1_boost_db: 5.5,
        head_tilt: 2.5,
    },
    high_notes: HighNotes {
        head_f1: F1_ABOVE,
        // C3, D♯4.
        breath_db: &[(130.81, 0.0), (311.13, -15.0)],
        unsteady_db: &[],
    },
    classical: [
        [647.0, 1141.0, 2622.0, 3124.0, 4145.0],
        [444.0, 1745.0, 2530.0, 3148.0, 3882.0],
        [262.0, 1903.0, 2518.0, 3172.0, 3864.0],
        [456.0, 886.0, 2666.0, 3171.0, 3939.0],
        [317.0, 1010.0, 2584.0, 3233.0, 4131.0],
    ],
    high_band: HighBand {
        anchor_hz: 4000.0,
        top_hz: 10000.0,
        slope_db: 3.0,
        classical: [
            &[(0.0, -1.0)],
            &[(0.0, -8.0)],
            &[(0.0, -1.0)],
            &[(0.0, 0.0)],
            &[(0.0, 1.0)],
        ],
        contemporary: [
            &[(0.0, 0.0)],
            &[(0.0, -8.0)],
            &[(0.0, -3.0)],
            &[(0.0, 6.0)],
            &[(0.0, 13.0)],
        ],
    },
    waver: Waver {
        flutter: 0.09,
        drift_cents: 11.0,
        drift_settles: true,
        jitter_cents: 12.0,
        shimmer: 0.035,
        vibrato_tilt: 0.05,
        depth_spread: 0.35,
        swing_from: 1.0,
    },
    room_keeps_db: -6.0,
    spread: Spread {
        formant_scale: 0.06 / 0.93,
        f2_scale: 0.04,
        f2_yields: 0.5,
        closing: 0.045,
        tilt_db: 1.5,
        h1_boost_db: 2.5,
    },
};

/// Fitted to sung long tones, arpeggios and scales of nine women in
/// VocalSet (C4–F5), refitted as the men's, with the formants from
/// VocalSet only: F1 and F2 per vowel within
/// 15 % of the first fit, 3 dB per octave brighter. The
/// bandwidths of F1 to F4, how it wavers and its vibrato fitted as the men's to seven
/// women in VocalSet. Its high notes fitted to the straight long tones of seven women
/// in VocalSet at C5 and F5: F1 at least 1.45 times the note, the
/// fundamental 3 dB stronger and the harmonics falling off 6 dB per
/// octave more in head voice, breath 25 dB lower at F5 than up to C5. Its
/// high band fitted as the men's to the same seven women at C4, C5 and F5, E's offset rising from C4 to F5.
/// Its classical vowels fitted to seven women in VocalSet and four in
/// KUG-VQS at C4–D4.
pub(super) const FEMALE: Kind = Kind {
    formants: [
        [890.0, 1300.0, 3100.0, 3930.0],
        [500.0, 2060.0, 2970.0, 3950.0],
        [330.0, 2380.0, 3180.0, 4090.0],
        [550.0, 1090.0, 3090.0, 3820.0],
        [350.0, 1030.0, 2810.0, 3750.0],
    ],
    middle: 1.0,
    bandwidths: [102.0, 132.0, 156.0, 144.0],
    higher: [
        formant(4820.0, 440.0),
        formant(5600.0, 700.0),
        formant(7000.0, 900.0),
    ],
    f4: 3900.0,
    female_weight: 1.0,
    opening: 0.625,
    closing: 0.29,
    breath: 0.025,
    top_hz: 6500.0,
    tilt: -3.0,
    fundamental_share: 0.0,
    // G4 to F5, as fitted to the high notes.
    register: Register {
        low_hz: 392.0,
        high_hz: 698.46,
        head_closing: 0.34,
        head_h1_boost_db: 3.0,
        head_tilt: 6.0,
    },
    high_notes: HighNotes {
        head_f1: 1.45,
        // C5, F5.
        breath_db: &[(523.25, 0.0), (698.46, -25.0)],
        unsteady_db: &[],
    },
    classical: [
        [710.0, 1236.0, 3108.0, 3841.0, 4211.0],
        [514.0, 1884.0, 2678.0, 3826.0, 4075.0],
        [320.0, 2378.0, 2964.0, 3938.0, 4131.0],
        [518.0, 948.0, 2912.0, 3723.0, 4231.0],
        [341.0, 935.0, 2790.0, 3771.0, 4160.0],
    ],
    high_band: HighBand {
        anchor_hz: 4000.0,
        top_hz: 10000.0,
        slope_db: 3.0,
        classical: [
            &[(0.0, -16.0)],
            // C4, F5.
            &[(261.63, -23.0), (698.46, -16.0)],
            &[(0.0, -27.0)],
            &[(0.0, -5.0)],
            &[(0.0, -5.0)],
        ],
        contemporary: [
            &[(0.0, -15.0)],
            &[(261.63, -24.0), (698.46, -16.0)],
            &[(0.0, -26.0)],
            &[(0.0, -6.0)],
            &[(0.0, -2.0)],
        ],
    },
    waver: Waver {
        flutter: 0.12,
        drift_cents: 11.0,
        drift_settles: true,
        jitter_cents: 12.0,
        shimmer: 0.012,
        vibrato_tilt: 0.05,
        depth_spread: 0.35,
        swing_from: 1.0,
    },
    room_keeps_db: -6.0,
    spread: Spread {
        formant_scale: 0.045,
        f2_scale: 0.0,
        f2_yields: 0.0,
        closing: 0.03,
        tilt_db: 1.0,
        h1_boost_db: 1.5,
    },
};

/// The voices as Tontreffer's at 9c4d57a1d, which the fixtures hold.
#[cfg(test)]
pub(super) const TONTREFFER_MALE: Kind = Kind {
    middle: 1.0,
    bandwidths: [80.0, 220.0, 260.0, 230.0],
    waver: TONTREFFER_WAVER,
    room_keeps_db: f64::NEG_INFINITY,
    ..MALE
};

#[cfg(test)]
pub(super) const TONTREFFER_FEMALE: Kind = Kind {
    bandwidths: [170.0, 220.0, 260.0, 240.0],
    high_notes: HighNotes {
        unsteady_db: &[(523.25, 0.0), (698.46, -14.0)],
        ..FEMALE.high_notes
    },
    waver: TONTREFFER_WAVER,
    room_keeps_db: f64::NEG_INFINITY,
    ..FEMALE
};

#[cfg(test)]
const TONTREFFER_WAVER: Waver = Waver {
    flutter: 0.04,
    drift_cents: 4.0,
    drift_settles: false,
    jitter_cents: 12.0,
    shimmer: 0.06,
    vibrato_tilt: 0.2,
    depth_spread: 0.0,
    swing_from: 0.0,
};
