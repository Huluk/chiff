//! What the guitar's recipes (`tuning/guitar`, `tuning/guitar-slurs`,
//! `tuning/guitar-palm`) see of the constants here.

use super::kinds::{Response, kind};
use super::palm::{FIRM, USUAL};
use super::run::{HAMMER, PULL};
use super::strings::{Finger, GENTLE, STRONG};
use crate::instrument::GuitarKind;

fn named(name: &str, response: &Response) -> Vec<(String, f64)> {
    response
        .iter()
        .map(|(hz, v)| (format!("{name}.{hz}"), *v))
        .collect()
}

/// The constants of `of`'s strings and body as named numbers, the strings
/// from 6, the lowest, to 1, what goes over Hz by Hz.
pub fn constants(of: GuitarKind) -> Vec<(String, f64)> {
    let kind = kind(of);
    let mut fields = vec![
        ("reach".to_string(), kind.reach),
        ("width".to_string(), kind.width),
    ];
    for (string, number) in kind.strings.iter().zip((1..=6).rev()) {
        fields.push((format!("stiffness.{number}"), string.stiffness));
        fields.push((format!("level.{number}"), string.level));
        fields.extend(named(&format!("loss.{number}"), string.losses));
        fields.extend(named(&format!("tone.{number}"), string.tone));
    }
    fields.extend(named("radiation", kind.radiation));
    for mode in kind.modes {
        fields.push((format!("mode.{}.q", mode.hz), mode.q));
        fields.push((format!("mode.{}.gain", mode.hz), mode.gain));
    }
    fields
}

/// What an emphasis of 1 (`strong`) and of -1 (`gentle`) add to the
/// partials' starting levels, in dB by Hz.
pub fn emphasis() -> Vec<(String, f64)> {
    [named("strong", STRONG), named("gentle", GENTLE)].concat()
}

/// What sounds on of a string's partials and what the finger adds, hammered
/// on and pulled off, in dB by Hz, and how much more per semitone.
pub fn slurs() -> Vec<(String, f64)> {
    let fingers = [("hammer", &HAMMER), ("pull", &PULL)];
    let of = |(name, finger): (&str, &Finger)| {
        let mut fields = named(&format!("{name}.carried"), finger.carried);
        fields.extend(named(&format!("{name}.fresh"), finger.fresh));
        fields.push((format!("{name}.wider"), finger.wider));
        fields
    };
    fingers.into_iter().flat_map(of).collect()
}

/// How much faster partials fall under a palm resting on the strings as
/// usual and firmly, per s by Hz, and how it changes their start, in dB.
pub fn palms() -> Vec<(String, f64)> {
    let of = |(name, palm): (&str, &super::palm::Palm)| {
        let mut fields = named(&format!("{name}.loss"), palm.loss);
        fields.extend(named(&format!("{name}.tone"), palm.tone));
        fields
    };
    [("usual", &USUAL), ("firm", &FIRM)]
        .into_iter()
        .flat_map(of)
        .collect()
}
