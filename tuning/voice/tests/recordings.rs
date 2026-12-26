//! The voice's measure stage on recordings in the cache (`tuning/data/`);
//! fails where a corpus is not there. Run with
//! `cargo test -p tune-voice --release -- --ignored`.

use chiff_tune::Workspace;
use chiff_tune::cache::{self, Cache};
use chiff_tune::manifest::{Manifest, Row};
use chiff_tune::recipe::{self, Recipe, Stage};
use std::fmt::Write;
use std::fs;
use tune_voice::{VoiceRecipe, labels, octaves, score};

fn manifests(ws: &Workspace) -> Vec<Manifest> {
    VoiceRecipe
        .corpora()
        .iter()
        .map(|c| ws.manifest(c).unwrap_or_else(|e| panic!("{e}")))
        .collect()
}

/// The text of `m` with only `rows`.
fn manifest_text(m: &Manifest, rows: &[&Row]) -> String {
    let mut text = String::new();
    for (key, value) in &m.head {
        let _ = writeln!(text, "#{key}\t{value}");
    }
    text += "path\tsha256\tbytes\turl\tsinger\tsplit\tnote\n";
    for r in rows {
        let _ = writeln!(
            text,
            "{}\t{}\t{}\t-\t{}\t{}\t{}",
            r.path,
            r.sha256,
            r.bytes,
            r.singer.as_deref().unwrap_or("-"),
            r.split,
            r.note
        );
    }
    text
}

#[test]
#[ignore = "needs VocalSet, CSD and Cantoría in the cache"]
fn every_name_score_and_pitch_track_reads() {
    let ws = Workspace::here();
    for m in manifests(&ws) {
        let mut sung = 0;
        for row in &m.rows {
            sung += usize::from(labels::of(&m.corpus, row).unwrap().is_some());
            let path = ws.cache.file(&m.corpus, row);
            if row.path.ends_with(".mid") {
                cache::verify(&ws.cache, &m, [row]).unwrap();
                let ons = score::note_ons(&fs::read(&path).unwrap()).unwrap();
                assert!(ons.len() > 50, "{}: {}", row.path, ons.len());
            } else if row.path.ends_with(".csv") {
                cache::verify(&ws.cache, &m, [row]).unwrap();
                octaves::read_track(&fs::read_to_string(&path).unwrap()).unwrap();
            }
        }
        assert!(sung > 40, "{}: {sung}", m.corpus);
    }
}

/// The measure stage on a few files of each corpus, in a cache of its own
/// linked from the shared one.
#[test]
#[ignore = "needs VocalSet, CSD and Cantoría in the cache"]
fn measures_a_few_files_of_each_corpus() {
    let ws = Workspace::here();
    let root = std::env::temp_dir().join(format!("tune-voice-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("tuning/data")).unwrap();
    fs::create_dir_all(root.join("tuning/voice")).unwrap();
    let inputs = ws.root.join("tuning/voice/inputs.toml");
    fs::copy(inputs, root.join("tuning/voice/inputs.toml")).unwrap();
    let small = Workspace {
        root: root.clone(),
        cache: Cache::new(root.join("data")),
    };
    for m in manifests(&ws) {
        let pick = |p: &str| m.rows.iter().find(|r| r.path.contains(p)).unwrap();
        let rows: Vec<&Row> = match m.corpus.as_str() {
            "vocalset" => [
                "female1/arpeggios/vibrato/",
                "male4/long_tones/straight/",
                "male4/excerpts/",
            ]
            .map(pick)
            .to_vec(),
            "csd" => ["locus_Bajos_1", "locus_bajo_midi"].map(pick).to_vec(),
            _ => ["Audio/Cantoria_LBM2_A", "F0_pyin/Cantoria_LBM2_A"]
                .map(pick)
                .to_vec(),
        };
        let path = root.join(format!("tuning/data/{}.tsv", m.corpus));
        fs::write(&path, manifest_text(&m, &rows)).unwrap();
        let m = Manifest::load(&path).unwrap();
        let linked = cache::adopt(&small.cache, &m, &ws.cache.raw(&m.corpus)).unwrap();
        let needed = |path: &String| {
            let row = m.rows.iter().find(|r| r.path == *path).unwrap();
            VoiceRecipe.needs(&m.corpus, row)
        };
        assert!(
            linked.differs.is_empty() && !linked.missing.iter().any(needed),
            "{}: {}",
            m.corpus,
            linked.summary()
        );
    }

    let text = recipe::run(&VoiceRecipe, &small, Stage::Measure)
        .unwrap()
        .text;
    for line in [
        "vocalset: 2 of 3 files",
        "csd: 1 of 2 files",
        "cantoria: 1 of 2 files",
    ] {
        assert!(text.contains(line), "{text}");
    }
    let table = fs::read_to_string(small.cache.measured("voice").join("measured.tsv")).unwrap();
    let mut lines = table.lines();
    let columns: Vec<&str> = lines.next().unwrap().split('\t').collect();
    assert_eq!(columns.len(), 19);
    let at = |name: &str| columns.iter().position(|c| *c == name).unwrap();
    let mut corpora = std::collections::BTreeMap::<&str, usize>::new();
    for line in lines {
        let cells: Vec<&str> = line.split('\t').collect();
        assert_eq!(cells.len(), columns.len(), "{line}");
        *corpora.entry(cells[0]).or_default() += 1;
        let f0: f64 = cells[at("f0_hz")].parse().unwrap();
        assert!((30.0..=1400.0).contains(&f0), "{line}");
        assert!(["0", "12", "-12"].contains(&cells[at("octave")]), "{line}");
        let loudest = cells[at("harmonics_db")]
            .split(',')
            .filter(|h| *h == "0.00");
        assert_eq!(loudest.count(), 1, "{line}");
    }
    assert_eq!(corpora.len(), 3, "{corpora:?}");
    assert!(corpora.values().all(|&n| n >= 3), "{corpora:?}");

    let fit = recipe::run(&VoiceRecipe, &small, Stage::Fit);
    assert!(fit.is_err_and(|e| e.to_string().contains("too few")));
    fs::remove_dir_all(&root).unwrap();
}
