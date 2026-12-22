//! Prints how far each case's render is from its reference, as a
//! Markdown table; exits 1 where a measure is beyond its limit.
//!
//! cargo run -p chiff-similarity --release --features organ -- [FILTER]
//!
//! FILTER keeps the cases whose name contains it. `--wav DIR` also writes
//! each render to DIR as a 32-bit float WAV; `--from DIR` measures the
//! WAVs a `--wav` run wrote there instead of rendering (to measure the
//! renders of the references' revision anew). `--write NOTE` measures the
//! renders anew and rewrites the reference files, NOTE (the chiff
//! revision, why) going into their header: only for a change of sound
//! that is meant, named in its pull request.

use std::error::Error;
use std::path::PathBuf;

use chiff_similarity::cases::RATE;
use chiff_similarity::compare::{Distance, Limits};
use chiff_similarity::measure::{Measures, measure};
use chiff_similarity::reference;
use chiff_similarity::{nominal, render, sets};

fn write_wav(path: &PathBuf, samples: &[f32], rate: u32) -> Result<(), Box<dyn Error>> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut wav = hound::WavWriter::create(path, spec)?;
    for &s in samples {
        wav.write_sample(s)?;
    }
    wav.finalize()?;
    Ok(())
}

fn read_wav(path: &PathBuf, rate: u32) -> Result<Vec<f32>, Box<dyn Error>> {
    let mut wav = hound::WavReader::open(path)?;
    if wav.spec().sample_rate != rate || wav.spec().channels != 1 {
        return Err(format!("{}: not mono at {rate} Hz", path.display()).into());
    }
    Ok(wav.samples::<f32>().collect::<Result<_, _>>()?)
}

fn cell(value: Option<f64>, decimals: usize) -> String {
    match value {
        None => "-".to_string(),
        Some(v) if v.is_nan() => "missing".to_string(),
        Some(v) => format!("{v:+.decimals$}"),
    }
}

/// What the command line asks for.
#[derive(Debug, Default, PartialEq)]
struct Options {
    wav: Option<PathBuf>,
    from: Option<PathBuf>,
    note: Option<String>,
    filter: Option<String>,
}

fn options(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut o = Options::default();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--wav" => o.wav = Some(PathBuf::from(args.next().ok_or("--wav DIR")?)),
            "--from" => o.from = Some(PathBuf::from(args.next().ok_or("--from DIR")?)),
            "--write" => o.note = Some(args.next().ok_or("--write NOTE")?),
            _ if arg.starts_with('-') => return Err(format!("unknown option {arg}")),
            _ if o.filter.is_some() => return Err(format!("a second FILTER: {arg}")),
            _ => o.filter = Some(arg),
        }
    }
    if o.note.is_some() && o.filter.is_some() {
        return Err("--write rewrites every case: no FILTER".into());
    }
    Ok(o)
}

fn main() -> Result<(), Box<dyn Error>> {
    let Options {
        wav,
        from,
        note,
        filter,
    } = options(std::env::args().skip(1))?;
    if let Some(dir) = &wav {
        std::fs::create_dir_all(dir)?;
    }
    let limits = Limits::default();
    let (mut faulty, mut matched) = (0, 0);
    let mut files = Vec::new();
    if note.is_none() {
        println!(
            "| set | case | length Δ ms | level Δ dB | peak dBFS | onset Δ ms | pitch Δ cents | \
             against nominal cents | partial Δ dB | below Δ dB | centroid Δ cents | band Δ dB | \
             same bits | beyond limits |"
        );
        println!("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|---|");
    }
    for set in sets() {
        let references = if note.is_none() {
            reference::parse(&std::fs::read_to_string(&set.references)?)?
        } else {
            Vec::new()
        };
        let mut lines = Vec::new();
        for case in &set.cases {
            if filter
                .as_ref()
                .is_some_and(|f| !case.name.contains(f.as_str()))
            {
                continue;
            }
            matched += 1;
            let (samples, got): (Vec<f32>, Measures) = match &from {
                Some(dir) => {
                    let samples = read_wav(&dir.join(format!("{}.wav", case.name)), case.rate)?;
                    let got = measure(&samples, case.rate, &case.probes);
                    (samples, got)
                }
                None => render(&set, case)?,
            };
            if let Some(dir) = &wav {
                write_wav(&dir.join(format!("{}.wav", case.name)), &samples, case.rate)?;
            }
            if note.is_some() {
                lines.push(reference::line(&case.name, &got)?);
                continue;
            }
            let Some((_, want)) = references.iter().find(|(n, _)| *n == case.name) else {
                println!("| {} | {} | no reference ||||||||||||", set.name, case.name);
                faulty += 1;
                continue;
            };
            let d = Distance::between(&got, want, &nominal(case), &limits);
            let faults = d.faults(&limits);
            faulty += usize::from(!faults.is_empty());
            println!(
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                set.name,
                case.name,
                cell(Some(d.length_ms), 2),
                cell(Some(d.level_db), 2),
                cell(Some(d.peak_db), 1),
                cell(Some(d.onset_ms), 1),
                cell(d.pitch_cents, 2),
                cell(d.nominal_cents, 1),
                cell(d.partial_db, 2),
                cell(d.below_db, 2),
                cell(Some(d.centroid_cents), 1),
                cell(d.band_db, 2),
                if d.same_bits { "yes" } else { "no" },
                faults.join("; ")
            );
        }
        if let Some(note) = &note {
            let text = format!(
                "{}{}\n",
                reference::header(set.name, note, RATE)?,
                lines.join("\n")
            );
            files.push((set.references.clone(), text, lines.len()));
        }
    }
    if matched == 0 {
        return Err(format!("no case matches {}", filter.unwrap_or_default()).into());
    }
    for (path, text, cases) in files {
        std::fs::write(&path, text)?;
        eprintln!("{}: {cases} cases", path.display());
    }
    if faulty > 0 {
        eprintln!("{faulty} cases beyond their limits");
        std::process::exit(1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Result<Options, String> {
        options(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn reads_its_options() {
        assert_eq!(parsed(&[]), Ok(Options::default()));
        let o = parsed(&["piano", "--wav", "w", "--from", "f"]).unwrap();
        assert_eq!(o.filter.as_deref(), Some("piano"));
        assert_eq!((o.wav, o.from), (Some("w".into()), Some("f".into())));
        assert_eq!(
            parsed(&["--write", "n"]).unwrap().note.as_deref(),
            Some("n")
        );
        for wrong in [
            &["-h"][..],
            &["--wave", "w"],
            &["piano", "flute"],
            &["--write", "n", "piano"],
            &["--wav"],
        ] {
            assert!(parsed(wrong).is_err(), "{wrong:?}");
        }
    }
}
