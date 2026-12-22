//! `chiff-tune spectrogram …` and `chiff-tune compare …`.

use std::path::PathBuf;

use super::analysis::Analysis;
use super::axis::bark_hz;
use super::bands::{Bands, Comparison, Reference, cropped};
use super::colours::Colours;
use super::input;
use super::mode::Mode;
use super::sheet::{self, F0, Overlay, Style};
use crate::{Error, Result, fail, io_at};

/// How to call the two commands.
pub const USAGE: &str = "       chiff-tune spectrogram INPUT -o OUT.png [OPTION ...]
       chiff-tune compare REFERENCE INPUT ... -o OUT.png [--tsv FILE]
           [--bands third | octave] [--difference DB (20, 0.2 to 100)]
           [OPTION ...]   (--tsv, --bands, --difference: compare only)
  INPUT: a WAV file, or chiff:INSTRUMENT[,NOTE ...] rendered as by chiff's
    example render_wav (NOTE midi:ms, midi+midi:ms or hit:ms)
  OPTION: --mode pitch | vowel | modes (pitch: 50 Hz to 12 kHz, log,
    note lines; vowel: 0 to 4 kHz on a Bark scale, Bark bands from the
    pitch's; modes: 0 to 8 kHz linear, singer's formant and twang bands
    shaded, vocal-mode bands with twang, alpha and Hammarberg; defaults
    below as pitch / vowel and modes)
    --a4 HZ (440)  --range DB (90 / 65, 1 to 300)  --absolute (0 dB at a
    full-scale sine, in bands and differences too; else in spectrograms
    at each input's peak / at the sheet's 99.7th percentile, in bands at
    each input's overall level)  --window MS (46.4 / 42.7)
    --hop MS (5 / 4)  --width PX (1200)  --height PX (400)
    --f0 HZ | track | none (none / track)  --harmonics N (10)
    --blocks (harmonics as blocks of their level; wants --f0)
    --formants HZ,HZ,...  --bands third | octave | bark | modes
    (third / bark / modes)
    --colours blue | grey | grey-inverted | viridis | magma | inferno
    (viridis / magma; levels only)";

/// The options followed by a value.
const VALUED: [&str; 15] = [
    "-o",
    "--mode",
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

fn named_mode(value: &str) -> Result<Mode> {
    Mode::named(value).ok_or_else(|| {
        let names: Vec<&str> = Mode::ALL.iter().map(|m| m.name()).collect();
        Error::new(format!("--mode {value}: want {}", names.join(" or ")))
    })
}

fn parse(args: &[&str]) -> Result<Request> {
    let mode = match args.iter().rposition(|a| *a == "--mode") {
        None => Mode::Pitch,
        Some(at) => named_mode(args.get(at + 1).copied().unwrap_or_default())?,
    };
    let mut r = Request {
        inputs: Vec::new(),
        out: PathBuf::new(),
        tsv: None,
        compare_only: None,
        bands: mode.bands(),
        style: Style {
            axis: mode.axis(400),
            width: 1200,
            a4: 440.0,
            range_db: mode.range_db(),
            difference_db: 20.0,
            colours: mode.colours(),
            mode,
            blocks: false,
        },
        analysis: mode.analysis(),
        reference: mode.reference(),
        overlay: Overlay {
            f0: mode.f0(),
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
        if arg == "--blocks" {
            r.style.blocks = true;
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
            "--mode" => {
                named_mode(value)?;
            }
            "--tsv" => r.tsv = Some(PathBuf::from(value)),
            "--bands" => {
                r.bands = match value {
                    "third" => Bands::Third,
                    "octave" => Bands::Octave,
                    "bark" => Bands::Bark,
                    "modes" => Bands::Modes,
                    _ => {
                        return fail(format!(
                            "--bands {value}: want third, octave, bark or modes"
                        ));
                    }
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
                r.overlay.f0 = match value {
                    "track" => Some(F0::Tracked),
                    "none" => None,
                    _ => Some(F0::Hz(number()?)),
                }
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
    if r.style.blocks && r.overlay.f0.is_none() {
        return fail("--blocks: wants a pitch, --f0 HZ or track");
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
    let mut c = Comparison::of(
        &inputs,
        &r.analysis,
        r.reference,
        r.style.range_db,
        r.bands,
        (axis.lo_hz, axis.hi_hz),
    );
    let frames = c.spectra[0].frames.len();
    let pitch: Vec<Vec<Option<f64>>> =
        if r.overlay.f0 == Some(F0::Tracked) || (compare && c.kind == Bands::Modes) {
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
    let mut from = None;
    if c.kind == Bands::Bark {
        let (lo, why) = bark_start(r.overlay.f0, &pitch);
        c.bands_from(lo.max(axis.lo_hz));
        from = Some(why);
    }
    if compare {
        about.extend(band_note(&c, from.as_deref()));
        if c.kind == Bands::Modes {
            about.push(
                "twang: harmonics 2.8-4.5 kHz over 0-2 kHz; alpha: 1-5 kHz over 0-1 kHz; \
                 hammarberg: loudest harmonic 0-2 kHz over 2-5 kHz; in dB per frame with a \
                 tracked pitch, then their mean, as vocal_modes.py (with chiff-tune's pitch \
                 track and window)"
                    .to_string(),
            );
        }
    }
    let blocks = r.style.blocks && r.overlay.f0.is_some();
    let view = match r.style.mode {
        Mode::Pitch if blocks => Some("frequency on a log scale"),
        Mode::Pitch => None,
        Mode::Vowel => Some("frequency on a Bark scale (Traunmueller 1990), 1.4-2.2 kHz shaded"),
        Mode::Modes => Some(
            "frequency linear; shaded the singer's formant band, 2.4-3.2 kHz, and twang's, \
             2.8-4.5 kHz (twice where they overlap)",
        ),
    };
    if let Some(view) = view {
        about.push(format!(
            "{view}{}",
            match (r.overlay.f0, blocks) {
                (Some(F0::Hz(hz)), true) => format!(
                    "; harmonic k of {hz} Hz drawn from (k - 0.5) to (k + 0.5) f0 at its level"
                ),
                (Some(F0::Tracked), true) => "; harmonic k of the tracked pitch drawn from \
                     (k - 0.5) to (k + 0.5) f0 at its level, grey where no pitch was found"
                    .to_string(),
                (Some(F0::Hz(hz)), false) => format!("; harmonics of {hz} Hz dashed"),
                (Some(F0::Tracked), false) => "; harmonics of the tracked pitch dotted".to_string(),
                (None, _) => String::new(),
            }
        ));
    }
    about.push(format!(
        "Hann window {:.1} ms, hop {:.1} ms; {}0 dB {}",
        r.analysis.window_s * 1000.0,
        r.analysis.hop_s * 1000.0,
        match r.style.mode {
            Mode::Pitch => format!("A4 = {} Hz; ", r.style.a4),
            Mode::Vowel | Mode::Modes => String::new(),
        },
        match r.reference {
            Reference::Own if compare && blocks => {
                "at each input's loudest harmonic, in bands at its overall level"
            }
            Reference::Own if compare => {
                "at each input's loudest bin, in bands at its overall level"
            }
            Reference::Own if blocks => "at the loudest harmonic",
            Reference::Own => "at the loudest bin",
            Reference::Shared if compare && blocks => {
                "at the 99.7th percentile of the harmonics of the input where it is \
                 highest, for all panels; in bands at each input's overall level"
            }
            Reference::Shared if compare => {
                "at the 99.7th percentile of the bins shown of the input where it is \
                 highest, for all panels; in bands at each input's overall level"
            }
            Reference::Shared if blocks => "at the 99.7th percentile of the harmonics",
            Reference::Shared => "at the 99.7th percentile of the bins shown",
            Reference::FullScale => "at a full-scale sine",
        }
    ));
    let image = sheet::draw(&c, &r.style, &r.overlay, &pitch, compare, &about);
    image.write_png(&r.out)?;
    for line in &about {
        println!("# {line}");
    }
    if compare {
        let table = c.table(&pitch);
        print!("{}", table.text());
        if let Some(path) = &r.tsv {
            std::fs::write(path, table.tsv()).map_err(io_at(path))?;
        }
    }
    println!("# wrote {}", r.out.display());
    Ok(())
}

/// Where Bark bands start, and why: at the band holding the pitch `f0`,
/// of the tracked one the lowest input's median (`pitch`), else 1 Bark.
fn bark_start(f0: Option<F0>, pitch: &[Vec<Option<f64>>]) -> (f64, String) {
    match f0 {
        Some(F0::Hz(hz)) => (hz, format!("the one holding {hz} Hz")),
        Some(F0::Tracked) => match pitch.iter().filter_map(|p| median(p)).reduce(f64::min) {
            Some(hz) => (hz, format!("the one holding the lowest pitch, {hz:.0} Hz")),
            None => (bark_hz(1.5), "1 Bark (no pitch found)".to_string()),
        },
        None => (bark_hz(1.5), "1 Bark".to_string()),
    }
}

/// The median of the frames' values where there are any.
fn median(values: &[Option<f64>]) -> Option<f64> {
    let mut found: Vec<f64> = values.iter().flatten().copied().collect();
    found.sort_by(f64::total_cmp);
    (!found.is_empty()).then(|| found[found.len() / 2])
}

/// Where `c`'s bands start (`from`), where the last is cut at the
/// picture's top, and which inputs could not have measured it uncut.
fn band_note(c: &Comparison, from: Option<&str>) -> Option<String> {
    let mut parts: Vec<String> = from.map(|f| format!("from {f}")).into_iter().collect();
    if let (Some(full), Some(last)) = (c.kind.cut_top(c.top_hz), c.bands.last()) {
        let mut cut = format!(
            "the last cut at the top, {:.0}-{:.0} of {:.0}-{full:.0} Hz",
            last.lo, last.hi, last.lo
        );
        let short: Vec<&str> = c
            .labels
            .iter()
            .zip(&c.spectra)
            .filter(|(_, s)| s.nyquist() < full)
            .map(|(l, _)| l.as_str())
            .collect();
        if !short.is_empty() {
            cut += &format!(
                " ({})",
                short
                    .iter()
                    .map(|l| format!("{l}: rate under {:.0} Hz", 2.0 * full))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        parts.push(cut);
    }
    (!parts.is_empty()).then(|| format!("{} bands: {}", c.kind.name(), parts.join("; ")))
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
    use crate::measure::audio::Audio;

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
        assert_eq!((plain.style.mode, plain.bands), (Mode::Pitch, Bands::Third));
        assert_eq!(plain.reference, Reference::Own);
        let vowel = parse(&["a.wav", "--range", "50", "--mode", "vowel", "-o", "x.png"]).unwrap();
        assert_eq!((vowel.bands, vowel.style.range_db), (Bands::Bark, 50.0));
        assert_eq!(vowel.overlay.f0, Some(F0::Tracked));
        assert_eq!(
            (vowel.reference, vowel.style.blocks),
            (Reference::Shared, false)
        );
        let modes = parse(&["a.wav", "-o", "x.png", "--mode", "modes"]).unwrap();
        assert_eq!(
            (modes.bands, modes.reference),
            (Bands::Modes, Reference::Shared)
        );
        let vowel_args = ["a.wav", "-o", "x.png", "--mode", "vowel", "--blocks"];
        assert!(parse(&vowel_args).unwrap().style.blocks);
        assert!(parse(&[&vowel_args[..], &["--f0", "none"]].concat()).is_err());
        let last = parse(&["a.wav", "-o", "x.png", "--mode", "vowel", "--mode", "pitch"]);
        assert_eq!(last.unwrap().style.mode, Mode::Pitch);
        assert!(parse(&["a.wav", "-o", "x.png", "--mode", "bad", "--mode", "vowel"]).is_err());
        assert!(parse(&["a.wav", "-o", "x.png", "--mode"]).is_err());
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
        let tracked = [
            vec![Some(200.0), Some(210.0), None],
            vec![None, Some(175.0)],
        ];
        assert_eq!(bark_start(Some(F0::Tracked), &tracked).0, 175.0);
        assert_eq!(bark_start(Some(F0::Tracked), &[vec![None]]).0, bark_hz(1.5));
        assert_eq!(bark_start(None, &[]).0, bark_hz(1.5));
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

    #[test]
    fn the_band_note_names_each_input_too_slow_for_the_cut_band() {
        let inputs: Vec<(String, Audio)> = [("ref", 44_100), ("low", 8000), ("lower", 6000)]
            .into_iter()
            .map(|(label, rate)| {
                let samples = vec![0.0; rate as usize / 2];
                (label.to_string(), Audio { samples, rate })
            })
            .collect();
        let c = Comparison::of(
            &inputs,
            &Analysis::default(),
            Reference::Shared,
            120.0,
            Bands::Bark,
            (0.0, 4000.0),
        );
        let note = band_note(&c, None).unwrap();
        assert!(
            note.ends_with(" (low: rate under 8773 Hz, lower: rate under 8773 Hz)"),
            "{note}"
        );
    }
}
