//! The measuring library on recordings: VocalSet's arpeggios with vibrato
//! and long tones without, of train singers, from the cache. Needs the
//! corpus there and its manifest in `tuning/data/vocalset.tsv` (it comes
//! with the next pull request; without it, the test passes with a note);
//! run with `cargo test -p chiff-tune --release -- --ignored`.

use chiff_tune::Workspace;
use chiff_tune::cache;
use chiff_tune::manifest::Split;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::median;
use chiff_tune::measure::notes::{self, Note, RATE};

/// The notes of up to 24 train files of VocalSet in `folder`, spread over
/// its rows.
fn notes_in(folder: &str) -> Vec<Note> {
    let ws = Workspace::here();
    let manifest = ws.manifest("vocalset").expect("the manifest of VocalSet");
    let rows: Vec<_> = manifest
        .rows
        .iter()
        .filter(|r| r.split == Split::Train && r.path.contains(folder) && r.path.ends_with(".wav"))
        .collect();
    assert!(!rows.is_empty(), "no train files in {folder}");
    let rows: Vec<_> = rows
        .iter()
        .step_by(rows.len().div_ceil(24))
        .copied()
        .collect();
    cache::verify(&ws.cache, &manifest, rows.iter().copied()).unwrap();
    rows.iter()
        .flat_map(|row| {
            let path = ws.cache.file(&manifest.corpus, row);
            let audio = Audio::read_wav(&path).unwrap().halved_to(RATE);
            notes::notes(&audio.samples, audio.rate)
        })
        .collect()
}

#[test]
#[ignore = "needs VocalSet in the cache and tuning/data/vocalset.tsv"]
fn vocalset_vibrato_reads_as_sung() {
    let manifest = Workspace::here().manifest_path("vocalset");
    if !manifest.exists() {
        eprintln!("skipped: no manifest at {}", manifest.display());
        return;
    }
    let swung = notes_in("/arpeggios/vibrato/");
    let straight = notes_in("/long_tones/straight/");
    for n in swung.iter().chain(&straight) {
        assert!((60.0..=1400.0).contains(&n.f0), "{n:?}");
    }
    let measured = |notes: &[Note]| -> (Vec<f64>, Vec<f64>) {
        let held: Vec<&Note> = notes.iter().filter(|n| n.vibrato_cents.is_some()).collect();
        (
            held.iter().filter_map(|n| n.vibrato_rate).collect(),
            held.iter().filter_map(|n| n.vibrato_cents).collect(),
        )
    };
    let (swung_rates, swung_cents) = measured(&swung);
    let (straight_rates, straight_cents) = measured(&straight);
    assert!(
        swung_rates.len() * 5 > swung_cents.len() * 4,
        "{swung_rates:?}"
    );
    assert!(
        straight_rates.len() * 2 < straight_cents.len(),
        "{straight_rates:?}"
    );
    let rate = median(&swung_rates).unwrap();
    assert!((4.5..=7.0).contains(&rate), "{rate}");
    let (wide, narrow) = (
        median(&swung_cents).unwrap(),
        median(&straight_cents).unwrap(),
    );
    assert!(wide > 2.0 * narrow, "{wide} {narrow}");
}
