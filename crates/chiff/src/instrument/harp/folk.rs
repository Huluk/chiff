//! The folk harp, fitted to one.

use crate::synth::curve::Curve;
use crate::synth::modal_string::Hill;
use crate::synth::plucked::{Knock, PluckedModel};

/// Time in ms the string takes to slip off the fingertip, a raised cosine,
/// quicker in the bass than on the concert harp: there the recorded
/// fundamentals start only some 2 dB below where they settle.
pub(super) const RELEASES: &Curve = &[(38, 25.0), (55, 9.0), (72, 3.0)];

/// Strings and body of a folk harp, fitted to the one of VCSL (Versilian
/// Studios, CC0), C2–G♯6 in whole tones, between its two strengths. Against
/// the concert harp: a small body, that hardly radiates the fundamentals
/// below C3 and is strongest around 250 Hz, its wood heard knocking at every
/// pluck; strings plucked further from their middle, so the even partials are
/// stronger, and brighter overtones in the bass and the treble. Smoothed over
/// the range, as neighbouring strings differ by several dB.
pub(super) const STRINGS: PluckedModel = PluckedModel {
    decays: DECAYS,
    upper_losses: UPPER_LOSSES,
    corners: CORNERS,
    strikes: STRIKES,
    stiffness: STIFFNESS,
    body_lowest: 230.0,
    body_highest: 6500.0,
    body_hill: Some(Hill {
        hz: 250.0,
        gain: 2.8,
        quality: 1.1,
    }),
    knock: Some(Knock {
        modes: KNOCK,
        decay: 0.042,
        levels: KNOCK_LEVELS,
    }),
    loss_ramp: 1.6,
    spread_width: 0.2,
    scatter: 250.0,
    treble_losses: TREBLE_LOSSES,
    treble_from: 690.0,
    softening: 7.7,
    drops: DROPS,
};

/// Decay times in s of the fundamental: about −5 dB/s at C2, −8 at E3, −18
/// at G♯4, −46 at C6 and −70 at G♯6.
const DECAYS: &Curve = &[
    (36, 1.8),
    (44, 1.45),
    (52, 1.1),
    (60, 0.7),
    (68, 0.48),
    (76, 0.31),
    (84, 0.19),
    (92, 0.12),
];

/// Loss per s towards which higher partials decay below `treble_from`.
const UPPER_LOSSES: &Curve = &[
    (36, 0.8),
    (44, 1.0),
    (52, 1.2),
    (60, 1.6),
    (68, 2.2),
    (76, 3.2),
    (84, 4.7),
    (92, 6.5),
];

/// Loss per s more per kHz above `treble_from`: the recorded losses rise
/// about evenly with frequency, much alike on all strings.
const TREBLE_LOSSES: &Curve = &[(36, 2.4), (60, 2.4), (92, 2.6)];

/// Partials above this multiple of the fundamental are softened by the
/// fingertip: from 800 Hz in the bass to 7 kHz at the top.
const CORNERS: &Curve = &[
    (36, 12.0),
    (44, 12.0),
    (52, 11.0),
    (60, 7.0),
    (68, 5.0),
    (92, 4.2),
];

/// Strike point as a share of the string.
const STRIKES: &Curve = &[(36, 0.38), (68, 0.395), (92, 0.42)];

/// Inharmonicity, the median of neighbouring strings: single ones in the
/// bass lie at up to three times or a third of it.
const STIFFNESS: &Curve = &[
    (36, 1.1e-4),
    (54, 1.1e-4),
    (60, 2.4e-4),
    (70, 3.4e-4),
    (80, 5.6e-4),
    (88, 8.5e-4),
    (92, 1e-3),
];

/// How far the knock of the body lies below the string, in dB.
const KNOCK_LEVELS: &Curve = &[(48, 17.0), (92, 17.0)];

/// Resonances of the body, in Hz and dB: where the recordings from F♯4 up
/// all sound between their partials; the two lowest turned down, as they stood
/// out under high notes.
const KNOCK: &[(f64, f64)] = &[
    (170.0, -14.0),
    (275.0, -10.0),
    (307.0, -8.0),
    (366.0, -8.0),
    (400.0, -3.0),
    (432.0, -3.0),
    (476.0, -6.0),
    (513.0, -2.0),
    (555.0, -7.0),
    (598.0, -4.0),
    (670.0, 0.0),
    (763.0, -10.0),
    (882.0, -8.0),
    (1015.0, -10.0),
];

/// How many dB more the fundamental falls at first. From C3 up the recorded
/// notes lose some 2 dB more in the first 0.2 s than their decays say, by the
/// median of 46 notes; single strings lie far apart. Below, none do.
const DROPS: &Curve = &[(43, 0.3), (55, 2.5)];
