//! The constants of chiff's `guitar/kinds.rs` and its emphasis as the
//! recordings have them, and as chiff has them after the choices in the
//! recipe's inputs.

use crate::body::{self, RADIATION};
use crate::curve::read;
use crate::notes::hz_of;
use crate::strings::{self, LOSSES, Source, Tones, points};
use chiff_tune::inputs::Inputs;
use chiff_tune::measure::plucked::Plucked;
use chiff_tune::{Error, Result};
use std::collections::BTreeMap;

const STEEL: Source = Source {
    corpus: "meta-steel-guitar",
    layers: &[(1, Some(0)), (2, None), (3, Some(1))],
    plucks: &[(0.09, 0.2), (0.11, 0.2), (0.13, 0.2), (0.11, 0.35)],
};
const ARCHTOP: Source = Source {
    corpus: "shinyguitar",
    layers: &[(1, Some(0)), (2, Some(1)), (3, None), (4, Some(2))],
    plucks: &[
        (0.05, 0.35),
        (0.07, 0.35),
        (0.09, 0.35),
        (0.07, 0.5),
        (0.11, 0.35),
    ],
};
const NYLON: Source = Source {
    corpus: "meta-nylon-guitar",
    layers: &[(1, None), (2, Some(0)), (3, Some(1))],
    plucks: &[(0.11, 0.35), (0.13, 0.35), (0.13, 0.5), (0.15, 0.35)],
};
const IOWA: Source = Source {
    corpus: "iowa-guitar",
    layers: &[(1, Some(0)), (2, None), (3, Some(1))],
    plucks: &[(0.13, 0.35), (0.13, 0.5), (0.15, 0.35)],
};

/// The Hz a string's tone is given at.
const TONES: [f64; 5] = [600.0, 1200.0, 2400.0, 4800.0, 9000.0];

/// The kinds, as the fields name them.
pub const KINDS: [&str; 3] = ["flat_top", "arch_top", "classical"];

/// The resonances fitted, their Hz and their qualities.
fn modes(kind: &str) -> &'static [(f64, f64)] {
    match kind {
        "flat_top" => &[(104.0, 18.0), (192.0, 13.0), (258.0, 16.0), (385.0, 20.0)],
        "arch_top" => &[
            (171.0, 15.0),
            (255.0, 8.0),
            (395.0, 15.0),
            (448.0, 18.0),
            (592.0, 20.0),
        ],
        _ => &[(100.0, 26.0), (200.0, 16.0), (270.0, 14.0), (414.0, 30.0)],
    }
}

/// A guitar's strings, from 1, the highest, and body.
#[derive(Clone)]
struct Found {
    reach: f64,
    width: f64,
    stiffness: [f64; 6],
    losses: [[f64; 11]; 6],
    tones: [[f64; 5]; 6],
    radiation: [f64; 13],
    /// Hz, quality and gain.
    modes: Vec<[f64; 3]>,
}

impl Found {
    /// Its constants named as `chiff::tuning::guitar::constants` names them,
    /// `kind` before them.
    fn fields(&self, kind: &str) -> Vec<(String, f64)> {
        let mut fields = vec![
            (format!("{kind}.reach"), self.reach),
            (format!("{kind}.width"), self.width),
        ];
        for number in 1..=6 {
            let i = number - 1;
            let name = |what: &str| format!("{kind}.{what}.{number}");
            fields.push((name("stiffness"), digits(self.stiffness[i], 2)));
            for (hz, v) in LOSSES.iter().zip(self.losses[i]) {
                fields.push((format!("{}.{hz}", name("loss")), digits(v, 3)));
            }
            for (hz, v) in TONES.iter().zip(self.tones[i]) {
                fields.push((format!("{}.{hz}", name("tone")), tenths(v)));
            }
        }
        for (hz, v) in RADIATION.iter().zip(self.radiation) {
            fields.push((format!("{kind}.radiation.{hz}"), tenths(v)));
        }
        for [hz, q, gain] in &self.modes {
            fields.push((format!("{kind}.mode.{hz}.q"), *q));
            fields.push((format!("{kind}.mode.{hz}.gain"), tenths(*gain)));
        }
        fields
    }
}

fn digits(value: f64, count: usize) -> f64 {
    let text = format!("{value:.*e}", count - 1);
    text.parse().unwrap_or(value)
}

fn tenths(value: f64) -> f64 {
    (10.0 * value).round() / 10.0
}

/// The constants as the recordings have them and as chiff is to have them.
pub struct Fit {
    pub found: BTreeMap<String, f64>,
    pub chosen: BTreeMap<String, f64>,
}

/// The constants from the notes of each corpus, which `notes` gives by its
/// name.
pub fn fit(notes: impl Fn(&str) -> Vec<Plucked>, inputs: &Inputs) -> Result<Fit> {
    let [steel, archtop, nylon, iowa] = [&STEEL, &ARCHTOP, &NYLON, &IOWA].map(|s| {
        let mut notes = notes(s.corpus);
        if s.corpus == ARCHTOP.corpus {
            notes
                .iter_mut()
                .for_each(|n| n.string = archtop_string(n.key));
        }
        notes
    });
    let guitars = [
        flat_top(&steel)?,
        arch_top(&archtop)?,
        classical(&nylon, &iowa)?,
    ];
    let (mut found, mut chosen) = (BTreeMap::new(), BTreeMap::new());
    for (kind, guitar) in KINDS.iter().zip(guitars) {
        found.extend(guitar.fields(kind));
        chosen.extend(shaped(kind, guitar, inputs)?.fields(kind));
    }
    let farther = inputs.adjust("emphasis_quantile")?.number()?;
    for (quantile, into) in [(0.5, &mut found), (farther, &mut chosen)] {
        into.extend(emphasis(&steel, "strong", 3, quantile));
        into.extend(emphasis(&steel, "gentle", 1, 1.0 - quantile));
    }
    for (name, entry) in inputs.all_fixed() {
        if let Some(value) = chosen.get_mut(name) {
            *value = entry.number()?;
        } else if name.contains('.') {
            return Err(Error::new(format!("fixed {name}: no field")));
        }
    }
    Ok(Fit { found, chosen })
}

/// The string of Shinyguitar's note on `key`, by what the notes' stiffness
/// tells; none was played on the second.
fn archtop_string(key: u8) -> u8 {
    match key {
        0..=46 => 6,
        47..=49 => 5,
        50..=55 => 4,
        56..=64 => 3,
        _ => 1,
    }
}

fn found(
    kind: &str,
    notes: &[Plucked],
    tones: &Tones,
    target: &[f64],
    stiff: f64,
) -> Result<Found> {
    let body = body::fitted(target, modes(kind), stiff)?;
    let modes = modes(kind).iter().zip(body.gains);
    let mut losses = strings::losses(notes)?;
    let mut own = tones.strings;
    let mut stiffness = strings::stiffness(notes);
    // Shinyguitar's second string lies between its neighbours.
    for i in 1..5 {
        if let (Some(a), None, Some(b)) = (own[i - 1], own[i], own[i + 1]) {
            own[i] = Some(std::array::from_fn(|j| (a[j] + b[j]) / 2.0));
            losses[i] = std::array::from_fn(|j| (losses[i - 1][j] * losses[i + 1][j]).sqrt());
            stiffness[i] = stiffness[i - 1]
                .zip(stiffness[i + 1])
                .map(|(a, b)| (a * b).sqrt());
        }
    }
    let missing = || Error::new(format!("{kind}: a string without notes"));
    let own: Vec<[f64; 5]> = own.into_iter().collect::<Option<_>>().ok_or_else(missing)?;
    let stiff: Vec<f64> = stiffness
        .into_iter()
        .collect::<Option<_>>()
        .ok_or_else(missing)?;
    Ok(Found {
        reach: tones.reach,
        width: tones.width,
        stiffness: std::array::from_fn(|i| stiff[i]),
        losses,
        tones: std::array::from_fn(|i| own[i]),
        radiation: body.radiation,
        modes: modes.map(|(&(hz, q), gain)| [hz, q, gain]).collect(),
    })
}

fn flat_top(steel: &[Plucked]) -> Result<Found> {
    let tones = strings::tones(steel, &STEEL)?;
    found("flat_top", steel, &tones, &tones.body, 0.5)
}

/// The body below the archtop's lowest partials, which are hardly heard over
/// the noise, is held up.
fn arch_top(archtop: &[Plucked]) -> Result<Found> {
    let tones = strings::tones(archtop, &ARCHTOP)?;
    let least = |hz| read(&[80.0, 130.0, 160.0], &[-26.0, -24.0, -60.0], hz);
    let target = points().into_iter().zip(&tones.body);
    let target: Vec<f64> = target.map(|(hz, &r)| r.max(least(hz))).collect();
    found("arch_top", archtop, &tones, &target, 3.0)
}

/// Two guitars: the strings' tones of Meta's, played with a finger; the losses
/// between the two; the body below 300 Hz halfway between them, their main
/// resonances moved to 200 Hz, a quarter Iowa's from 900 Hz up.
fn classical(nylon: &[Plucked], iowa: &[Plucked]) -> Result<Found> {
    let tones = strings::tones(nylon, &NYLON)?;
    let other = strings::tones(iowa, &IOWA)?;
    let meta = body::moved(&tones.body, 187.0, 200.0);
    let other = body::moved(&other.body, 222.0, 200.0);
    let target: Vec<f64> = points()
        .into_iter()
        .zip(meta.iter().zip(&other))
        .map(|(hz, (meta, other))| {
            let share = read(&[300.0, 900.0], &[0.5, 0.25], hz);
            (1.0 - share) * meta + share * other.max(-50.0)
        })
        .collect();
    let mut found = found("classical", nylon, &tones, &target, 0.5)?;
    for (own, other) in found.losses.iter_mut().zip(strings::losses(iowa)?) {
        for (own, other) in own.iter_mut().zip(other) {
            *own = (*own * other).sqrt();
        }
    }
    Ok(found)
}

/// `guitar` after the inputs' adjustments, its resonances those fixed there.
fn shaped(kind: &str, mut guitar: Found, inputs: &Inputs) -> Result<Found> {
    let number = |name: &str| inputs.adjust(name)?.number();
    let own = |name: &str| inputs.adjust(&format!("{kind}.{name}"));
    let share = number("tone_share")?;
    let (low, high) = (number("tone_least_db")?, number("tone_most_db")?);
    for tone in guitar.tones.iter_mut().flatten() {
        *tone = (share * *tone).clamp(low, high);
    }
    let most = number("tone_most_at_top_db")?;
    guitar.tones.iter_mut().for_each(|t| t[4] = t[4].min(most));

    if kind == "arch_top" {
        let rise = own("losses_rise_to_3_khz")?.number()?;
        guitar
            .losses
            .iter_mut()
            .for_each(|l| l[7] = l[7].max(rise * l[6]));
    }
    let rise = number("losses_rise")?;
    for losses in &mut guitar.losses {
        for i in 8..losses.len() {
            losses[i] = losses[i].max(rise * losses[i - 1]);
        }
    }
    let less = 2f64.powf(own("losses_octaves")?.number()?);
    guitar.losses.iter_mut().flatten().for_each(|l| *l *= less);

    match kind {
        "flat_top" => {
            let most = own("treble_tone_most_db")?.number()?;
            guitar.tones[..3]
                .iter_mut()
                .for_each(|t| t[4] = t[4].min(most));
            let more = own("wound_losses")?.number()?;
            for losses in &mut guitar.losses[3..] {
                losses[8..].iter_mut().for_each(|l| *l *= more);
            }
            let level = own("radiation_to_320_hz_db")?.number()?;
            guitar.radiation[..5].fill(level);
        }
        "arch_top" => {
            let share = own("tone_share")?.number()?;
            guitar.tones.iter_mut().flatten().for_each(|t| *t *= share);
            even(&mut guitar, own("evened")?.number()?);
            let brighter = own("treble_tone_db")?.numbers()?;
            let strings = own("treble_tone_strings")?.numbers()?;
            for (tones, share) in guitar.tones.iter_mut().zip(&strings) {
                for (tone, more) in tones.iter_mut().zip(&brighter) {
                    *tone += share * more;
                }
            }
            let apart = own("d_against_g_db")?.number()?;
            for i in 0..TONES.len() {
                let apart = if i == 0 { apart / 2.0 } else { apart };
                guitar.tones[2][i] -= apart;
                guitar.tones[3][i] += apart;
            }
            let (step, slope) = (
                own("bass_step_db")?.number()?,
                own("bass_slope_db")?.number()?,
            );
            for i in 0..4 {
                let octaves = (RADIATION[4] / RADIATION[i]).log2();
                guitar.radiation[i] = guitar.radiation[4] - step + slope * octaves;
            }
        }
        _ => {}
    }

    let modes = inputs.fixed(&format!("{kind}_modes"))?.rows()?;
    let modes = modes.into_iter().map(|mode| {
        mode.try_into()
            .map_err(|_| Error::new(format!("{kind}_modes: Hz, quality and gain each")))
    });
    guitar.modes = modes.collect::<Result<_>>()?;
    Ok(guitar)
}

/// Each string `share` of the way to the mean of its neighbours, losses by
/// their logarithm; the outer strings count as their own missing neighbour.
fn even(guitar: &mut Found, share: f64) {
    let around = |i: usize| (i.saturating_sub(1), (i + 1).min(5));
    let (tones, losses) = (guitar.tones, guitar.losses);
    for i in 0..6 {
        let (a, b) = around(i);
        for (j, tone) in guitar.tones[i].iter_mut().enumerate() {
            *tone += share * ((tones[a][j] + tones[b][j]) / 2.0 - *tone);
        }
        for (j, loss) in guitar.losses[i].iter_mut().enumerate() {
            let other = (losses[a][j] * losses[b][j]).sqrt();
            *loss *= (other / *loss).powf(share);
        }
    }
}

/// How the partials of the steel strings' `layer` start against those of the
/// middle layer, string by string and fret by fret, each against its bass: in
/// dB, `quantile` of the notes below it, the mean of the low and the high
/// notes.
fn emphasis(steel: &[Plucked], name: &str, layer: u8, quantile: f64) -> Vec<(String, f64)> {
    const NODES: [f64; 7] = [300.0, 600.0, 1000.0, 1600.0, 2500.0, 4000.0, 6500.0];
    let edge = |i: usize| match NODES.get(i) {
        Some(next) => (NODES[i - 1] * next).sqrt(),
        None => 8000.0,
    };
    let power = |note: &Plucked, from: f64, to: f64| {
        let within = note.partials.iter().filter(|p| p.hz >= from && p.hz < to);
        let levels = within.filter_map(|p| p.level(1));
        levels.map(|l| 10f64.powf(l / 10.0)).sum::<f64>()
    };
    let bands = |note: &Plucked| -> [f64; 7] {
        let bass = power(note, 0.0, edge(1).max(1.1 * hz_of(note.key)));
        std::array::from_fn(|i| match i {
            0 => 0.0,
            _ => 10.0 * (power(note, edge(i), edge(i + 1)) / bass).log10(),
        })
    };
    let of = |layer: u8| {
        let notes = steel.iter().filter(move |n| n.layer == layer);
        notes.map(|n| ((n.string, n.key), bands(n)))
    };
    let middle: BTreeMap<(u8, u8), [f64; 7]> = of(2).collect();
    let apart: Vec<(u8, [f64; 7])> = of(layer)
        .filter_map(|(at, bands)| {
            let middle = middle.get(&at)?;
            Some((at.1, std::array::from_fn(|i| bands[i] - middle[i])))
        })
        .collect();
    let mut fields = Vec::new();
    for (i, hz) in NODES.iter().enumerate() {
        let registers = [0..=54, 55..=127].map(|keys| {
            let own = apart.iter().filter(|(key, _)| keys.contains(key));
            let mut own: Vec<f64> = own.map(|(_, a)| a[i]).filter(|v| v.is_finite()).collect();
            own.sort_by(f64::total_cmp);
            let last = own.len().checked_sub(1)?;
            Some(own[(quantile * last as f64).round() as usize])
        });
        let heard: Vec<f64> = registers.into_iter().flatten().collect();
        let mean = heard.iter().sum::<f64>() / heard.len() as f64;
        fields.push((format!("{name}.{hz}"), tenths(mean)));
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> Inputs {
        Inputs::parse(include_str!("../inputs.toml")).unwrap()
    }

    fn guitar() -> Found {
        Found {
            reach: 0.1,
            width: 0.2,
            stiffness: [5e-5; 6],
            losses: [[10.0; 11]; 6],
            tones: std::array::from_fn(|string| [4.0 * string as f64 - 10.0; 5]),
            radiation: [-20.0; 13],
            modes: Vec::new(),
        }
    }

    /// The inputs' choices, the classical guitar's the fewest.
    #[test]
    fn adjusts_the_classical_guitar() {
        let shaped = shaped("classical", guitar(), &inputs()).unwrap();
        assert!((shaped.tones[0][0] + 7.0).abs() < 1e-9);
        assert!((shaped.tones[5][0] - 7.0).abs() < 1e-9);
        assert_eq!(shaped.tones[5][4], 6.0);
        let less = 2f64.powf(-0.15);
        for (i, rises) in [(7, 1.0), (8, 1.15), (10, 1.15f64.powi(3))] {
            assert!((shaped.losses[2][i] - 10.0 * less * rises).abs() < 1e-9);
        }
        assert_eq!(shaped.modes[0], [100.0, 26.0, 9.8]);
        assert_eq!(shaped.radiation, [-20.0; 13]);
    }

    /// The archtop's strings go halfway towards their neighbours.
    #[test]
    fn evens_the_strings() {
        let mut guitar = guitar();
        guitar.tones = [[0.0; 5]; 6];
        guitar.tones[2] = [8.0; 5];
        guitar.losses[2] = [160.0; 11];
        even(&mut guitar, 0.5);
        assert_eq!([1, 2, 3].map(|i| guitar.tones[i][0]), [2.0, 4.0, 2.0]);
        for (i, loss) in [(1, 20.0), (2, 40.0), (3, 20.0)] {
            assert!((guitar.losses[i][0] - loss).abs() < 1e-9);
        }
        assert_eq!(guitar.tones[0][0], 0.0);
    }

    /// Each constant chiff ships has a value from the fit, and the other way
    /// round only modes chiff lacks.
    #[test]
    fn names_what_chiff_ships() {
        let shaped = shaped("arch_top", guitar(), &inputs()).unwrap();
        let fitted: Vec<String> = shaped.fields("arch_top").into_iter().map(|f| f.0).collect();
        let shipped = crate::constants().into_iter().map(|f| f.0);
        let shipped: Vec<String> = shipped.filter(|f| f.starts_with("arch_top.")).collect();
        let sorted = |mut names: Vec<String>| {
            names.sort();
            names
        };
        assert_eq!(sorted(fitted), sorted(shipped));
    }
}
