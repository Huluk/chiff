//! The voice's measure stage on recordings in the cache (`tuning/data/`);
//! fails where a corpus is not there. Run with
//! `cargo test -p tune-voice --release -- --ignored`.

use chiff::{Event, Instrument, Micros, Pitch, Session, Singer, Style, Track, TrackNote, Voice};
use chiff_tune::Workspace;
use chiff_tune::cache::{self, Cache};
use chiff_tune::manifest::{Manifest, Row};
use chiff_tune::measure::audio::Audio;
use chiff_tune::recipe::{self, Recipe, Stage};
use std::fmt::Write;
use std::fs;
use tune_voice::endings::{self, DEPTHS, Ending, median, quantile};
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

/// The last of `samples` at 24 kHz, sung by chiff: two notes, the second held.
fn chiff_ends(singer: Singer, key: u8, seed: u64) -> Ending {
    let note = |key, at, length| {
        let (at, length) = (Micros::from_millis(at), Micros::from_millis(length));
        Event::Note(TrackNote::new(Pitch::Key(key), at, length))
    };
    let notes = vec![note(key - 2, 0, 500), note(key, 500, 1500)];
    let voice = Instrument::Voice(Voice::new(singer));
    let track = Track::new(voice, Style::Melody, notes).seed(seed);
    let samples = Session::new(24_000).unwrap().render(&track).unwrap();
    let mut samples: Vec<f64> = samples.samples.iter().map(|&s| f64::from(s)).collect();
    samples.resize(samples.len() + 24_000, 0.0);
    endings::ending(&samples, 24_000).unwrap()
}

/// A line of chiff's dies away as the phrases of VocalSet's excerpts do: between the
/// quarter that is quickest and the quarter that is slowest.
#[test]
#[ignore = "needs the excerpts of VocalSet in the cache"]
fn lines_die_away_as_phrases_do() {
    let ws = Workspace::here();
    let m = ws.manifest("vocalset").unwrap();
    let sung = |row: &&Row| {
        let take = |take| row.path.contains(take);
        row.split.to_string() == "train"
            && (take("/excerpts/straight/") || take("/excerpts/vibrato/"))
    };
    let rows: Vec<&Row> = m.rows.iter().filter(sung).collect();
    cache::verify(&ws.cache, &m, rows.iter().copied()).unwrap();
    let recorded: Vec<Ending> = rows
        .iter()
        .filter_map(|row| {
            let audio = Audio::read_wav(&ws.cache.file("vocalset", row)).unwrap();
            let audio = audio.halved_to(24_000);
            endings::ending(&audio.samples, audio.rate)
        })
        .collect();
    let mut ours = Vec::new();
    for seed in 0..8 {
        ours.push(chiff_ends(Singer::male(), 55, seed));
        ours.push(chiff_ends(Singer::female(), 67, seed));
    }
    println!("{} phrases", recorded.len());
    let compare = |name: &str, of: &dyn Fn(&Ending) -> Option<f64>| {
        let all: Vec<f64> = recorded.iter().filter_map(of).collect();
        let [low, middle, high] = [0.25, 0.5, 0.75].map(|q| quantile(all.clone(), q));
        let chiff = median(ours.iter().filter_map(of).collect());
        println!("{name}: {middle:.1} ({low:.1} to {high:.1}), chiff {chiff:.1}");
        (low..=high).contains(&chiff)
    };
    // Singers vary in this, and chiff's vowels are duller from the start.
    compare("duller by 3 dB down, dB", &|e| Some(e.dulls_db[0]));
    compare("duller by 10 dB down, dB", &|e| Some(e.dulls_db[1]));
    let mut within = true;
    for (k, down) in DEPTHS.iter().enumerate() {
        within &= compare(&format!("{down} dB down, ms"), &|e| e.falls_ms[k]);
    }
    assert!(within);
}
