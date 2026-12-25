//! The concert harp, fitted to one.

use crate::synth::curve::Curve;
use crate::synth::plucked::PluckedModel;

/// Time in ms the string takes to slip off the fingertip, a raised cosine:
/// the recordings rise from 10 to 90 % in 25 ms at D2, 8 at G3 and 2 at C5.
pub(super) const RELEASES: &Curve = &[(38, 42.0), (55, 14.0), (72, 3.0)];

/// Strings of a concert harp, fitted to the one of VCSL (Versilian
/// Studios, CC0), E1–F7 in thirds, mf: plucked near their middle, so the
/// even partials stay weak, and soft under the fingertip; the wound bass
/// strings ring long and less steadily, from A2 up gut and nylon ring ever
/// shorter. Smoothed over the range, as the bass strings vary from note to
/// note.
pub(super) const STRINGS: PluckedModel = PluckedModel {
    decays: DECAYS,
    upper_losses: UPPER_LOSSES,
    corners: CORNERS,
    strikes: STRIKES,
    stiffness: STIFFNESS,
    body_lowest: 83.0,
    body_highest: 3290.0,
    body_hill: None,
    knock: None,
    loss_ramp: 2.0,
    spread_width: 0.1,
    scatter: 250.0,
    treble_losses: TREBLE_LOSSES,
    treble_from: 800.0,
    softening: 10.0,
    drops: DROPS,
};

/// Decay times in s of the fundamental: about −2.5 dB/s at E1, −5 at C3,
/// −15 from E4 to C5, then faster, −35 from E5 to F6, −55 at A6 and −85 at
/// F7, over the first 0.8 s as recorded. High notes decay fast at first and
/// slower later: over 1.5 s E5 and G5 measure only −15.
const DECAYS: &Curve = &[
    (28, 3.5),
    (40, 2.9),
    (48, 1.7),
    (55, 1.1),
    (60, 0.75),
    (64, 0.56),
    (70, 0.5),
    (76, 0.28),
    (89, 0.235),
    (93, 0.16),
    (98, 0.13),
    (101, 0.1),
];

/// Loss per s towards which higher partials decay: −4 dB/s on the wound
/// strings at E1, −12 at F2, −17 to −23 on gut from A2 to C4, −40 to −60
/// around C5; from B5 up the recorded second partial decays at −70 to
/// −120 dB/s, two to three times as fast as the fundamental, so high notes
/// turn nearly pure within a few tenths of a second. Partial n gets there
/// by 1 − e^(−(n − 1) / 2).
const UPPER_LOSSES: &Curve = &[
    (28, 0.5),
    (38, 0.9),
    (42, 1.4),
    (46, 2.0),
    (60, 2.6),
    (66, 4.5),
    (72, 6.5),
    (76, 8.0),
    (79, 9.0),
    (83, 14.0),
    (86, 16.0),
    (89, 16.0),
    (93, 24.0),
    (101, 22.0),
];

/// Loss per s more per kHz above 800 Hz. In the recordings from D2 to G3
/// the partials from 1 to 8 kHz start bright and die fast, at about −30
/// dB/s around 1.5 kHz, −120 from 2 to 4 kHz and −200 above, the attack of
/// the pluck; those below 1 kHz ring on at −5 to −15 dB/s. Fading out
/// towards C5, where the upper losses are fitted to the high notes.
const TREBLE_LOSSES: &Curve = &[(28, 4.0), (60, 4.0), (70, 0.6), (80, 0.01)];

/// Partials above this multiple of the fundamental are softened by the
/// fingertip: from about 700 Hz in the bass to 2–5 kHz at the top.
const CORNERS: &Curve = &[
    (28, 17.0),
    (41, 11.0),
    (46, 7.0),
    (56, 7.0),
    (60, 4.2),
    (66, 3.3),
    (72, 3.1),
    (78, 2.4),
    (83, 2.6),
    (86, 3.4),
    (89, 2.9),
    (93, 2.0),
    (96, 1.5),
    (101, 1.6),
];

/// Strike point as a share of the string: near the middle from A2 to E5,
/// about 0.4 on the wound strings, where the recorded D2 and F2 lack their
/// fifth partial, and at 0.4 from G♯5 up: at a third the strike would
/// silence the third partial, which the recorded top notes have 18–43 dB
/// below the fundamental.
const STRIKES: &Curve = &[
    (28, 0.45),
    (38, 0.41),
    (45, 0.48),
    (76, 0.48),
    (80, 0.4),
    (101, 0.4),
];

/// Inharmonicity: about 3·10⁻⁵ on the wound strings up to F2, 2·10⁻⁴ from
/// A2 on gut, rising to 1.5·10⁻³ in the top octave.
const STIFFNESS: &Curve = &[
    (28, 3e-5),
    (41, 3e-5),
    (45, 2e-4),
    (65, 2.5e-4),
    (80, 4.5e-4),
    (95, 1.5e-3),
    (101, 1.6e-3),
];

/// How many dB more the fundamental falls at first: from G3 up it loses 4 to
/// 5 dB more in the first 0.2 s than its decay says, by the median of the
/// recorded notes, mf and f.
const DROPS: &Curve = &[(36, 1.5), (55, 4.5)];
