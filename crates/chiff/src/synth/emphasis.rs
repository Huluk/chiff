//! What an emphasis changes on the winds: the level of each partial against
//! the fundamental, by note and Hz.

use crate::math::note_of;
use crate::signal::from_db;
use crate::synth::curve::around;

/// The Hz of a [`Row`]'s values.
pub const HZ: [f64; 8] = [250.0, 400.0, 630.0, 1000.0, 1600.0, 2500.0, 4000.0, 6300.0];

/// What is added to the partials at each of [`HZ`], in dB.
pub type Row = [f64; HZ.len()];

/// Rows by MIDI note.
pub type Change = [(i32, Row)];

/// Makes `partials`, amplitudes of the harmonics of a note at `hz`, those of
/// one played at `emphasis`, from -1 to 1: `strong` is added at 1, `gentle`
/// at -1, held beyond their notes and Hz.
pub(crate) fn emphasise(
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
