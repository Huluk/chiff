//! The cello's four strings: how strong each harmonic of each drives the
//! bridge.

use super::recorded::STRINGS;
use crate::signal::from_db;

/// A string: the lowest key it plays, its levels as recorded (see
/// [`STRINGS`]), how long it rings on, in seconds for a fall by a factor of e,
/// and how loud the hair hisses on it against its swing at the bridge.
pub(super) struct Voice {
    pub(super) lowest: f64,
    recorded: ([f64; 16], [f64; 4]),
    pub(super) rings: f64,
    pub(super) hiss: f64,
}

/// C, G, D and A string, each played up to just below the open string above
/// it.
pub(super) const VOICES: [Voice; 4] = [
    Voice {
        lowest: 36.0,
        recorded: STRINGS[0],
        rings: 0.22,
        hiss: 0.12,
    },
    Voice {
        lowest: 43.0,
        recorded: STRINGS[1],
        rings: 0.18,
        hiss: 0.056,
    },
    Voice {
        lowest: 50.0,
        recorded: STRINGS[2],
        rings: 0.14,
        hiss: 0.06,
    },
    Voice {
        lowest: 57.0,
        recorded: STRINGS[3],
        rings: 0.10,
        hiss: 0.04,
    },
];

/// What the cello of the recordings gives less, or more, in dB by Hz, than the
/// one played: with the grain of the wood, as dark as that of URMP.
pub(super) const DARKER: [(f64, f64); 8] = [
    (62.5, 5.0),
    (125.0, 3.0),
    (250.0, 0.0),
    (500.0, -2.5),
    (1000.0, -11.0),
    (2000.0, -13.0),
    (4000.0, -8.0),
    (8000.0, -2.0),
];

fn darker_at(hz: f64) -> f64 {
    let after = DARKER.partition_point(|&(at, _)| at <= hz);
    match (after.checked_sub(1).map(|i| DARKER[i]), DARKER.get(after)) {
        (Some((from, a)), Some(&(to, b))) => a + (b - a) * (hz / from).ln() / (to / from).ln(),
        (Some((_, db)), None) | (None, Some(&(_, db))) => db,
        (None, None) => 0.0,
    }
}

/// The string that plays `note`: the highest whose open string lies below it.
pub(super) fn string_of(note: f64) -> &'static Voice {
    let fits = |voice: &&Voice| note >= voice.lowest - 0.5;
    VOICES.iter().rev().find(fits).unwrap_or(&VOICES[0])
}

impl Voice {
    /// The amplitudes of the harmonics of a note at `hz` on the bridge, those
    /// below `highest` Hz.
    pub(super) fn drive(&self, hz: f64, highest: f64) -> Vec<f64> {
        (1..)
            .map(|n| (n, f64::from(n) * hz))
            .take_while(|&(_, at)| at < highest)
            .map(|(n, at)| {
                let (harmonics, steps) = &self.recorded;
                let own = harmonics.get(n as usize - 1).copied().unwrap_or(0.0);
                // From 0 at 500 Hz, held above 8 kHz.
                let octave = (at / 500.0).log2().clamp(0.0, 4.0);
                let k = (octave as usize).min(3);
                let from = if k == 0 { 0.0 } else { steps[k - 1] };
                let bright = from + (steps[k] - from) * (octave - k as f64);
                // Softly out of what is heard, before the highest.
                let over = ((at / highest - 0.8) / 0.2).max(0.0);
                from_db(own + bright + darker_at(at) - 24.0 * over) / f64::from(n)
            })
            .collect()
    }
}
