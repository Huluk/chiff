//! The command's errors: none of its output is written where it fails.

use std::path::Path;
use std::process::Command;

use chiff_similarity::cases::RATE;
use chiff_similarity::sets;

fn command() -> Command {
    Command::new(env!("CARGO_BIN_EXE_chiff-similarity"))
}

fn write_wav(path: &Path, samples: &[f32]) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: RATE,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut wav = hound::WavWriter::create(path, spec).expect("a WAV file");
    for &s in samples {
        wav.write_sample(s).expect("a sample written");
    }
    wav.finalize().expect("the WAV finished");
}

#[test]
fn fails_where_no_case_matches() {
    let out = command().arg("no-such-case").output().expect("the command");
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("no case matches"));
}

#[test]
fn writes_no_reference_where_a_case_fails_to_measure() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("unmeasurable");
    std::fs::create_dir_all(&dir).expect("the WAV folder");
    let sets = sets();
    let mut state: u32 = 1;
    for (s, set) in sets.iter().enumerate() {
        for (c, case) in set.cases.iter().enumerate() {
            let last = s + 1 == sets.len() && c + 1 == set.cases.len();
            let seconds = case.probes.iter().fold(0.2f64, |m, p| m.max(p.to)) + 0.05;
            let samples: Vec<f32> = (0..(seconds * f64::from(RATE)) as usize)
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 17;
                    state ^= state << 5;
                    if last {
                        0.0
                    } else {
                        state as f32 / u32::MAX as f32 * 0.5 - 0.25
                    }
                })
                .collect();
            write_wav(&dir.join(format!("{}.wav", case.name)), &samples);
        }
    }
    let before: Vec<String> = sets
        .iter()
        .map(|s| std::fs::read_to_string(&s.references).expect("the reference file"))
        .collect();
    let out = command()
        .args(["--write", "a test", "--from"])
        .arg(&dir)
        .output()
        .expect("the command");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    let last = &sets
        .last()
        .expect("a set")
        .cases
        .last()
        .expect("a case")
        .name;
    assert!(
        stderr.contains(&format!("{last}: a measure missing")),
        "{stderr}"
    );
    for (set, text) in sets.iter().zip(&before) {
        let after = std::fs::read_to_string(&set.references).expect("the reference file");
        assert!(after == *text, "{} rewritten", set.references.display());
    }
}
