//! The cello's four strings: how strong each harmonic of each drives the
//! bridge.

use crate::signal::from_db;

/// A string as recorded: the lowest key it plays, its first sixteen harmonics in
/// dB beside those of a string drawn aside and let slip once a period (1/n),
/// what it gives in dB beside that at 1, 2, 4 and 8 kHz whatever the harmonic,
/// how long it rings on, in seconds for a fall by a factor of e, and how loud
/// the hair hisses on it against its swing at the bridge.
pub(super) struct Voice {
    pub(super) lowest: f64,
    harmonics: [f64; 16],
    bright: [f64; 4],
    pub(super) rings: f64,
    pub(super) hiss: f64,
}

/// C, G, D and A string, each played up to just below the open string above
/// it. The cello of the University of Iowa recordings, mf.
const STRINGS: [Voice; 4] = [
    Voice {
        lowest: 36.0,
        harmonics: [
            -5.2, -1.0, 0.2, 0.4, -0.1, 0.7, 1.9, 2.8, 0.9, 1.2, 1.3, 0.4, 2.1, -0.3, 1.0, 0.7,
        ],
        bright: [0.9, -1.4, -5.3, -5.4],
        rings: 0.22,
        hiss: 0.12,
    },
    Voice {
        lowest: 43.0,
        harmonics: [
            -9.8, -5.3, -2.0, -0.8, -1.1, -0.5, -2.5, 0.5, 1.1, 0.0, -0.3, -0.7, 0.3, -0.2, 1.3,
            1.6,
        ],
        bright: [-1.3, -2.3, -4.1, -4.7],
        rings: 0.18,
        hiss: 0.056,
    },
    Voice {
        lowest: 50.0,
        harmonics: [
            -5.2, -0.2, 0.7, 2.1, 2.7, 1.5, 2.3, 1.0, 1.4, 1.1, 2.4, 1.1, 1.2, 1.3, 0.6, 0.8,
        ],
        bright: [0.7, 0.6, 1.9, 1.4],
        rings: 0.14,
        hiss: 0.06,
    },
    Voice {
        lowest: 57.0,
        harmonics: [
            -11.3, -5.0, -4.9, -0.4, -2.5, -1.9, -2.7, -0.5, -0.8, -0.2, -0.1, 1.0, 1.4, -0.5,
            -1.0, 0.1,
        ],
        bright: [-0.5, 3.5, 5.3, 3.6],
        rings: 0.10,
        hiss: 0.04,
    },
];

/// What the cello of the recordings gives less, or more, in dB by Hz, than the
/// one played: as dark, with the grain of the wood, as that of URMP. That of
/// TinySOL (mf) is darker than the recordings', too.
const DARKER: [(f64, f64); 8] = [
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
    STRINGS.iter().rev().find(fits).unwrap_or(&STRINGS[0])
}

impl Voice {
    /// The amplitudes of the harmonics of a note at `hz` on the bridge, those
    /// below `highest` Hz.
    pub(super) fn drive(&self, hz: f64, highest: f64) -> Vec<f64> {
        (1..)
            .map(|n| (n, f64::from(n) * hz))
            .take_while(|&(_, at)| at < highest)
            .map(|(n, at)| {
                let own = self.harmonics.get(n as usize - 1).copied().unwrap_or(0.0);
                // From 0 at 500 Hz, held above 8 kHz.
                let octave = (at / 500.0).log2().clamp(0.0, 4.0);
                let k = (octave as usize).min(3);
                let from = if k == 0 { 0.0 } else { self.bright[k - 1] };
                let bright = from + (self.bright[k] - from) * (octave - k as f64);
                // Softly out of what is heard, before the highest.
                let over = ((at / highest - 0.8) / 0.2).max(0.0);
                from_db(own + bright + darker_at(at) - 24.0 * over) / f64::from(n)
            })
            .collect()
    }
}
