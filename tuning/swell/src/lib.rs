//! The recipe of the organ's swell box: how much a closed one takes from the
//! sound, by octave, from recordings of a cluster held while the box closes.

use chiff::InstrumentKind;
use chiff::tuning::swell as tuning;
use chiff_tune::inputs::Inputs;
use chiff_tune::manifest::Row;
use chiff_tune::measure::audio::Audio;
use chiff_tune::measure::spectrum::power_spectrum;
use chiff_tune::play::write_wav;
use chiff_tune::provenance::{Fitted, Selection};
use chiff_tune::recipe::{Context, Corpus, Fields, Recipe};
use chiff_tune::{Error, Result, Workspace, cache, least_squares};
use std::fmt::Write;
use std::path::Path;

/// The octaves measured, by their middle in Hz. Below, one of the three organs
/// hardly sounds; above, the closed chapel is close to the recording's noise.
pub const BANDS: [f64; 7] = [125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];

/// How many frames of a recording are measured in a second.
const FRAMES: u32 = 4;

/// The rate the box is fitted at.
const RATE: u32 = 48_000;

/// The swell box's recipe.
pub struct SwellRecipe;

/// The power in each of [`BANDS`], frame by frame.
type Frames = Vec<Vec<f64>>;

/// A closed box.
#[derive(Debug, Clone)]
pub struct Closed {
    /// dB off all of the sound.
    level: f64,
    /// dB more off what lies well above `hz`.
    shelf: f64,
    hz: f64,
    /// What each recorded box takes in each of [`BANDS`], for the report.
    recorded: Vec<(String, Vec<f64>)>,
}

impl Closed {
    fn numbers(&self) -> [f64; 3] {
        [self.level, self.shelf, self.hz]
    }
}

impl Fields for Closed {
    fn fields(&self) -> Vec<(String, f64)> {
        let named = [
            ("level", self.level),
            ("shelf", self.shelf),
            ("hz", self.hz),
        ];
        named.map(|(name, value)| (name.into(), value)).to_vec()
    }
}

/// The open and the closed part of the recording of `organ`, in s.
fn spans(inputs: &Inputs, organ: &str) -> Result<[(f64, f64); 2]> {
    let rows = inputs.data(&format!("spans.{organ}"))?.rows()?;
    match &rows[..] {
        [open, closed] if open.len() == 2 && closed.len() == 2 => {
            Ok([(open[0], open[1]), (closed[0], closed[1])])
        }
        _ => Err(Error::new(format!("spans.{organ}: not two spans"))),
    }
}

/// The mean power in each band over the frames that lie within a span.
fn mean(frames: &Frames, (from, to): (f64, f64)) -> Result<Vec<f64>> {
    let per_second = f64::from(FRAMES);
    let (from, to) = (from * per_second, to * per_second);
    let within = frames.get(from.ceil() as usize..to.floor() as usize);
    let within = within
        .filter(|w| !w.is_empty())
        .ok_or_else(|| Error::new("a span outside its recording"))?;
    let sum = |band: usize| within.iter().map(|f| f[band]).sum::<f64>();
    Ok((0..BANDS.len())
        .map(|band| sum(band) / within.len() as f64)
        .collect())
}

/// How many dB the box takes in each band.
fn taken(frames: &Frames, [open, closed]: [(f64, f64); 2]) -> Result<Vec<f64>> {
    let (open, closed) = (mean(frames, open)?, mean(frames, closed)?);
    let db = |(open, closed): (&f64, &f64)| 10.0 * (open / closed).log10();
    Ok(open.iter().zip(&closed).map(db).collect())
}

fn organ(row: &Row) -> Result<&str> {
    let named = row.singer.as_deref();
    named.ok_or_else(|| Error::new(format!("{}: of no organ", row.path)))
}

/// `value` to `digits` after the point.
fn rounded(value: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    (value * scale).round() / scale
}

impl Recipe for SwellRecipe {
    const NAME: &'static str = "swell";
    const INSTRUMENT: Option<InstrumentKind> = Some(InstrumentKind::Organ);
    const CREDITS: &'static str = "crates/chiff-organ/CREDITS.md";
    const OUTPUT: &'static str = "crates/chiff-organ/data/swell.rs";
    type Measured = Frames;
    type Tuned = Closed;

    fn corpora(&self) -> Vec<&'static str> {
        vec!["palo-swell"]
    }

    fn measure(&self, file: &Path, _: &Row, _: &Corpus<'_>) -> Result<Option<Frames>> {
        let audio = Audio::read_wav(file)?;
        let size = (audio.rate / FRAMES) as usize;
        let padded = size.next_power_of_two();
        let bin = f64::from(audio.rate) / padded as f64;
        let frame = |at: usize| {
            let power = power_spectrum(&audio.samples, (at * size) as isize, size, padded);
            let octave = |middle: f64| {
                let (low, high) = (middle / 2f64.sqrt(), middle * 2f64.sqrt());
                let bins = (low / bin).ceil() as usize..(high / bin).ceil() as usize;
                power[bins].iter().sum()
            };
            BANDS.map(octave).to_vec()
        };
        Ok(Some((0..audio.samples.len() / size).map(frame).collect()))
    }

    fn fit(&self, data: &Selection<'_, Frames>, cx: &Context<'_>) -> Result<Fitted<Closed>> {
        let mut each = Vec::new();
        for item in data.items() {
            let name = organ(&item.row)?;
            let taken = taken(&item.value, spans(cx.inputs, name)?)?;
            each.push((name.to_owned(), taken));
        }
        if each.len() != 3 {
            return Err(Error::new("not three organs"));
        }
        let middle = |band: usize| {
            let mut values: Vec<f64> = each.iter().map(|(_, t)| t[band]).collect();
            values.sort_by(f64::total_cmp);
            values[1]
        };
        let medians: Vec<f64> = (0..BANDS.len()).map(middle).collect();
        let bounds = |name: &str| -> Result<(f64, f64)> {
            match cx.inputs.limit(name)?.numbers()?[..] {
                [low, high] => Ok((low, high)),
                _ => Err(Error::new(format!("limits.{name}: not two numbers"))),
            }
        };
        let hz = bounds("hz")?;
        let bounds = [
            bounds("level")?,
            bounds("shelf")?,
            (hz.0.log2(), hz.1.log2()),
        ];
        // Each octave counts as much; the pitch of the shelf in octaves.
        let fit = least_squares::fit(&[6.0, 6.0, 400f64.log2()], &bounds, |x| {
            let closed = [x[0], x[1], x[2].exp2()];
            let off = |(&hz, &db): (&f64, &f64)| tuning::takes(closed, hz, RATE) - db;
            BANDS.iter().zip(&medians).map(off).collect()
        });
        Ok(data.fitted(Closed {
            level: rounded(fit[0], 1),
            shelf: rounded(fit[1], 1),
            hz: rounded(fit[2].exp2(), -1),
            recorded: each,
        }))
    }

    fn shipped(&self) -> Closed {
        let [level, shelf, hz] = tuning::shipped(&chiff_organ::STOPS);
        Closed {
            level,
            shelf,
            hz,
            recorded: Vec::new(),
        }
    }

    fn emit(&self, closed: &Closed) -> String {
        let [level, shelf, hz] = closed.numbers();
        format!(
            "// Licence of these values: CC BY-SA 4.0 (LICENSE-CC-BY-SA-4.0).

use chiff::organ_data::SwellBox;

/// What a closed box takes: dB of all, dB more well above a pitch, its Hz.
pub(crate) const CLOSED: SwellBox = SwellBox::new({level:?}, {shelf:?}, {hz:?});
"
        )
    }

    fn report(&self, fit: &Fitted<Closed>, _: &Selection<'_, Frames>) -> Result<String> {
        let mut text = String::from("# What a closed swell box takes, in dB\n\n| box |");
        for hz in BANDS {
            let _ = write!(text, " {hz} Hz |");
        }
        text += "\n|---|";
        text += &"---|".repeat(BANDS.len());
        let mut line = |name: &str, values: Vec<f64>| {
            let _ = write!(text, "\n| {name} |");
            for value in values {
                let _ = write!(text, " {value:.1} |");
            }
        };
        for (name, taken) in &fit.value().recorded {
            line(name, taken.clone());
        }
        let closed = fit.value().numbers();
        line(
            "chiff",
            BANDS.map(|hz| tuning::takes(closed, hz, RATE)).to_vec(),
        );
        Ok(text + "\n")
    }
}

/// Writes into `to` for each organ `<organ>-recorded.wav`, its closed part, and
/// `<organ>-chiff.wav`, as long a piece of its open part through chiff's box:
/// the same pipes, for `chiff-tune compare --absolute`.
pub fn listen(ws: &Workspace, to: &Path) -> Result<String> {
    std::fs::create_dir_all(to).map_err(|e| Error::new(format!("{}: {e}", to.display())))?;
    let inputs = Inputs::load(&ws.root.join("tuning/swell/inputs.toml"))?;
    let closed = SwellRecipe.shipped().numbers();
    let manifest = ws.manifest("palo-swell")?;
    let mut written = Vec::new();
    for row in &manifest.rows {
        cache::verify(&ws.cache, &manifest, [row])?;
        let audio = Audio::read_wav(&ws.cache.file("palo-swell", row))?;
        let name = organ(row)?;
        let [open, shut] = spans(&inputs, name)?;
        let seconds = (open.1 - open.0).min(shut.1 - shut.0);
        let part = |from: f64| {
            let at = |s: f64| (s * f64::from(audio.rate)) as usize;
            audio.samples[at(from)..at(from + seconds)].to_vec()
        };
        let mut own = part(open.0);
        tuning::close(closed, audio.rate, &mut own);
        for (what, samples) in [("recorded", part(shut.0)), ("chiff", own)] {
            let path = to.join(format!("{name}-{what}.wav"));
            let samples: Vec<f32> = samples.iter().map(|&v| v as f32).collect();
            write_wav(&path, audio.rate, &samples)?;
            written.push(path.display().to_string());
        }
    }
    Ok(written.join("\n"))
}
