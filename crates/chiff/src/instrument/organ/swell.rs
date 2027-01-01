//! The swell box: shutters before the pipes, and what they keep in.

use core::f64::consts::{PI, SQRT_2};
use core::fmt;

use super::OrganStops;
use crate::synth::filters::{Biquad, filter_in_place, magnitude_at};

/// How far the shutters of the organ's swell box stand open, in per cent.
/// The further they close, the quieter and duller the organ; open, the
/// default, they change nothing. Each step of the pedal takes as many dB
/// as the last. All stops stand in the box.
///
/// ```
/// use chiff::{Instrument, Micros, Note, Organ, Swell};
///
/// let organ = Instrument::Organ(Organ::default());
/// let note = Note::new(organ, 440.0, Micros(500_000));
/// assert_eq!(note.swell, Swell::OPEN);
/// let echo = note.swell(Swell::percent(25));
/// assert_eq!(echo.swell.open(), 25);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Swell {
    /// How far it is closed, so that open is 0.
    closed: u8,
}

impl Swell {
    /// Wide open, the default.
    pub const OPEN: Swell = Swell::percent(100);
    /// Shut: the organ is still heard.
    pub const CLOSED: Swell = Swell::percent(0);

    /// `open` per cent open, 0 to 100; more counts as 100.
    pub const fn percent(open: u8) -> Swell {
        Swell {
            closed: 100u8.saturating_sub(open),
        }
    }

    /// How far it is open, 0 to 100.
    pub const fn open(self) -> u8 {
        100 - self.closed
    }
}

impl Default for Swell {
    fn default() -> Swell {
        Swell::OPEN
    }
}

impl fmt::Debug for Swell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Swell({} %)", self.open())
    }
}

/// What a closed swell box takes from the sound: `level` dB of all of it,
/// and `shelf` dB more well above `hz`, half of that at `hz`.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwellBox {
    pub(crate) level: f64,
    pub(crate) shelf: f64,
    pub(crate) hz: f64,
}

impl SwellBox {
    pub const fn new(level: f64, shelf: f64, hz: f64) -> SwellBox {
        SwellBox { level, shelf, hz }
    }

    /// How many dB the box takes at `hz` with its shutters at `swell`.
    pub(crate) fn takes(self, swell: Swell, hz: f64, rate: u32) -> f64 {
        -20.0 * magnitude_at(self.filter(swell, rate), hz, rate).log10()
    }

    /// The box with its shutters at `swell`, as a filter at `rate`: a
    /// second-order high shelf (Bristow-Johnson's, of the steepest slope that
    /// does not overshoot), every dB in proportion to how far it is closed.
    fn filter(self, swell: Swell, rate: u32) -> Biquad {
        let share = f64::from(swell.closed) / 100.0;
        // The fourth root of the shelf's power.
        let a = 10f64.powf(-self.shelf * share / 40.0);
        let gain = 10f64.powf(-self.level * share / 20.0);
        let w = 2.0 * PI * self.hz / f64::from(rate);
        let (cos, slope) = (w.cos(), 2.0 * a.sqrt() * w.sin() / SQRT_2);
        let (more, less) = (a + 1.0, a - 1.0);
        let a0 = more - less * cos + slope;
        Biquad {
            b0: gain * a * (more + less * cos + slope) / a0,
            b1: gain * -2.0 * a * (less + more * cos) / a0,
            b2: gain * a * (more + less * cos - slope) / a0,
            a1: 2.0 * (less - more * cos) / a0,
            a2: (more - less * cos - slope) / a0,
        }
    }
}

/// `samples` of a note or a chord at `rate` as heard through the box of `stops` with its
/// shutters at `swell`; open, not touched.
pub(crate) fn through(
    stops: &OrganStops,
    swell: Swell,
    rate: u32,
    values: &mut Vec<f64>,
    samples: &mut [f32],
) {
    if swell == Swell::OPEN {
        return;
    }
    values.clear();
    values.extend(samples.iter().map(|&v| f64::from(v)));
    filter_in_place(stops.swell.filter(swell, rate), values);
    for (sample, &value) in samples.iter_mut().zip(values.iter()) {
        *sample = value as f32;
    }
}

/// What the swell box's recipe (`tuning/swell`) sees of it.
#[cfg(feature = "tuning")]
pub mod tuning {
    use super::{OrganStops, Swell, SwellBox};
    use crate::synth::filters::filter_in_place;

    /// The box of `stops`: its level, its shelf and the shelf's Hz.
    pub fn shipped(stops: &OrganStops) -> [f64; 3] {
        let SwellBox { level, shelf, hz } = stops.swell;
        [level, shelf, hz]
    }

    /// How many dB `[level, shelf, hz]` takes at `at` Hz, closed.
    pub fn takes([level, shelf, hz]: [f64; 3], at: f64, rate: u32) -> f64 {
        SwellBox::new(level, shelf, hz).takes(Swell::CLOSED, at, rate)
    }

    /// `values` through the closed box `[level, shelf, hz]`.
    pub fn close([level, shelf, hz]: [f64; 3], rate: u32, values: &mut [f64]) {
        let filter = SwellBox::new(level, shelf, hz).filter(Swell::CLOSED, rate);
        filter_in_place(filter, values);
    }
}
