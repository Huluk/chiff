//! Two sets of renders compared: two versions of chiff on one machine, bit
//! for bit, or two platforms, within chiff's promise.

use crate::renders::Render;

/// How far a sample may differ between platforms: 2^-20 (−120 dBFS),
/// chiff's promise (doc/concepts.md, "Seeds and determinism").
pub const ACROSS_PLATFORMS: f64 = 1.0 / (1u64 << 20) as f64;

/// What a comparison found: a report in Markdown, and what fails it.
#[derive(Debug, Default)]
pub struct Outcome {
    pub report: String,
    pub faults: Vec<String>,
}

fn find<'a>(renders: &'a [Render], name: &str) -> Option<&'a Render> {
    renders.iter().find(|r| r.name == name)
}

/// The names in `of` that `within` lacks.
fn lacking(of: &[Render], within: &[Render]) -> Vec<String> {
    of.iter()
        .filter(|r| find(within, &r.name).is_none())
        .map(|r| r.name.clone())
        .collect()
}

/// The largest difference between two samples, the shorter sound followed
/// by silence; infinite where either sample is not finite.
fn largest_difference(a: &[f32], b: &[f32]) -> f64 {
    (0..a.len().max(b.len()))
        .map(|i| {
            let of = |s: &[f32]| f64::from(s.get(i).copied().unwrap_or(0.0));
            let difference = (of(a) - of(b)).abs();
            if difference.is_finite() {
                difference
            } else {
                f64::INFINITY
            }
        })
        .fold(0.0, f64::max)
}

fn dbfs(amplitude: f64) -> String {
    if amplitude == 0.0 {
        "none".to_string()
    } else {
        format!("{:.1} dBFS", 20.0 * amplitude.log10())
    }
}

fn same_bits(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits())
}

/// `head` against `base`, rendered on one machine: a sound that differs in
/// any bit is a fault, unless its instrument's revision rose.
pub fn versions(base: &[Render], head: &[Render]) -> Outcome {
    let mut out = Outcome::default();
    let mut rows = String::new();
    let (mut same, mut changed) = (0, 0);
    for new in head {
        let Some(old) = find(base, &new.name) else {
            continue;
        };
        if old.rate == new.rate && same_bits(&old.samples, &new.samples) {
            same += 1;
            continue;
        }
        changed += 1;
        let meant = new.revision > old.revision;
        if !meant {
            out.faults.push(format!(
                "{}: sounds otherwise, but revision({}) did not rise ({} to {})",
                new.name, new.instrument, old.revision, new.revision
            ));
        }
        rows += &format!(
            "| {} | {} | {} to {} | {:+} | {} | {} |\n",
            new.name,
            new.instrument,
            old.revision,
            new.revision,
            new.samples.len() as i64 - old.samples.len() as i64,
            dbfs(largest_difference(&old.samples, &new.samples)),
            if meant { "meant" } else { "**not meant?**" },
        );
    }
    if same + changed == 0 {
        out.faults.push("no sound in both versions".to_string());
    }
    out.report = format!("{same} sounds identical, {changed} changed.\n");
    if !rows.is_empty() {
        out.report += "\n| Sound | Instrument | Revision | Samples longer | Largest difference | |\n\
                       |---|---|---|---|---|---|\n";
        out.report += &rows;
    }
    for (what, names) in [
        ("New", lacking(head, base)),
        ("No longer compared", lacking(base, head)),
    ] {
        if !names.is_empty() {
            out.report += &format!("\n{what}: {}.\n", names.join(", "));
        }
    }
    out
}

/// Renders of one version on several platforms, each pair against each
/// other: every sample within [`ACROSS_PLATFORMS`].
pub fn platforms(all: &[(String, Vec<Render>)]) -> Outcome {
    let mut out = Outcome::default();
    if all.len() < 2 {
        out.faults.push("fewer than two platforms".to_string());
    }
    out.report += "| Platforms | Identical | Largest difference | In |\n|---|---|---|---|\n";
    for (i, (a_name, a)) in all.iter().enumerate() {
        for (b_name, b) in &all[i + 1..] {
            let pair = format!("{a_name}, {b_name}");
            for name in lacking(a, b).into_iter().chain(lacking(b, a)) {
                out.faults.push(format!("{pair}: {name} on one only"));
            }
            let (mut same, mut both, mut most, mut most_in) = (0, 0, 0.0, "");
            for x in a {
                let Some(y) = find(b, &x.name) else { continue };
                both += 1;
                same += usize::from(same_bits(&x.samples, &y.samples));
                if x.samples.len() != y.samples.len() {
                    out.faults.push(format!(
                        "{pair}: {}: {} samples against {}",
                        x.name,
                        x.samples.len(),
                        y.samples.len()
                    ));
                }
                let difference = largest_difference(&x.samples, &y.samples);
                if difference > ACROSS_PLATFORMS {
                    out.faults.push(format!(
                        "{pair}: {}: differs by {}, over {}",
                        x.name,
                        dbfs(difference),
                        dbfs(ACROSS_PLATFORMS)
                    ));
                }
                if difference > most {
                    (most, most_in) = (difference, &x.name);
                }
            }
            if both == 0 {
                out.faults.push(format!("{pair}: no sound on both"));
            }
            out.report += &format!(
                "| {pair} | {same} of {both} | {} | {most_in} |\n",
                dbfs(most)
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(name: &str, revision: u32, samples: &[f32]) -> Render {
        Render {
            name: name.to_string(),
            instrument: "Harp".to_string(),
            revision,
            rate: 48_000,
            samples: samples.to_vec(),
        }
    }

    #[test]
    fn a_changed_sound_needs_a_higher_revision() {
        let old = [sound("a", 2, &[0.5, 0.25])];
        let last_bit = f32::from_bits(0.25f32.to_bits() + 1);
        for (samples, revision, faults) in [
            (&[0.5, 0.25][..], 2, 0),
            (&[0.5, 0.25], 3, 0),
            (&[0.5, last_bit], 2, 1),
            (&[0.5, last_bit], 1, 1),
            (&[0.5, last_bit], 3, 0),
            (&[0.5], 2, 1),
            (&[0.5, 0.25, 0.0], 2, 1),
            (&[0.5, f32::NAN], 2, 1),
        ] {
            let out = versions(&old, &[sound("a", revision, samples)]);
            assert_eq!(out.faults.len(), faults, "{samples:?} {revision}: {out:?}");
        }
    }

    #[test]
    fn tells_which_sounds_are_in_one_version_only() {
        let (a, b) = (sound("a", 1, &[0.5]), sound("b", 1, &[0.5]));
        let c = sound("c", 1, &[0.5]);
        let out = versions(&[a.clone(), b.clone()], &[b, c.clone()]);
        assert!(out.faults.is_empty(), "{out:?}");
        assert!(out.report.contains("New: c."), "{out:?}");
        assert!(out.report.contains("No longer compared: a."), "{out:?}");
        assert_eq!(versions(&[a], &[c]).faults.len(), 1);
    }

    #[test]
    fn platforms_agree_within_the_promise() {
        let on = |samples: &[f32]| vec![sound("a", 1, samples)];
        let by = |difference: f64| [0.5, difference as f32];
        for (samples, faults) in [
            (&by(0.0)[..], 0),
            (&by(ACROSS_PLATFORMS), 0),
            (&by(1.5 * ACROSS_PLATFORMS), 1),
            (&by(f64::NAN), 1),
            (&[0.5], 1),
        ] {
            let all = [
                ("x".to_string(), on(&[0.5, 0.0])),
                ("y".to_string(), on(samples)),
            ];
            let out = platforms(&all);
            assert_eq!(out.faults.len(), faults, "{samples:?}: {out:?}");
        }
        assert_eq!(platforms(&[("x".to_string(), on(&[0.5]))]).faults.len(), 1);
        let other = vec![sound("b", 1, &[0.5])];
        let apart = [("x".to_string(), on(&[0.5])), ("y".to_string(), other)];
        assert_eq!(platforms(&apart).faults.len(), 3);
    }
}
