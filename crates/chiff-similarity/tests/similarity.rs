//! Every case against its reference: each measure printed, a fault only
//! beyond the limits of `Limits::default`.

use chiff::{Accent, Sound};
use chiff_similarity::cases::Case;
use chiff_similarity::compare::{Distance, Limits};
use chiff_similarity::measure::{Measures, measure};
use chiff_similarity::{Set, nominal, reference, render, sets};

#[test]
fn sounds_like_its_references() {
    let limits = Limits::default();
    let mut faults = Vec::new();
    for set in sets() {
        let text = std::fs::read_to_string(&set.references).expect("the reference file");
        let references = reference::parse(&text).expect("a reference file as written");
        let names: Vec<&str> = set.cases.iter().map(|c| c.name.as_str()).collect();
        let listed: Vec<&str> = references.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names, listed,
            "{}: the cases and the reference lines",
            set.name
        );
        for (case, (_, want)) in set.cases.iter().zip(&references) {
            let (_, got) = render(&set, case).expect("a case that renders");
            let d = Distance::between(&got, want, &nominal(case), &limits);
            println!("{} {}: {d:?}", set.name, case.name);
            faults.extend(
                d.faults(&limits)
                    .into_iter()
                    .map(|f| format!("{}: {f}", case.name)),
            );
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

/// The case `name` of chiff's set, with its reference.
fn case(name: &str) -> (Set, Case, Measures) {
    let set = sets().into_iter().next().expect("chiff's set");
    let text = std::fs::read_to_string(&set.references).expect("the reference file");
    let want = reference::parse(&text)
        .expect("a reference file as written")
        .into_iter()
        .find(|(n, _)| n == name)
        .expect("the case's reference")
        .1;
    let case = set
        .cases
        .iter()
        .find(|c| c.name == name)
        .expect("the case")
        .clone();
    (set, case, want)
}

#[test]
fn catches_energy_in_a_band_quiet_in_the_reference() {
    let limits = Limits::default();
    let (set, case, want) = case("piano-C6");
    let (mut samples, _) = render(&set, &case).expect("a case that renders");
    let power = samples.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / samples.len() as f64;
    let amplitude = (2.0 * power * 10f64.powf(-1.2)).sqrt();
    for (i, s) in samples.iter_mut().enumerate() {
        let t = i as f64 / f64::from(case.rate);
        *s += (amplitude * (2.0 * std::f64::consts::PI * 4000.0 * t).sin()) as f32;
    }
    let got = measure(&samples, case.rate, &case.probes);
    let faults = Distance::between(&got, &want, &nominal(&case), &limits).faults(&limits);
    assert!(faults.iter().any(|f| f.starts_with("band")), "{faults:?}");
}

#[test]
fn catches_any_string_of_the_chord_silent() {
    let limits = Limits::default();
    let (set, case, want) = case("guitar-Cmaj7");
    let Sound::Chord(chord) = &case.sound else {
        panic!("a chord");
    };
    for i in 0..chord.hz.len() {
        let silent = Case {
            sound: Sound::Chord(chord.clone().accent(Accent::new(i, -120.0))),
            ..case.clone()
        };
        let (_, got) = render(&set, &silent).expect("a case that renders");
        let faults = Distance::between(&got, &want, &nominal(&case), &limits).faults(&limits);
        assert!(
            faults.iter().any(|f| f.starts_with("partial dB")),
            "string {i}: {faults:?}"
        );
    }
}

#[test]
fn tells_the_accented_click_from_the_plain() {
    let limits = Limits::default();
    let (set, accented, want) = case("metronome-accented");
    let (_, plain, _) = case("metronome");
    let (samples, _) = render(&set, &plain).expect("a case that renders");
    let got = measure(&samples, accented.rate, &accented.probes);
    let faults = Distance::between(&got, &want, &nominal(&accented), &limits).faults(&limits);
    assert!(
        faults.iter().any(|f| f.starts_with("partial dB")),
        "{faults:?}"
    );
}
