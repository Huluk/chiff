//! The organ's measured data, as a data package hands it to chiff.

use core::fmt;

use super::swell::SwellBox;

/// The measured voices and levels of the organ's stops: built only by a
/// data package (`chiff-organ`), handed to a renderer through
/// [`crate::Data::organ`].
#[non_exhaustive]
#[derive(PartialEq)]
pub struct OrganStops {
    pub(crate) principal: FlueVoice,
    pub(crate) gedackt: FlueVoice,
    pub(crate) octave: FlueVoice,
    pub(crate) quint: FlueVoice,
    pub(crate) superoctave: FlueVoice,
    pub(crate) bourdon: FlueVoice,
    pub(crate) flute: FlueVoice,
    pub(crate) trumpet: ReedVoice,
    pub(crate) oboe: ReedVoice,
    pub(crate) krummhorn: ReedVoice,
    pub(crate) levels: [&'static [f64]; 11],
    pub(crate) puff: &'static [(i32, f64)],
    pub(crate) swell: SwellBox,
    pub(crate) credits: &'static [Credit],
}

impl OrganStops {
    /// The stops of these voices: the Principal's for the Principal 8′ and
    /// the Mixture, the others for their own stops;
    /// `levels` the dB of each rank of each stop in [`super::OrganStop::ALL`]'s
    /// order, `puff` the chiff's puff in dB by MIDI note, `swell` what the closed
    /// swell box takes.
    #[doc(hidden)]
    #[allow(clippy::too_many_arguments)]
    pub const fn new(
        principal: FlueVoice,
        gedackt: FlueVoice,
        octave: FlueVoice,
        quint: FlueVoice,
        superoctave: FlueVoice,
        bourdon: FlueVoice,
        flute: FlueVoice,
        trumpet: ReedVoice,
        oboe: ReedVoice,
        krummhorn: ReedVoice,
        levels: [&'static [f64]; 11],
        puff: &'static [(i32, f64)],
        swell: SwellBox,
        credits: &'static [Credit],
    ) -> OrganStops {
        let mut i = 0;
        while i < 11 {
            assert!(levels[i].len() == super::OrganStop::ALL[i].ranks().len());
            i += 1;
        }
        OrganStops {
            principal,
            gedackt,
            octave,
            quint,
            superoctave,
            bourdon,
            flute,
            trumpet,
            oboe,
            krummhorn,
            levels,
            puff,
            swell,
            credits,
        }
    }

    /// The recordings these stops are measured on, to be credited
    /// wherever they sound.
    pub fn credits(&self) -> &'static [Credit] {
        self.credits
    }
}

impl fmt::Debug for OrganStops {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OrganStops").finish_non_exhaustive()
    }
}

/// A source of measured data, as its licence asks to credit it.
///
/// Fields may be added; each will be a small `Copy` value, so `Credit`
/// stays `Copy`, `Eq` and `Hash`.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Credit {
    /// The recordings, as their source names them.
    pub work: &'static str,
    pub by: &'static str,
    /// As the source states it, such as "CC BY-SA 2.5 SE".
    pub licence: &'static str,
    pub url: &'static str,
    /// What was measured on it.
    pub used_for: &'static str,
}

impl Credit {
    #[doc(hidden)]
    pub const fn new(
        work: &'static str,
        by: &'static str,
        licence: &'static str,
        url: &'static str,
        used_for: &'static str,
    ) -> Credit {
        Credit {
            work,
            by,
            licence,
            url,
            used_for,
        }
    }
}

/// Rows of values by MIDI note.
type Rows = &'static [(i32, &'static [f64])];

/// A flue pipe by its pitch: its harmonics in dB by MIDI note, its first
/// partial fading in over `broad` ms, as the whole tone rises, partial n over
/// `leads` times that by note (`leads[n - 2]`, those beyond as the
/// last); with a chiff as it starts to speak. Once it sounds, partial n
/// drifts in level by `drift[n - 1]` dB (RMS, by note), and its wind lies
/// `wind` dB under it from each harmonic to the next. Its rank is `levels` dB
/// louder there than its stop's level.
#[doc(hidden)]
#[derive(Debug, PartialEq)]
pub struct FlueVoice {
    pub(crate) harmonics: Rows,
    pub(crate) broad: &'static [(i32, f64)],
    pub(crate) leads: Rows,
    pub(crate) drift: Rows,
    pub(crate) wind: &'static [(i32, f64)],
    pub(crate) levels: &'static [(i32, f64)],
}

impl FlueVoice {
    pub const fn new(
        harmonics: Rows,
        broad: &'static [(i32, f64)],
        leads: Rows,
        drift: Rows,
        wind: &'static [(i32, f64)],
        levels: &'static [(i32, f64)],
    ) -> FlueVoice {
        FlueVoice {
            harmonics,
            broad,
            leads,
            drift,
            wind,
            levels,
        }
    }
}

/// How the partials of a reed start to speak at a MIDI note, by groups of
/// partials 1, 2, 3–4, 5–8 and 9 on: a group starts `start` ms after
/// partial 1 and rises over `rise` ms from 10 to 90 %; it swells to
/// `swell` dB over its steady level `peak` ms after partial 1 reaches
/// 10 % and is back there `settle` ms after that. Between the
/// harmonics, it sounds `between` dB under them, falling with a time
/// constant of `fall` ms.
#[doc(hidden)]
#[derive(Debug, PartialEq)]
pub struct ReedOnsetRow {
    pub(crate) note: i32,
    pub(crate) start: &'static [f64],
    pub(crate) rise: &'static [f64],
    pub(crate) peak: &'static [f64],
    pub(crate) swell: &'static [f64],
    pub(crate) settle: f64,
    pub(crate) between: f64,
    pub(crate) fall: f64,
}

impl ReedOnsetRow {
    #[allow(clippy::too_many_arguments)]
    pub const fn new(
        note: i32,
        start: &'static [f64],
        rise: &'static [f64],
        peak: &'static [f64],
        swell: &'static [f64],
        settle: f64,
        between: f64,
        fall: f64,
    ) -> ReedOnsetRow {
        ReedOnsetRow {
            note,
            start,
            rise,
            peak,
            swell,
            settle,
            between,
            fall,
        }
    }
}

/// A reed pipe by its pitch: its harmonics in dB by MIDI note, its rank
/// `levels` dB louder by its key (one a semitone from MIDI 36), its
/// `onset`, how much its partials from the 9th flicker (dB SD by groups
/// 9–16, 17–32, 33–64, 65 on) and the share of each partial above 2 kHz
/// that sounds as noise (by bands 2–4, 4–6, 6–8, 8 kHz on).
#[doc(hidden)]
#[derive(Debug, PartialEq)]
pub struct ReedVoice {
    pub(crate) harmonics: Rows,
    pub(crate) levels: &'static [f64],
    pub(crate) onset: &'static [ReedOnsetRow],
    pub(crate) flicker: Rows,
    pub(crate) noise: Rows,
}

impl ReedVoice {
    pub const fn new(
        harmonics: Rows,
        levels: &'static [f64],
        onset: &'static [ReedOnsetRow],
        flicker: Rows,
        noise: Rows,
    ) -> ReedVoice {
        ReedVoice {
            harmonics,
            levels,
            onset,
            flicker,
            noise,
        }
    }
}

/// What the recipes of the flue stops (`tuning/flues`) and of the reeds
/// (`tuning/reeds`) see of them.
#[cfg(feature = "tuning")]
pub mod tuning {
    use super::super::tone::{Voice, voice_of};
    use super::OrganStops;
    use crate::OrganStop;

    /// A voice's rows by MIDI note, as [`super::FlueVoice`] has them.
    pub struct Rows {
        pub harmonics: Vec<(i32, Vec<f64>)>,
        pub broad: Vec<(i32, f64)>,
        pub leads: Vec<(i32, Vec<f64>)>,
        pub drift: Vec<(i32, Vec<f64>)>,
        pub wind: Vec<(i32, f64)>,
        pub levels: Vec<(i32, f64)>,
    }

    /// The voice `stop` has in `stops`, if it is a flue stop.
    pub fn shipped(stops: &OrganStops, stop: OrganStop) -> Option<Rows> {
        let Voice::Flue(voice) = voice_of(stops, stop) else {
            return None;
        };
        let owned = |rows: super::Rows| rows.iter().map(|&(n, row)| (n, row.to_vec())).collect();
        Some(Rows {
            harmonics: owned(voice.harmonics),
            broad: voice.broad.to_vec(),
            leads: owned(voice.leads),
            drift: owned(voice.drift),
            wind: voice.wind.to_vec(),
            levels: voice.levels.to_vec(),
        })
    }

    /// A reed's rows by MIDI note, as [`super::ReedVoice`] has them; `onset`
    /// the start, rise, peak and swell by groups of partials, then the
    /// settling time, the level between the harmonics and its fall.
    pub struct ReedRows {
        pub harmonics: Vec<(i32, Vec<f64>)>,
        pub levels: Vec<f64>,
        pub onset: Vec<(i32, [Vec<f64>; 4], [f64; 3])>,
        pub flicker: Vec<(i32, Vec<f64>)>,
        pub noise: Vec<(i32, Vec<f64>)>,
    }

    /// The voice `stop` has in `stops`, if it is a reed.
    pub fn reed(stops: &OrganStops, stop: OrganStop) -> Option<ReedRows> {
        let Voice::Reed(voice) = voice_of(stops, stop) else {
            return None;
        };
        let owned = |rows: super::Rows| rows.iter().map(|&(n, row)| (n, row.to_vec())).collect();
        let onset = |row: &super::ReedOnsetRow| {
            let groups = [row.start, row.rise, row.peak, row.swell].map(<[f64]>::to_vec);
            (row.note, groups, [row.settle, row.between, row.fall])
        };
        Some(ReedRows {
            harmonics: owned(voice.harmonics),
            levels: voice.levels.to_vec(),
            onset: voice.onset.iter().map(onset).collect(),
            flicker: owned(voice.flicker),
            noise: owned(voice.noise),
        })
    }
}
