//! What the guitar's recipe (`tuning/guitar`) sees of the constants here.

use super::kinds::{Response, kind};
use super::strings::{GENTLE, STRONG};
use crate::instrument::GuitarKind;

fn named(name: &str, response: &Response) -> impl Iterator<Item = (String, f64)> {
    response
        .iter()
        .map(move |(hz, v)| (format!("{name}.{hz}"), *v))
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
    named("strong", STRONG)
        .chain(named("gentle", GENTLE))
        .collect()
}
