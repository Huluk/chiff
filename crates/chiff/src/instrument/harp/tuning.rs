//! What the harp's recipe (`tuning/harp`) sees of the constants here.

use super::{STOPPED, strings, strings_of};
use crate::instrument::HarpKind;
use crate::signal::from_db;
use crate::synth::plucked::{BOARD_DB, SLIPS};
pub use crate::synth::plucked::{PluckedString, heard, partial_of};

/// The recorded strings of `of`, each its key and its swings: of each its pitch
/// as a multiple of the string's, its loss per s, its size and its phase in
/// turns.
pub fn strings(of: HarpKind) -> Vec<(u8, Vec<[f64; 4]>)> {
    let strings = strings_of(of).recorded.iter();
    let string = |&(key, swings): &(u8, &[(u32, u16, i16, u16)])| {
        let swing = |&(ratio, loss, size, phase): &(u32, u16, i16, u16)| {
            [
                f64::from(ratio) / 1e5,
                f64::from(loss) / 10.0,
                from_db(f64::from(size) / 100.0),
                f64::from(phase) / 1000.0,
            ]
        };
        (key, swings.iter().map(swing).collect())
    };
    strings.map(string).collect()
}

/// How much one pluck differs from another: the standard deviations of each
/// partial's level in dB and of the logarithm of a loss.
pub fn varies() -> (&'static [f64], f64) {
    (strings::VARIES, strings::FADES)
}

/// How long a stopped string takes to 1/e, in s.
pub fn stopped() -> f64 {
    STOPPED
}

/// What was chosen by hand: how long a string takes to slip off the finger, in
/// ms by note, and the level of the board, in dB.
pub fn chosen() -> Vec<(String, f64)> {
    let slips = SLIPS
        .iter()
        .map(|(note, ms)| (format!("slips.{note}"), *ms));
    slips.chain([("board_db".to_string(), BOARD_DB)]).collect()
}
