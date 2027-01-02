//! What the harp's recipe (`tuning/harp`) sees of the constants here.

use super::{STOPPED, roll, strings, strings_of};
use crate::instrument::HarpKind;
use crate::signal::from_db;
use crate::synth::plucked::{BOARD_DB, BRIGHTER_FROM, SLIPS, SLIPS_SOONER, heard_on};
pub use crate::synth::plucked::{PluckedString, partial_of};

/// The first 0.8 s of a note at `hz` on `string` of a harp, before it is levelled, at
/// 48 kHz; its loudness in LUFS and its peak. The string slips off the finger within
/// `slip` ms, if given.
pub fn heard(string: PluckedString<'_>, hz: f64, slip: Option<f64>) -> (Vec<f64>, f64, f64) {
    heard_on(&strings_of(HarpKind::Concert), string, hz, slip)
}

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

/// What an emphasis of 1 adds to a partial's level in dB, by semitones above its
/// string's pitch, and to the logarithm of its loss, by note.
pub fn emphasis() -> [&'static [(i32, f64)]; 2] {
    [strings::BRIGHTER, strings::SOONER]
}

/// How long a stopped string takes to 1/e, in s.
pub fn stopped() -> f64 {
    STOPPED
}

/// What was chosen by hand: how long a string takes to slip off the finger, in
/// ms by note, the level of the board, in dB, from how many Hz up an emphasis
/// brightens, by how many octaves sooner the string slips off then, how far apart
/// the strings of a roll are, in ms, and how much rolls differ.
pub fn chosen() -> Vec<(String, f64)> {
    let slips = SLIPS
        .iter()
        .map(|(note, ms)| (format!("slips.{note}"), *ms));
    let others = [
        ("board_db".to_string(), BOARD_DB),
        ("brighter_from_hz".to_string(), BRIGHTER_FROM),
        ("slips_sooner".to_string(), SLIPS_SOONER),
        ("roll_gap_ms".to_string(), roll::GAP.0 as f64 / 1000.0),
        ("roll_speed".to_string(), roll::SPEED),
        ("roll_apart".to_string(), roll::APART),
        ("roll_level_db".to_string(), roll::LEVEL),
        ("pinched_ms".to_string(), roll::PINCHED / 1000.0),
    ];
    slips.chain(others).collect()
}
