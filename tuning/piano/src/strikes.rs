//! The starts of the notes held, piano by piano: how soon they are there, and
//! what of the body sounds along below the fundamental.

use crate::notes::{Held, Layers, REGISTERS};
use chiff_tune::measure::median;
use chiff_tune::measure::strike::{self, ATTACK, ATTACK_MS, BODY, BODY_MS, Strike};

/// A piano's name, a note of it and its start.
pub type Named<'a> = (&'a str, &'a Held, &'a Strike);

/// The fields of the strikes of the pianos in `layers`, the means over them of
/// each one's medians: the body below the fundamental by band and time at an
/// emphasis of 0, how it changes with the emphasis and how alike it is from
/// key to key; the attack by time, register and band, and how it changes.
/// `from` gives the Hz below which a piano's recordings lack what sounds.
pub fn fields<'a>(
    strikes: impl Iterator<Item = Named<'a>>,
    layers: &Layers,
    from: impl Fn(&str) -> f64,
) -> Vec<(String, f64)> {
    let strikes: Vec<_> = strikes.filter(|(_, (_, pedal), _)| !pedal).collect();
    let pianos: Vec<_> = layers
        .iter()
        .map(|&(name, layers)| {
            let own = strikes.iter().filter(|(piano, _, _)| *piano == name);
            let own: Vec<_> = own.map(|&(_, note, strike)| (note, strike)).collect();
            of_piano(&own, layers, from(name))
        })
        .collect();
    let count = pianos.first().map_or(0, Vec::len);
    let mean = |i: usize| {
        let values = pianos.iter().map(|fields| fields[i].1);
        let values: Vec<f64> = values.filter(|v| v.is_finite()).collect();
        let mean = values.iter().sum::<f64>() / values.len() as f64;
        let rounded = (100.0 * mean).round() / 100.0;
        mean.is_finite().then(|| (pianos[0][i].0.clone(), rounded))
    };
    (0..count).filter_map(mean).collect()
}

fn of_piano(
    notes: &[(&Held, &Strike)],
    [gentle, plain, strong]: [u8; 3],
    from: f64,
) -> Vec<(String, f64)> {
    let of = |layer: u8, low: u8, high: u8| {
        notes.iter().filter_map(move |((note, _), strike)| {
            let own = note.layer == layer && (low..=high).contains(&note.key);
            own.then_some(*strike)
        })
    };
    let middle = |values: Vec<f64>| median(&values).unwrap_or(f64::NAN);
    let mut fields = Vec::new();
    for (band, (low, _)) in BODY.iter().enumerate() {
        let level = |layer: u8, span: usize| {
            if *low < from {
                return f64::NAN;
            }
            let levels = of(layer, 60, 96).filter_map(|s| Some(s.body[band].as_ref()?[span]));
            middle(levels.collect())
        };
        for (span, (ms, _)) in BODY_MS.iter().enumerate() {
            fields.push((format!("body_db.{low}.{ms}"), level(plain, span)));
        }
        // From 10 to 160 ms, where it stands clear in all recordings.
        let change = |layer: u8| {
            let changes = (0..4).map(|span| level(layer, span) - level(plain, span));
            changes.sum::<f64>() / 4.0
        };
        fields.push((format!("body_strong_db.{low}"), change(strong)));
        fields.push((format!("body_gentle_db.{low}"), change(gentle)));
    }
    let alike = strike::likeness(of(plain, 0, 96)).unwrap_or(f64::NAN);
    fields.push(("body_alike".to_string(), alike));
    for (register, low, high) in REGISTERS {
        for (band, (hz, _)) in ATTACK.iter().enumerate() {
            for (span, (ms, _)) in ATTACK_MS.iter().enumerate() {
                let level = |layer: u8| {
                    let levels = of(layer, low, high).map(|s| s.attack[band][span]);
                    middle(levels.collect())
                };
                let place = format!("{ms}.{register}.{hz}");
                fields.push((format!("attack_db.{place}"), level(plain)));
                let change = level(strong) - level(plain);
                fields.push((format!("attack_strong_db.{place}"), change));
            }
        }
    }
    fields
}
