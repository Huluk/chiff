//! The men's and the women's voice fitted to the singers of a selection, with
//! the recipe's inputs.

use crate::fit::{self, Heard, MEN, Start, Takes, VOWELS, Voice, WOMEN};
use crate::{Take, Tuned, first};
use chiff::Singer;
use chiff_tune::inputs::Inputs;
use chiff_tune::measure::median;
use chiff_tune::provenance::{Fitted, MIN_PEOPLE, PerPerson, Selection};
use chiff_tune::recipe::{Context, Fields};
use chiff_tune::{Error, Result};
use std::collections::BTreeMap;

/// The groups fitted, and what a singer's name in VocalSet starts with.
const GROUPS: [(&str, &str); 2] = [("men", "vocalset/male"), ("women", "vocalset/female")];

/// What is fitted of a voice, beside its formants and bandwidths.
const FITTED: [&str; 12] = [
    "higher.f5",
    "higher.b5",
    "opening",
    "closing",
    "tilt",
    "fundamental_share",
    "spread.formant_scale",
    "spread.f2_scale",
    "spread.closing",
    "spread.tilt_db",
    "spread.vibrato_hz",
    "vibrato_hz",
];

/// How a singer differs from their group's voice.
struct Apart {
    group: &'static str,
    /// Scale, F2 scale, closing and tilt, on all takes and on each half.
    all: [f64; 4],
    halves: [[f64; 4]; 2],
    vibrato_hz: Option<f64>,
}

impl Fields for Apart {
    fn fields(&self) -> Vec<(String, f64)> {
        let names = ["formant_scale", "f2_scale", "closing", "tilt_db"];
        let fields = names.iter().zip(self.all);
        let fields = fields.map(|(name, value)| (name.to_string(), value));
        let rate = self.vibrato_hz.map(|hz| ("vibrato_hz".to_string(), hz));
        fields.chain(rate).collect()
    }
}

/// The constants chiff ships that the recipe fits, or that are chosen instead.
pub fn constants() -> Vec<(String, f64)> {
    let mut fields = Vec::new();
    for ((group, _), singer) in GROUPS.iter().zip([Singer::male(), Singer::female()]) {
        let own = chiff::tuning::voice::constants(&singer).into_iter();
        let formant = |field: &str| {
            let mut name = field.chars();
            name.next().is_some_and(|v| VOWELS.contains(&v)) && name.as_str().starts_with(".f")
        };
        let own = own.filter(|(field, _)| {
            formant(field) || field.starts_with("bandwidth.") || FITTED.contains(&field.as_str())
        });
        fields.extend(own.map(|(field, value)| (format!("{group}.{field}"), value)));
    }
    fields
}

/// Fits both groups to `data`.
pub fn fitted(data: &Selection<'_, Take>, cx: &Context<'_>) -> Result<Fitted<Tuned>> {
    let mut found = BTreeMap::new();
    let mut chosen = BTreeMap::new();
    let mut voices = BTreeMap::new();
    for ((group, singer), start) in GROUPS.into_iter().zip([&MEN, &WOMEN]) {
        let singers = takes(data, singer, |_| true);
        if singers.len() < MIN_PEOPLE {
            let few = format!("{} of VocalSet's {group} are too few", singers.len());
            return Err(Error::new(few));
        }
        let limit = |name: &str| cx.inputs.limit(&format!("{group}_{name}"))?.number();
        let wide = fit::fitted(start, &singers, limit("formants")?);
        let narrow = match limit("u_formants") {
            Ok(limit) => fit::fitted(start, &singers, limit),
            Err(_) => wide.clone(),
        };
        let mut voice = Voice {
            formants: wide.formants,
            ..narrow
        };
        voice.formants[4] = narrow.formants[4];
        let brightest = cx.inputs.limit("tilt_db")?.number()?;
        let step = cx.inputs.adjust("tilt_step_db")?.number()?;
        let tilts = (0..).map(|i| brightest + f64::from(i) * step);
        let tilts: Vec<f64> = tilts.take_while(|tilt| *tilt <= 2.0).collect();
        let (tilt, _) = fit::tilt(start, &voice, &singers, &tilts);

        let first = first(data, group, singer);
        let step = cx.inputs.adjust("formant_step_hz")?.number()?;
        let round = |hz: f64| (hz / step).round() * step;
        let mut keep = |name: String, hz: f64| {
            let name = format!("{group}.{name}");
            found.insert(name.clone(), hz.round());
            chosen.insert(name, round(hz));
        };
        for (vowel, formants) in VOWELS.iter().zip(first.formants) {
            keep(format!("{vowel}.f3"), formants[2]);
            keep(format!("{vowel}.f4"), formants[3]);
        }
        keep("higher.f5".to_string(), first.higher[0].0);
        keep("higher.b5".to_string(), first.higher[0].1);
        for (vowel, formants) in VOWELS.iter().zip(&mut voice.formants) {
            for (hz, k) in formants.iter_mut().zip(1..) {
                keep(format!("{vowel}.f{k}"), *hz);
                *hz = round(*hz);
            }
        }
        let wide = bandwidths(group, first.bandwidths.map(round), cx.inputs)?;
        for ((k, hz), was) in (1..).zip(wide).zip(first.bandwidths) {
            let name = format!("{group}.bandwidth.b{k}");
            found.insert(name.clone(), was.round());
            chosen.insert(name, hz);
        }
        let share = format!("{group}_fundamental_share");
        let share = cx.inputs.fixed(&share)?.number()?;
        for (name, value) in [
            ("opening", voice.opening),
            ("closing", voice.closing),
            ("tilt", tilt),
            ("fundamental_share", share),
        ] {
            let thousandths = (value * 1e3).round() / 1e3;
            chosen.insert(format!("{group}.{name}"), thousandths);
        }
        let start = Start {
            bandwidths: wide,
            ..start.clone()
        };
        voices.insert(group, (start, voice, tilt));
    }

    let apart = apart(data, &voices)?;
    cx.keep_private("singers", &apart)?;
    let spreads = apart.aggregate(|singers| {
        GROUPS.map(|(group, _)| {
            let of_group = singers.iter().filter(|a| a.group == group);
            (group, spread(&of_group.copied().collect::<Vec<_>>()))
        })
    })?;
    for (group, spread) in spreads.value() {
        chosen.extend(spread.iter().map(|(k, v)| (format!("{group}.{k}"), *v)));
    }

    let constants = constants().into_iter().map(|(name, _)| {
        let value = chosen.get(&name);
        let value = value.ok_or_else(|| Error::new(format!("{name}: not fitted")))?;
        Ok((name, *value))
    });
    let constants: Vec<(String, f64)> = constants.collect::<Result<_>>()?;
    found.retain(|name, value| chosen.get(name).is_some_and(|v| v != value));
    let instead_of = found;
    // Of the singers' rows: the choirs are measured but not fitted to.
    Ok(spreads.map(|_| Tuned {
        constants,
        instead_of,
    }))
}

/// How far chiff's voices, those of `tuned` and those the fit starts from lie
/// from all notes of `data`'s singers, in dB by harmonic.
pub fn errors(tuned: &Tuned, data: &Selection<'_, Take>) -> String {
    let mut text = "| | singers | start | chiff | refit |\n|---|---|---|---|---|\n".to_string();
    for ((group, singer), start) in GROUPS.into_iter().zip([&MEN, &WOMEN]) {
        let singers = takes(data, singer, |_| true);
        let notes: Vec<&Heard> = singers.iter().flatten().flatten().collect();
        if notes.is_empty() {
            continue;
        }
        let first = Voice {
            formants: start.formants.map(|f| [f[0], f[1]]),
            opening: start.opening,
            closing: start.closing,
        };
        let own = |fields: &[(String, f64)]| {
            let (voice, tilt, bandwidths) = read(group, fields);
            let start = Start {
                bandwidths,
                ..start.clone()
            };
            fit::error(&start, &voice, tilt, &notes)
        };
        text += &format!(
            "| {group} | {} | {:.2} | {:.2} | {:.2} |\n",
            singers.len(),
            fit::error(start, &first, 0.0, &notes),
            own(&constants()),
            own(&tuned.constants)
        );
    }
    text
}

/// The voice of `group` in a table's `fields`, its tilt and its bandwidths.
fn read(group: &str, fields: &[(String, f64)]) -> (Voice, f64, [f64; 4]) {
    let of = |name: &str| {
        let name = format!("{group}.{name}");
        let field = fields.iter().find(|(field, _)| *field == name);
        field.map_or(f64::NAN, |(_, value)| *value)
    };
    let voice = Voice {
        formants: VOWELS.map(|v| [of(&format!("{v}.f1")), of(&format!("{v}.f2"))]),
        opening: of("opening"),
        closing: of("closing"),
    };
    let bandwidths = [1, 2, 3, 4].map(|k| of(&format!("bandwidth.b{k}")));
    (voice, of("tilt"), bandwidths)
}

/// The bandwidths of F1 to F4: those `fitted` by a factor, but where one is
/// fixed.
fn bandwidths(group: &str, fitted: [f64; 4], inputs: &Inputs) -> Result<[f64; 4]> {
    let factor = inputs.adjust("bandwidth_factor")?.number()?;
    let mut wide = fitted.map(|hz| (factor * hz).round());
    for (hz, k) in wide.iter_mut().zip(1..) {
        if let Ok(fixed) = inputs.fixed(&format!("{group}_f{k}_bandwidth_hz")) {
            *hz = fixed.number()?;
        }
    }
    Ok(wide)
}

/// The voice of `group` fitted from spoken vowels to its straight arpeggios and
/// long tones.
fn first(data: &Selection<'_, Take>, group: &str, singer: &str) -> Start {
    let straight = |take: &str| matches!(take, "arpeggios/straight" | "long_tones/straight");
    let singers = takes(data, singer, straight);
    let notes: Vec<&Heard> = singers.iter().flatten().flatten().collect();
    let spoken = match group {
        "men" => &first::MEN,
        _ => &first::WOMEN,
    };
    first::fitted(spoken, &notes)
}

/// The `wanted` takes on one vowel of each singer whose name starts with
/// `singer`.
fn takes(data: &Selection<'_, Take>, singer: &str, wanted: fn(&str) -> bool) -> Vec<Takes> {
    let people = data.by_person();
    let own = people
        .iter()
        .filter(|(person, _)| person.starts_with(singer));
    let own = own.map(|(_, own)| {
        let takes = own.items().iter().map(|m| &m.value);
        let takes = takes.filter(|take| wanted(&take.labels.take));
        takes.filter_map(heard).collect()
    });
    own.filter(|takes: &Takes| !takes.is_empty()).collect()
}

fn heard(take: &Take) -> Option<Vec<Heard>> {
    fit::take(take.labels.vowel, &take.notes)
}

/// What sets each of VocalSet's singers apart from their group's voice.
fn apart(
    data: &Selection<'_, Take>,
    voices: &BTreeMap<&'static str, (Start, Voice, f64)>,
) -> Result<PerPerson<Fitted<Apart>>> {
    let choirs = |person: &str| !person.starts_with("vocalset/");
    let own = data.by_person().try_map(|person, own| {
        if choirs(person) {
            return Ok(None);
        }
        let group = GROUPS.iter().find(|(_, singer)| person.starts_with(singer));
        let (group, _) = group.ok_or_else(|| Error::new(format!("{person}: man or woman?")))?;
        let (start, voice, tilt) = &voices[group];
        let takes: Takes = own.items().iter().filter_map(|m| heard(&m.value)).collect();
        let notes = |every: usize, from: usize| {
            let takes = takes.iter().skip(from).step_by(every);
            fit::apart(start, voice, *tilt, &takes.flatten().collect::<Vec<_>>())
        };
        let vibrato = own.items().iter().map(|m| &m.value);
        let vibrato = vibrato.filter(|take| take.labels.take.ends_with("/vibrato"));
        let rates = vibrato.flat_map(|take| take.notes.iter().filter_map(|n| n.note.vibrato_rate));
        let apart = Apart {
            group,
            all: notes(1, 0),
            halves: [notes(2, 0), notes(2, 1)],
            vibrato_hz: median(&rates.collect::<Vec<_>>()),
        };
        Ok(Some(own.fitted(apart)))
    })?;
    Ok(own.present())
}

/// How far the singers of a group differ, by standard deviation, less what
/// halves of one singer's takes differ by, and their median vibrato rate.
fn spread(singers: &[&Apart]) -> Vec<(String, f64)> {
    let names = ["formant_scale", "f2_scale", "closing", "tilt_db"];
    let mut fields = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let all: Vec<f64> = singers.iter().map(|a| a.all[i]).collect();
        let halves = singers.iter().map(|a| a.halves[0][i] - a.halves[1][i]);
        let within = halves.map(|d| d * d).sum::<f64>() / singers.len() as f64 / 4.0;
        let between = (variance(&all) - within).max(0.0).sqrt();
        fields.push((format!("spread.{name}"), between));
    }
    let rates: Vec<f64> = singers.iter().filter_map(|a| a.vibrato_hz).collect();
    fields.push(("spread.vibrato_hz".to_string(), variance(&rates).sqrt()));
    fields.push(("vibrato_hz".to_string(), median(&rates).unwrap_or(f64::NAN)));
    let thousandths = |x: f64| (x * 1e3).round() / 1e3;
    fields
        .into_iter()
        .map(|(k, v)| (k, thousandths(v)))
        .collect()
}

fn variance(values: &[f64]) -> f64 {
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let squares = values.iter().map(|v| (v - mean).powi(2));
    squares.sum::<f64>() / (values.len() as f64 - 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_the_scatter_within_a_singer_out_of_the_spread() {
        let singer = |scale: f64, half: f64| Apart {
            group: "men",
            all: [scale, 1.0, 0.2, 0.0],
            halves: [[scale + half, 1.0, 0.2, 0.0], [scale - half, 1.0, 0.2, 0.0]],
            vibrato_hz: Some(5.0 + scale),
        };
        let of = |half: f64| {
            let singers = [0.9, 1.0, 1.1].map(|scale| singer(scale, half));
            spread(&singers.iter().collect::<Vec<_>>())
        };
        assert_eq!(of(0.0)[0], ("spread.formant_scale".to_string(), 0.1));
        assert_eq!(of(0.06)[0].1, 0.08);
        assert_eq!(of(0.2)[0].1, 0.0);
        assert_eq!(of(0.0)[5], ("vibrato_hz".to_string(), 6.0));
    }

    #[test]
    fn every_constant_has_a_tolerance() {
        let inputs = Inputs::parse(include_str!("../inputs.toml")).unwrap();
        let constants = constants();
        assert_eq!(constants.len(), 2 * 36);
        for (field, _) in constants {
            inputs.tolerance(&field).unwrap();
        }
    }
}
