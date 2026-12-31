//! What an emphasis changes on the flutes
//! ([`crate::synth::emphasis::emphasise`]).

use crate::synth::emphasis::Change;

/// What an emphasis of 1 adds on the bass flute: a quarter more than from mf
/// to ff in the University of Iowa recordings, so that 0.8 is as recorded.
/// Fitted by `tuning/flute`, as the others are.
pub(super) const BASS_STRONG: &Change = &[
    (48, [6.0, 6.0, 6.0, 6.0, 6.0, 6.0, 6.0, 6.0]),
    (53, [8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 8.0]),
    (58, [6.0, 6.0, 6.0, 6.0, 6.0, 6.0, 6.0, 6.0]),
    (63, [3.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0]),
    (68, [4.0, 4.0, 4.0, 4.0, 4.0, 4.0, 4.0, 4.0]),
];

/// The same at an emphasis of -1, from mf to pp.
pub(super) const BASS_GENTLE: &Change = &[
    (48, [-13.0, -13.0, -13.0, -18.0, -21.0, -26.0, -26.0, -26.0]),
    (53, [-9.0, -9.0, -9.0, -9.0, -13.0, -23.0, -23.0, -23.0]),
    (58, [-6.0, -6.0, -6.0, -6.0, -13.0, -20.0, -20.0, -20.0]),
    (63, [-9.0, -9.0, -9.0, -9.0, -14.0, -16.0, -16.0, -16.0]),
    (68, [-3.0, -3.0, -3.0, -3.0, -10.0, -10.0, -11.0, -11.0]),
];

/// What an emphasis of 1 adds on the alto flute.
pub(super) const ALTO_STRONG: &Change = &[
    (55, [5.0, 5.0, 5.0, 5.0, 5.0, 5.0, 5.0, 5.0]),
    (60, [5.0, 5.0, 5.0, 5.0, 5.0, 5.0, 5.0, 5.0]),
    (65, [3.0, 3.0, 3.0, 4.0, 4.0, 6.0, 6.0, 6.0]),
    (70, [1.0, 1.0, 1.0, 3.0, 3.0, 5.0, 5.0, 5.0]),
];

/// The same at an emphasis of -1.
pub(super) const ALTO_GENTLE: &Change = &[
    (55, [-20.0, -20.0, -20.0, -24.0, -30.0, -30.0, -30.0, -30.0]),
    (60, [-20.0, -20.0, -20.0, -20.0, -25.0, -26.0, -26.0, -26.0]),
    (65, [-18.0, -18.0, -18.0, -18.0, -18.0, -20.0, -20.0, -20.0]),
    (70, [-13.0, -13.0, -13.0, -13.0, -13.0, -13.0, -13.0, -13.0]),
];

/// What an emphasis of 1 adds on the concert flute: less the higher, nothing at
/// the top.
pub(super) const CONCERT_STRONG: &Change = &[
    (60, [4.0, 4.0, 5.0, 9.0, 9.0, 9.0, 9.0, 9.0]),
    (65, [5.0, 5.0, 5.0, 8.0, 8.0, 8.0, 8.0, 8.0]),
    (69, [6.0, 6.0, 6.0, 6.0, 6.0, 6.0, 6.0, 6.0]),
    (74, [6.0, 6.0, 6.0, 6.0, 6.0, 6.0, 6.0, 6.0]),
    (79, [8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 8.0]),
    (84, [6.0, 6.0, 6.0, 6.0, 6.0, 6.0, 6.0, 6.0]),
    (89, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    (94, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
];

/// The same at an emphasis of -1.
pub(super) const CONCERT_GENTLE: &Change = &[
    (60, [-19.0, -19.0, -19.0, -19.0, -20.0, -20.0, -20.0, -21.0]),
    (65, [-15.0, -15.0, -15.0, -15.0, -16.0, -18.0, -19.0, -23.0]),
    (69, [-13.0, -13.0, -13.0, -13.0, -13.0, -16.0, -19.0, -23.0]),
    (74, [-13.0, -13.0, -13.0, -13.0, -13.0, -14.0, -19.0, -21.0]),
    (79, [-9.0, -9.0, -9.0, -9.0, -9.0, -9.0, -14.0, -19.0]),
    (84, [-1.0, -1.0, -1.0, -1.0, -1.0, -6.0, -10.0, -14.0]),
    (89, [-11.0, -11.0, -11.0, -11.0, -11.0, -11.0, -11.0, -11.0]),
    (94, [-13.0, -13.0, -13.0, -13.0, -13.0, -13.0, -13.0, -13.0]),
];

/// What an emphasis of 1 adds on the piccolo, which was not recorded at pp and
/// ff: a guess, the concert flute's from C6 up.
pub(super) const PICCOLO_STRONG: &Change = CONCERT_STRONG.split_at(5).1;

/// The same at an emphasis of -1.
pub(super) const PICCOLO_GENTLE: &Change = CONCERT_GENTLE.split_at(5).1;
