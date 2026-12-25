//! What the harp's recipe (`tuning/harp`) sees of the constants here.

use super::{Kind, STOPPED, concert, folk, kind, render, string};
use crate::instrument::{Harp, HarpKind};
use crate::renderer::Scratch;
use crate::synth::curve::Curve;
use crate::synth::plucked::{DROPS, PluckedModel};
use crate::time::Micros;

/// No first fall: a curve holds no 0.
const NONE: &Curve = &[(60, 1e-9)];

/// The constants of `of`'s strings and body as named numbers, a curve's by
/// note.
pub fn constants(of: HarpKind) -> Vec<(String, f64)> {
    let kind = kind(&Harp::default().kind(of));
    let model = kind.strings;
    let mut fields = Vec::new();
    for (name, curve) in [
        ("decay", model.decays),
        ("upper_loss", model.upper_losses),
        ("treble_loss", model.treble_losses),
        ("corner", model.corners),
        ("strike", model.strikes),
        ("stiffness", model.stiffness),
        ("drop", model.drops),
        ("release", kind.releases),
    ] {
        fields.extend(curve.iter().map(|(note, v)| (format!("{name}.{note}"), *v)));
    }
    fields.extend(
        [
            ("treble_from", model.treble_from),
            ("loss_ramp", model.loss_ramp),
            ("spread_width", model.spread_width),
            ("softening", model.softening),
            ("body.lowest", model.body_lowest),
            ("body.highest", model.body_highest),
        ]
        .map(|(name, value)| (name.to_string(), value)),
    );
    if let Some(hill) = &model.body_hill {
        fields.push(("body.hill_hz".to_string(), hill.hz));
        fields.push(("body.hill_gain".to_string(), hill.gain));
        fields.push(("body.hill_quality".to_string(), hill.quality));
    }
    if let Some(knock) = &model.knock {
        fields.push(("knock.decay".to_string(), knock.decay));
        fields.push(("knock.level".to_string(), knock.levels[0].1));
        let modes = knock.modes.iter();
        fields.extend(modes.map(|(hz, db)| (format!("knock.mode.{hz}"), *db)));
    }
    fields
}

/// How long a first fall takes to 1/e, in s, and a stopped string.
pub fn times() -> (f64, f64) {
    (DROPS, STOPPED)
}

/// `of`'s string at `hz` as [`crate::Renderer`] renders it at `rate`, but
/// its fundamental falling evenly from the start.
pub fn without_first_fall(of: HarpKind, hz: f64, length: Micros, rate: u32) -> Vec<f32> {
    const CONCERT: &PluckedModel = &PluckedModel {
        drops: NONE,
        ..concert::STRINGS
    };
    const FOLK: &PluckedModel = &PluckedModel {
        drops: NONE,
        ..folk::STRINGS
    };
    let kind = Kind {
        strings: match of {
            HarpKind::Concert => CONCERT,
            HarpKind::Folk => FOLK,
        },
        ..kind(&Harp::default().kind(of))
    };
    let mut out = Vec::new();
    let string = string(&kind, hz, Micros(0), 1.0);
    render(
        &kind,
        &[string],
        length,
        rate,
        &mut Scratch::default(),
        &mut out,
    );
    out
}
