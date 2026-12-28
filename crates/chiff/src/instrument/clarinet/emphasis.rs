//! What an emphasis changes: the level of each partial against the
//! fundamental, by note and Hz.

use crate::signal::from_db;
use crate::synth::curve::around;

/// The Hz of a [`Row`]'s values.
pub(crate) const HZ: [f64; 8] = [250.0, 400.0, 630.0, 1000.0, 1600.0, 2500.0, 4000.0, 6300.0];

/// What is added to the partials at each of [`HZ`], in dB.
pub(crate) type Row = [f64; HZ.len()];

/// Rows by MIDI note.
pub(super) type Change = [(i32, Row)];

/// Makes `partials`, amplitudes of the harmonics of a note at `hz`, those of
/// one played at `emphasis`, from -1 to 1: `strong` is added at 1, `gentle`
/// at -1, held beyond their notes and Hz.
pub(super) fn emphasise(
    partials: &mut [f64],
    hz: f64,
    emphasis: f64,
    strong: &Change,
    gentle: &Change,
) {
    if emphasis == 0.0 {
        return;
    }
    let change = if emphasis > 0.0 { strong } else { gentle };
    let ((_, a), (_, b), t) = around(change, |&(note, _)| note, hz);
    let row: Row = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
    for (n, partial) in partials.iter_mut().enumerate().skip(1) {
        *partial *= from_db(emphasis.abs() * at(&row, (n + 1) as f64 * hz));
    }
}

/// `row` at `hz`, interpolated over log Hz.
fn at(row: &Row, hz: f64) -> f64 {
    let i = HZ.partition_point(|&node| node <= hz);
    if i == 0 || i == HZ.len() {
        return row[i.saturating_sub(1)];
    }
    let t = (hz / HZ[i - 1]).ln() / (HZ[i] / HZ[i - 1]).ln();
    row[i - 1] + (row[i] - row[i - 1]) * t
}

/// What an emphasis of 1 adds on the B♭ clarinet, and below D3 on the bass
/// clarinet, as from mf to ff in the University of Iowa recordings: hardly
/// anything up to 1 kHz, some 5 to 10 dB from 4 kHz up. Fitted by `tuning/clarinet`,
/// as the others are.
pub(super) const STRONG: &Change = &[
    (38, [0.0, 0.0, 1.0, 1.0, 1.0, 2.0, 6.0, 6.0]),
    (44, [1.0, 1.0, 1.0, 1.0, 1.0, 3.0, 7.0, 7.0]),
    (50, [0.0, 1.0, 1.0, 1.0, 2.0, 4.0, 4.0, 8.0]),
    (55, [1.0, 1.0, 1.0, 1.0, 3.0, 5.0, 5.0, 7.0]),
    (60, [1.0, 1.0, 1.0, 2.0, 4.0, 5.0, 7.0, 7.0]),
    (65, [0.0, 0.0, 1.0, 3.0, 6.0, 6.0, 9.0, 9.0]),
    (69, [1.0, 1.0, 1.0, 2.0, 6.0, 6.0, 8.0, 8.0]),
    (74, [0.0, 0.0, 0.0, 0.0, 3.0, 4.0, 6.0, 8.0]),
    (79, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 4.0, 7.0]),
    (84, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 3.0, 5.0]),
    (89, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 3.0, 7.0]),
    (94, [6.0, 6.0, 6.0, 6.0, 6.0, 6.0, 8.0, 12.0]),
];

/// The same at an emphasis of -1, from mf to pp: the upper partials all but
/// go, by up to 35 dB from 1 kHz up in the lowest notes of the B♭ clarinet.
pub(super) const GENTLE: &Change = &[
    (38, [-3.0, -8.0, -13.0, -23.0, -23.0, -23.0, -23.0, -23.0]),
    (44, [0.0, -5.0, -10.0, -18.0, -18.0, -21.0, -21.0, -21.0]),
    (50, [-6.0, -19.0, -22.0, -35.0, -35.0, -35.0, -35.0, -35.0]),
    (55, [-7.0, -13.0, -19.0, -30.0, -34.0, -34.0, -34.0, -34.0]),
    (60, [-6.0, -6.0, -16.0, -24.0, -32.0, -32.0, -32.0, -32.0]),
    (65, [-4.0, -4.0, -9.0, -18.0, -23.0, -23.0, -23.0, -23.0]),
    (69, [-5.0, -5.0, -5.0, -9.0, -11.0, -19.0, -19.0, -19.0]),
    (74, [-5.0, -5.0, -5.0, -6.0, -8.0, -18.0, -20.0, -20.0]),
    (79, [-8.0, -8.0, -8.0, -8.0, -11.0, -17.0, -23.0, -23.0]),
    (84, [-11.0, -11.0, -11.0, -11.0, -11.0, -13.0, -21.0, -21.0]),
    (89, [-12.0, -12.0, -12.0, -12.0, -12.0, -12.0, -12.0, -12.0]),
    (94, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
];

/// What an emphasis of 1 adds on the bass clarinet over its whole range.
pub(super) const BASS_STRONG: &Change = &[
    (38, [0.0, 0.0, 1.0, 1.0, 1.0, 2.0, 6.0, 6.0]),
    (44, [1.0, 1.0, 1.0, 1.0, 1.0, 3.0, 7.0, 7.0]),
    (49, [3.0, 3.0, 3.0, 3.0, 3.0, 4.0, 8.0, 8.0]),
    (54, [4.0, 4.0, 4.0, 4.0, 4.0, 6.0, 9.0, 9.0]),
    (59, [3.0, 3.0, 3.0, 3.0, 3.0, 6.0, 10.0, 10.0]),
    (64, [6.0, 6.0, 6.0, 6.0, 6.0, 6.0, 10.0, 10.0]),
    (69, [8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 11.0, 11.0]),
    (74, [9.0, 9.0, 9.0, 9.0, 9.0, 9.0, 11.0, 11.0]),
    (79, [5.0, 5.0, 5.0, 5.0, 5.0, 5.0, 8.0, 11.0]),
    (82, [4.0, 4.0, 4.0, 4.0, 4.0, 4.0, 4.0, 10.0]),
];

/// The same at an emphasis of -1.
pub(super) const BASS_GENTLE: &Change = &[
    (38, [-3.0, -8.0, -13.0, -23.0, -23.0, -23.0, -23.0, -23.0]),
    (44, [0.0, -5.0, -10.0, -18.0, -18.0, -21.0, -21.0, -21.0]),
    (49, [0.0, -4.0, -9.0, -17.0, -20.0, -24.0, -24.0, -24.0]),
    (54, [0.0, -4.0, -10.0, -19.0, -22.0, -27.0, -27.0, -27.0]),
    (59, [-2.0, -2.0, -8.0, -20.0, -21.0, -26.0, -26.0, -26.0]),
    (64, [-3.0, -3.0, -3.0, -15.0, -17.0, -24.0, -24.0, -24.0]),
    (69, [0.0, 0.0, 0.0, -7.0, -13.0, -23.0, -23.0, -23.0]),
    (74, [0.0, 0.0, 0.0, -1.0, -7.0, -19.0, -20.0, -21.0]),
    (79, [0.0, 0.0, 0.0, 0.0, -2.0, -11.0, -13.0, -17.0]),
    (82, [0.0, 0.0, 0.0, 0.0, -1.0, -5.0, -8.0, -13.0]),
];
