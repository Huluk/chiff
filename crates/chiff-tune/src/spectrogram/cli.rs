//! `chiff-tune spectrogram …` and `chiff-tune compare …`.

use std::path::PathBuf;

use super::analysis::Analysis;
use super::axis::{FreqAxis, Scale};
use super::bands::{Bands, Comparison, Reference, cropped};
use super::colours::Colours;
use super::input;
use super::sheet::{self, F0, Overlay, Style};
use crate::{Error, Result, fail, io_at};

/// How to call the two commands.
pub const USAGE: &str = "       chiff-tune spectrogram INPUT -o OUT.png [OPTION ...]
       chiff-tune compare REFERENCE INPUT ... -o OUT.png [--tsv FILE]
           [--bands third | octave] [--difference DB (20, 0.2 to 100)]
           [OPTION ...]   (--tsv, --bands, --difference: compare only)
  INPUT: a WAV file, or chiff:INSTRUMENT[,NOTE ...] rendered as by chiff's
    example render_wav (NOTE midi:ms, midi+midi:ms or hit:ms)
  OPTION: --a4 HZ (440)  --range DB (90, 1 to 300)  --absolute (0 dB at a
    full-scale sine, in bands and differences too; else at each input's
    peak, in bands at its overall level)  --window MS (46.4)  --hop MS (5)
    --width PX (1200)  --height PX (400)  --f0 HZ | track
    --harmonics N (10)  --formants HZ,HZ,...  --colours blue | grey |
    grey-inverted | viridis | magma | inferno (viridis; levels only)";

/// The options followed by a value.
const VALUED: [&str; 14] = [
    "-o",
    "--tsv",
    "--bands",
    "--difference",
    "--a4",
    "--range",
    "--window",
    "--hop",
    "--width",
    "--height",
    "--harmonics",
    "--f0",
    "--formants",
    "--colours",
];

/// The options `spectrogram` refuses.
const COMPARE_ONLY: [&str; 3] = ["--tsv", "--bands", "--difference"];

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq)]
struct Request {
    inputs: Vec<String>,
    out: PathBuf,
    tsv: Option<PathBuf>,
    compare_only: Option<String>,
    bands: Bands,
    style: Style,
    analysis: Analysis,
    reference: Reference,
    overlay: Overlay,
}

fn parse(args: &[&str]) -> Result<Request> {
    let mut r = Request {
        inputs: Vec::new(),
        out: PathBuf::new(),
        tsv: None,
        compare_only: None,
        bands: Bands::Third,
        style: Style {
            axis: FreqAxis {
                scale: Scale::Log,
                lo_hz: 50.0,
                hi_hz: 12_000.0,
                height: 400,
            },
            width: 1200,
            a4: 440.0,
            range_db: 90.0,
            difference_db: 20.0,
            colours: Colours::Viridis,
        },
        analysis: Analysis::default(),
        reference: Reference::Own,
        overlay: Overlay {
            harmonics: 10,
            ..Overlay::default()
        },
    };
    let mut args = args.iter();
    while let Some(&arg) = args.next() {
        if !arg.starts_with('-') {
            r.inputs.push(arg.to_string());
            continue;
        }
        if arg == "--absolute" {
            r.reference = Reference::FullScale;
            continue;
        }
        if !VALUED.contains(&arg) {
            return fail(format!("unknown option {arg}"));
        }
        if COMPARE_ONLY.contains(&arg) && r.compare_only.is_none() {
            r.compare_only = Some(arg.to_string());
        }
        let value = *args
            .next()
            .ok_or_else(|| Error::new(format!("{arg}: wants a value")))?;
        let number = || -> Result<f64> {
            match value.parse::<f64>() {
                Ok(v) if v.is_finite() && v > 0.0 => Ok(v),
                _ => fail(format!("{arg} {value}: want a number above 0")),
            }
        };
        let within = |lo: f64, hi: f64| -> Result<f64> {
            match number()? {
                v if (lo..=hi).contains(&v) => Ok(v),
                _ => fail(format!("{arg} {value}: want {lo} to {hi}")),
            }
        };
        let count = || -> Result<usize> {
            match value.parse::<usize>() {
                Ok(v) if v > 0 => Ok(v),
                _ => fail(format!("{arg} {value}: want a whole number above 0")),
            }
        };
        match arg {
            "-o" => r.out = PathBuf::from(value),
            "--tsv" => r.tsv = Some(PathBuf::from(value)),
            "--bands" => {
                r.bands = match value {
                    "third" => Bands::Third,
                    "octave" => Bands::Octave,
                    _ => return fail(format!("--bands {value}: want third or octave")),
                }
            }
            "--difference" => r.style.difference_db = within(0.2, 100.0)?,
            "--a4" => r.style.a4 = number()?,
            "--range" => r.style.range_db = within(1.0, 300.0)?,
            "--window" => r.analysis.window_s = number()? / 1000.0,
            "--hop" => r.analysis.hop_s = number()? / 1000.0,
            "--width" => r.style.width = count()?,
            "--height" => r.style.axis.height = count()?,
            "--harmonics" => r.overlay.harmonics = count()?,
            "--f0" => {
                r.overlay.f0 = Some(match value {
                    "track" => F0::Tracked,
                    _ => F0::Hz(number()?),
                })
            }
            "--formants" => {
                r.overlay.formants = value
                    .split(',')
                    .map(|v| match v.parse::<f64>() {
                        Ok(v) if v.is_finite() && v > 0.0 => Ok(v),
                        _ => fail(format!("--formants {value}: want Hz,Hz,...")),
                    })
                    .collect::<Result<_>>()?
            }
            "--colours" => {
                r.style.colours = Colours::named(value).ok_or_else(|| {
                    Error::new(format!(
                        "--colours {value}: want one of the maps in the usage"
                    ))
                })?
            }
            _ => return fail(format!("unknown option {arg}")),
        }
    }
    if r.out.as_os_str().is_empty() {
        return fail("no -o OUT.png");
    }
    Ok(r)
}

/// Runs `chiff-tune spectrogram` (`compare` false) or `compare` with
/// `args`: writes the picture, prints how the inputs were aligned and,
/// for `compare`, the table of average levels per band.
pub fn run(compare: bool, args: &[&str]) -> Result<()> {
    let r = parse(args)?;
    match (compare, r.inputs.len()) {
        (false, 1) => {}
        (false, _) => return fail("spectrogram: one INPUT"),
        (true, 0 | 1) => return fail("compare: a REFERENCE and at least one INPUT"),
        (true, _) => {}
    }
    if let (false, Some(option)) = (compare, &r.compare_only) {
        return fail(format!("{option}: for compare only"));
    }
    let mut inputs = r
        .inputs
        .iter()
        .map(|s| input::load(s))
        .collect::<Result<Vec<_>>>()?;
    let common = common_start(&inputs.iter().map(|(l, _)| l.as_str()).collect::<Vec<_>>());
    for (label, _) in &mut inputs {
        label.drain(..common.len());
    }
    let axis = r.style.axis;
    let c = Comparison::of(
        &inputs,
        &r.analysis,
        r.reference,
        r.style.range_db,
        r.bands,
        (axis.lo_hz, axis.hi_hz),
    );
    let frames = c.spectra[0].frames.len();
    let pitch: Vec<Vec<Option<f64>>> = if r.overlay.f0 == Some(F0::Tracked) {
        inputs
            .iter()
            .map(|(_, a)| {
                let a = cropped(a, c.alignment.seconds);
                sheet::tracked_pitch(&a, r.analysis.hop_s, frames)
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut about = Vec::new();
    if !common.is_empty() {
        about.push(format!("labels without their common start {common}"));
    }
    if compare {
        about.push(format!("ref: {}", inputs[0].0));
    }
    about.extend(c.alignment.notes.iter().cloned());
    about.push(format!(
        "Hann window {:.1} ms, hop {:.1} ms; A4 = {} Hz; 0 dB {}",
        r.analysis.window_s * 1000.0,
        r.analysis.hop_s * 1000.0,
        r.style.a4,
        match r.reference {
            Reference::Own if compare => {
                "at each input's loudest bin, in bands at its overall level"
            }
            Reference::Own => "at the loudest bin",
            Reference::FullScale => "at a full-scale sine",
        }
    ));
    let image = sheet::draw(&c, &r.style, &r.overlay, &pitch, compare, &about);
    image.write_png(&r.out)?;
    for line in &about {
        println!("# {line}");
    }
    if compare {
        let table = c.table();
        print!("{}", table.text());
        if let Some(path) = &r.tsv {
            std::fs::write(path, table.tsv()).map_err(io_at(path))?;
        }
    }
    println!("# wrote {}", r.out.display());
    Ok(())
}

/// The start all of `labels` share, up to and with its last `-`, `_`
/// or space, leaving each label at least one character; empty for fewer
/// than two labels.
fn common_start(labels: &[&str]) -> String {
    let [first, rest @ ..] = labels else {
        return String::new();
    };
    if rest.is_empty() {
        return String::new();
    }
    let mut shared = first.chars().count();
    for label in rest {
        shared = first
            .chars()
            .zip(label.chars())
            .take(shared)
            .take_while(|(a, b)| a == b)
            .count();
    }
    let shortest = labels.iter().map(|l| l.chars().count()).min().unwrap_or(0);
    let start: String = first
        .chars()
        .take(shared.min(shortest.saturating_sub(1)))
        .collect();
    start
        .rfind(['-', '_', ' '])
        .map_or(String::new(), |end| start[..=end].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_set_the_picture_and_are_checked() {
        let r = parse(&[
            "a.wav",
            "-o",
            "x.png",
            "--a4",
            "415",
            "--f0",
            "track",
            "--formants",
            "500,1500",
            "--hop",
            "2",
            "--absolute",
            "--colours",
            "grey-inverted",
        ])
        .unwrap();
        assert_eq!(r.inputs, ["a.wav"]);
        assert_eq!(r.out, PathBuf::from("x.png"));
        assert_eq!(r.style.a4, 415.0);
        assert_eq!(r.overlay.f0, Some(F0::Tracked));
        assert_eq!(r.overlay.formants, [500.0, 1500.0]);
        assert_eq!(r.analysis.hop_s, 0.002);
        assert_eq!(r.reference, Reference::FullScale);
        assert_eq!(r.style.colours, Colours::GreyInverted);
        assert!(parse(&["a.wav", "-o", "x.png", "--colours", "jet"]).is_err());
        let plain = parse(&["a.wav", "-o", "x.png"]).unwrap();
        assert_eq!(plain.style.colours, Colours::Viridis);
        assert!(parse(&["a.wav"]).is_err());
        assert!(parse(&["a.wav", "-o", "x.png", "--hop", "0"]).is_err());
        assert!(parse(&["a.wav", "-o", "x.png", "--bands", "half"]).is_err());
        assert!(parse(&["a.wav", "-o", "x.png", "--range"]).is_err());
        assert!(parse(&["a.wav", "-h", "-o", "x.png"]).is_err());
        assert!(parse(&["a.wav", "-o", "x.png", "--formants", "500,inf"]).is_err());
        for (option, value) in [
            ("--range", "0.5"),
            ("--range", "1e9"),
            ("--difference", "0.1"),
            ("--difference", "101"),
        ] {
            assert!(parse(&["a.wav", "-o", "x.png", option, value]).is_err());
        }
        assert!(
            parse(&[
                "a.wav",
                "-o",
                "x.png",
                "--range",
                "3",
                "--difference",
                "0.4"
            ])
            .is_ok()
        );
        let ignored = run(false, &["a.wav", "-o", "x.png", "--bands", "octave"]);
        assert!(ignored.is_err_and(|e| e.to_string().contains("compare only")));
        assert_eq!(common_start(&["piteå", "piteå"]), "");
        assert_eq!(common_start(&["take-ä", "take-ö"]), "take-");
        assert_eq!(
            common_start(&["e-F3-r1-rec", "e-F3-d00-main", "e-F3-d12"]),
            "e-F3-"
        );
        assert_eq!(common_start(&["e-F3-", "e-F3-x"]), "e-");
        assert_eq!(common_start(&["take1", "take2"]), "");
        assert_eq!(common_start(&["e-F3-r1"]), "");
    }
}
