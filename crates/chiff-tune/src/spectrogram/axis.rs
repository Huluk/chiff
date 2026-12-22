//! Axes: frequency on a log scale with note names, time in seconds.

/// Note names from C, international (B, not H).
const NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// The name of MIDI note `midi` with its octave: 60 is C4, 61 C#4.
pub fn note_name(midi: i32) -> String {
    format!(
        "{}{}",
        NAMES[midi.rem_euclid(12) as usize],
        midi.div_euclid(12) - 1
    )
}

/// The frequency of MIDI note `midi` with A4 at `a4` Hz.
pub fn note_hz(midi: i32, a4: f64) -> f64 {
    a4 * 2f64.powf(f64::from(midi - 69) / 12.0)
}

/// How frequency is spread over an axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scale {
    /// Equal steps for equal ratios.
    Log,
}

impl Scale {
    /// `hz` on the scale: positions differ as the axis spaces them.
    pub fn warp(self, hz: f64) -> f64 {
        match self {
            Scale::Log => hz.ln(),
        }
    }

    /// The frequency at `at` on the scale.
    pub fn unwarp(self, at: f64) -> f64 {
        match self {
            Scale::Log => at.exp(),
        }
    }
}

/// Frequency from `lo_hz` at the bottom to `hi_hz` at the top, on
/// `scale` over `height` pixels: y = 0 is the top edge, y = `height`
/// the bottom edge, row r spans y from r to r + 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FreqAxis {
    /// How frequency is spread.
    pub scale: Scale,
    /// The frequency at the bottom edge.
    pub lo_hz: f64,
    /// The frequency at the top edge.
    pub hi_hz: f64,
    /// Rows in pixels.
    pub height: usize,
}

impl FreqAxis {
    /// The y of `hz`.
    pub fn y(&self, hz: f64) -> f64 {
        let (top, span) = self.span();
        self.height as f64 * (top - self.scale.warp(hz)) / span
    }

    /// The frequency at `y`.
    pub fn hz(&self, y: f64) -> f64 {
        let (top, span) = self.span();
        self.scale.unwarp(top - span * y / self.height as f64)
    }

    fn span(&self) -> (f64, f64) {
        let top = self.scale.warp(self.hi_hz);
        (top, top - self.scale.warp(self.lo_hz))
    }

    /// The row `hz` falls in, None outside the axis.
    pub fn row(&self, hz: f64) -> Option<usize> {
        let y = self.y(hz).floor();
        (y >= 0.0 && y < self.height as f64).then_some(y as usize)
    }

    /// Every note within the axis with A4 at `a4` Hz: its MIDI number
    /// and frequency, lowest first.
    pub fn notes(&self, a4: f64) -> Vec<(i32, f64)> {
        let lowest = (69.0 + 12.0 * (self.lo_hz / a4).log2()).ceil() as i32;
        (lowest..)
            .map(|m| (m, note_hz(m, a4)))
            .take_while(|&(_, hz)| hz <= self.hi_hz)
            .collect()
    }
}

/// Time ticks for `seconds`: the smallest step of 1, 2 or 5 times a
/// power of ten giving at most `most` steps, and the ticks from 0.
pub fn time_ticks(seconds: f64, most: usize) -> (f64, Vec<f64>) {
    let step = (-3..)
        .flat_map(|e| [1.0, 2.0, 5.0].map(|m| m * 10f64.powi(e)))
        .find(|step| seconds / step <= most as f64)
        .expect("a step");
    let ticks = (0..)
        .map(|i| f64::from(i) * step)
        .take_while(|&t| t <= seconds + 1e-9)
        .collect();
    (step, ticks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_sit_where_their_frequency_does_and_follow_a4() {
        let axis = FreqAxis {
            scale: Scale::Log,
            lo_hz: 50.0,
            hi_hz: 12_000.0,
            height: 790,
        };
        assert!(axis.y(12_000.0).abs() < 1e-9);
        assert!((axis.y(50.0) - 790.0).abs() < 1e-9);
        assert!((axis.hz(axis.y(261.63)) - 261.63).abs() < 1e-9);
        let octave = axis.y(220.0) - axis.y(440.0);
        assert!((octave - 790.0 / (240f64).log2()).abs() < 1e-9);
        assert_eq!(axis.row(12_000.0), Some(0));
        assert_eq!(axis.row(50.0), None);
        assert_eq!(axis.row(49.0), None);

        let notes = axis.notes(440.0);
        assert_eq!(notes[0].0, 32, "51.9 Hz");
        assert_eq!(note_name(notes[0].0), "G#1");
        assert_eq!(note_name(60), "C4");
        assert_eq!(note_name(71), "B4");
        assert_eq!(note_name(23), "B0");
        assert_eq!(note_name(-1), "B-2");
        let c4 = notes.iter().find(|(m, _)| *m == 60).unwrap().1;
        assert!((c4 - 261.6256).abs() < 1e-3);
        let low_c4 = axis.notes(415.0).iter().find(|(m, _)| *m == 60).unwrap().1;
        let shift = axis.y(low_c4) - axis.y(c4);
        assert!((shift - octave * (440f64 / 415.0).log2()).abs() < 1e-9);
        assert!(notes.last().unwrap().1 <= 12_000.0);
        assert_eq!(note_name(notes.last().unwrap().0), "F#9");
    }

    #[test]
    fn time_ticks_take_round_steps() {
        assert_eq!(time_ticks(2.3, 10).0, 0.5);
        assert_eq!(time_ticks(2.3, 10).1, [0.0, 0.5, 1.0, 1.5, 2.0]);
        assert_eq!(time_ticks(0.8, 10).0, 0.1);
        assert_eq!(time_ticks(30.0, 10).0, 5.0);
    }
}
