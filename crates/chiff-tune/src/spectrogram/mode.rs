//! What a picture is drawn for: the frequency axis, its marks, the bands
//! compared and the defaults that go with them.

use super::analysis::Analysis;
use super::axis::{FreqAxis, Scale};
use super::bands::{Bands, Reference};
use super::colours::Colours;
use super::sheet::F0;

/// A view of the spectrum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// 50 Hz to 12 kHz on a log scale, a line at every C, third-octave
    /// bands.
    Pitch,
    /// The vowel view: 0 to 4 kHz on a Bark scale, ticks at 0.5 to 4 kHz,
    /// 1.4 to 2.2 kHz shaded, Bark bands, the tracked pitch's harmonics
    /// dotted, one level scale for the sheet.
    Vowel,
    /// The vocal-mode view: 0 to 8 kHz on a linear scale, the singer's
    /// formant (2.4 to 3.2 kHz) and twang (2.8 to 4.5 kHz) bands shaded,
    /// the bands of [`Bands::Modes`]; otherwise as the vowel view.
    Modes,
}

impl Mode {
    /// Every mode, in the order of the command's usage.
    pub const ALL: [Mode; 3] = [Mode::Pitch, Mode::Vowel, Mode::Modes];

    /// The mode's name on the command line.
    pub fn name(self) -> &'static str {
        match self {
            Mode::Pitch => "pitch",
            Mode::Vowel => "vowel",
            Mode::Modes => "modes",
        }
    }

    /// The mode named `name`, if any.
    pub fn named(name: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|m| m.name() == name)
    }

    /// The frequency axis, `height` pixels high.
    pub fn axis(self, height: usize) -> FreqAxis {
        let (scale, lo_hz, hi_hz) = match self {
            Mode::Pitch => (Scale::Log, 50.0, 12_000.0),
            Mode::Vowel => (Scale::Bark, 0.0, 4000.0),
            Mode::Modes => (Scale::Linear, 0.0, 8000.0),
        };
        FreqAxis {
            scale,
            lo_hz,
            hi_hz,
            height,
        }
    }

    /// The bands of the difference panels and the table.
    pub fn bands(self) -> Bands {
        match self {
            Mode::Pitch => Bands::Third,
            Mode::Vowel => Bands::Bark,
            Mode::Modes => Bands::Modes,
        }
    }

    /// How many dB the level scale spans.
    pub fn range_db(self) -> f64 {
        match self {
            Mode::Pitch => 90.0,
            Mode::Vowel | Mode::Modes => 65.0,
        }
    }

    /// The level colour map.
    pub fn colours(self) -> Colours {
        match self {
            Mode::Pitch => Colours::Viridis,
            Mode::Vowel | Mode::Modes => Colours::Magma,
        }
    }

    /// The window and hop: for the vowel and vocal-mode views 1024
    /// samples at 24 kHz every 4 ms.
    pub fn analysis(self) -> Analysis {
        match self {
            Mode::Pitch => Analysis::default(),
            Mode::Vowel | Mode::Modes => Analysis {
                window_s: 1024.0 / 24_000.0,
                hop_s: 0.004,
            },
        }
    }

    /// Whose harmonics are marked unless asked otherwise.
    pub fn f0(self) -> Option<F0> {
        match self {
            Mode::Pitch => None,
            Mode::Vowel | Mode::Modes => Some(F0::Tracked),
        }
    }

    /// What 0 dB is unless asked otherwise.
    pub fn reference(self) -> Reference {
        match self {
            Mode::Pitch => Reference::Own,
            Mode::Vowel | Mode::Modes => Reference::Shared,
        }
    }

    /// The bands shaded lightly, in Hz.
    pub fn shaded(self) -> &'static [(f64, f64)] {
        match self {
            Mode::Pitch => &[],
            Mode::Vowel => &[(1400.0, 2200.0)],
            Mode::Modes => &[(2400.0, 3200.0), (2800.0, 4500.0)],
        }
    }

    /// The frequencies labelled left of a panel with a line across it,
    /// where they are not notes.
    pub fn ticks(self) -> &'static [f64] {
        match self {
            Mode::Pitch => &[],
            Mode::Vowel => &[500.0, 1000.0, 1500.0, 2000.0, 3000.0, 4000.0],
            Mode::Modes => &[
                1000.0, 2000.0, 3000.0, 4000.0, 5000.0, 6000.0, 7000.0, 8000.0,
            ],
        }
    }
}
