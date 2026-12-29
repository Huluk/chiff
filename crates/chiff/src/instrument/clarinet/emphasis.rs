//! What an emphasis changes: the level of each partial against the
//! fundamental, by note and Hz.

use crate::math::note_of;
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
    let ((_, a), (_, b), t) = around(change, |&(note, _)| note, note_of(hz));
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
/// clarinet: a quarter more than from mf to ff in the University of Iowa
/// recordings, so that 0.8 is as recorded. Hardly anything up to 1 kHz, some 5
/// to 14 dB from 4 kHz up. Fitted by `tuning/clarinet`, as the others are.
pub(super) const STRONG: &Change = &[
    (38, [0.0, 0.0, 1.0, 1.0, 1.0, 3.0, 8.0, 8.0]),
    (44, [1.0, 1.0, 1.0, 1.0, 1.0, 4.0, 9.0, 9.0]),
    (50, [0.0, 1.0, 1.0, 1.0, 3.0, 5.0, 5.0, 10.0]),
    (55, [1.0, 1.0, 1.0, 1.0, 4.0, 6.0, 6.0, 9.0]),
    (60, [1.0, 1.0, 1.0, 3.0, 5.0, 6.0, 9.0, 9.0]),
    (65, [0.0, 0.0, 1.0, 4.0, 8.0, 8.0, 11.0, 11.0]),
    (69, [1.0, 1.0, 1.0, 3.0, 8.0, 8.0, 10.0, 10.0]),
    (74, [0.0, 0.0, 0.0, 0.0, 4.0, 5.0, 8.0, 10.0]),
    (79, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 5.0, 9.0]),
    (84, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 4.0, 6.0]),
    (89, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 4.0, 9.0]),
    (94, [8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 10.0, 15.0]),
];

/// The same at an emphasis of -1, from mf to pp: the upper partials all but
/// go, by up to 44 dB from 1 kHz up in the lowest notes of the B♭ clarinet.
pub(super) const GENTLE: &Change = &[
    (38, [-4.0, -10.0, -16.0, -29.0, -29.0, -29.0, -29.0, -29.0]),
    (44, [0.0, -6.0, -13.0, -23.0, -23.0, -26.0, -26.0, -26.0]),
    (50, [-8.0, -24.0, -28.0, -44.0, -44.0, -44.0, -44.0, -44.0]),
    (55, [-9.0, -16.0, -24.0, -38.0, -43.0, -43.0, -43.0, -43.0]),
    (60, [-8.0, -8.0, -20.0, -30.0, -40.0, -40.0, -40.0, -40.0]),
    (65, [-5.0, -5.0, -11.0, -23.0, -29.0, -29.0, -29.0, -29.0]),
    (69, [-6.0, -6.0, -6.0, -11.0, -14.0, -24.0, -24.0, -24.0]),
    (74, [-6.0, -6.0, -6.0, -8.0, -10.0, -23.0, -25.0, -25.0]),
    (79, [-10.0, -10.0, -10.0, -10.0, -14.0, -21.0, -29.0, -29.0]),
    (84, [-14.0, -14.0, -14.0, -14.0, -14.0, -16.0, -26.0, -26.0]),
    (89, [-15.0, -15.0, -15.0, -15.0, -15.0, -15.0, -15.0, -15.0]),
    (94, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
];

/// What an emphasis of 1 adds on the bass clarinet over its whole range.
pub(super) const BASS_STRONG: &Change = &[
    (38, [0.0, 0.0, 1.0, 1.0, 1.0, 3.0, 8.0, 8.0]),
    (44, [1.0, 1.0, 1.0, 1.0, 1.0, 4.0, 9.0, 9.0]),
    (49, [4.0, 4.0, 4.0, 4.0, 4.0, 5.0, 10.0, 10.0]),
    (54, [5.0, 5.0, 5.0, 5.0, 5.0, 8.0, 11.0, 11.0]),
    (59, [4.0, 4.0, 4.0, 4.0, 4.0, 8.0, 13.0, 13.0]),
    (64, [8.0, 8.0, 8.0, 8.0, 8.0, 8.0, 13.0, 13.0]),
    (69, [10.0, 10.0, 10.0, 10.0, 10.0, 10.0, 14.0, 14.0]),
    (74, [11.0, 11.0, 11.0, 11.0, 11.0, 11.0, 14.0, 14.0]),
    (79, [6.0, 6.0, 6.0, 6.0, 6.0, 6.0, 10.0, 14.0]),
    (82, [5.0, 5.0, 5.0, 5.0, 5.0, 5.0, 5.0, 13.0]),
];

/// The same at an emphasis of -1.
pub(super) const BASS_GENTLE: &Change = &[
    (38, [-4.0, -10.0, -16.0, -29.0, -29.0, -29.0, -29.0, -29.0]),
    (44, [0.0, -6.0, -13.0, -23.0, -23.0, -26.0, -26.0, -26.0]),
    (49, [0.0, -5.0, -11.0, -21.0, -25.0, -30.0, -30.0, -30.0]),
    (54, [0.0, -5.0, -13.0, -24.0, -28.0, -34.0, -34.0, -34.0]),
    (59, [-3.0, -3.0, -10.0, -25.0, -26.0, -33.0, -33.0, -33.0]),
    (64, [-4.0, -4.0, -4.0, -19.0, -21.0, -30.0, -30.0, -30.0]),
    (69, [0.0, 0.0, 0.0, -9.0, -16.0, -29.0, -29.0, -29.0]),
    (74, [0.0, 0.0, 0.0, -1.0, -9.0, -24.0, -25.0, -26.0]),
    (79, [0.0, 0.0, 0.0, 0.0, -3.0, -14.0, -16.0, -21.0]),
    (82, [0.0, 0.0, 0.0, 0.0, -1.0, -6.0, -10.0, -16.0]),
];
