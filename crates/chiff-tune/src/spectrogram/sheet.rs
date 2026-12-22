//! Drawing: spectrogram and difference panels stacked on one picture,
//! all on the same axes and colour scales.

use super::axis::{FreqAxis, Scale, bark, note_name, time_ticks};
use super::bands::{Comparison, Reference, level_db, percentile};
use super::colours::Colours;
use super::image::{Image, Rgb, ramp, rgb};
use super::mode::Mode;
use crate::measure::audio::Audio;
use crate::measure::pitch::{SearchRange, Track};

const TEXT: Rgb = rgb(0x191919);
const MUTED: Rgb = rgb(0x666666);
const PAPER: Rgb = rgb(0xFFFFFF);
const NO_DATA: Rgb = rgb(0xBDBDBD);
/// Quieter (blue) through no difference (grey) to louder (red).
const DIFFERENCES: [Rgb; 5] = [
    rgb(0x0E3D7E),
    rgb(0x519CED),
    rgb(0xEFEFEF),
    rgb(0xEC4647),
    rgb(0x8A1C1D),
];

const SCALE: usize = 2;
const LINE: usize = 18;
const LEFT: usize = 64;
const RIGHT: usize = 130;
const TITLE: usize = 22;
const BELOW: usize = 28;
const GAP: usize = 14;

/// How a sheet looks.
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    /// The frequency axis; its height is each panel's.
    pub axis: FreqAxis,
    /// The plots' width in pixels.
    pub width: usize,
    /// A4 in Hz, for the note lines.
    pub a4: f64,
    /// The level scale runs from 0 dB down this many dB.
    pub range_db: f64,
    /// The difference scale runs from minus to plus this many dB.
    pub difference_db: f64,
    /// The level colour map.
    pub colours: Colours,
    /// The view: axis marks and shading.
    pub mode: Mode,
    /// Whether harmonics of the pitch are drawn as blocks of their level
    /// instead of the spectrogram.
    pub blocks: bool,
}

/// Where a panel marks harmonics.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum F0 {
    /// Of a fixed fundamental in Hz.
    Hz(f64),
    /// Of the pitch tracked in each input.
    Tracked,
}

/// Marks drawn over the spectrogram panels.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Overlay {
    /// Whose harmonics to mark, if any.
    pub f0: Option<F0>,
    /// How many harmonics to mark.
    pub harmonics: usize,
    /// Formant frequencies to mark, in Hz.
    pub formants: Vec<f64>,
}

/// The pitch of `audio` at each frame of a spectrogram every `hop_s`
/// seconds, `frames` long: chiff-tune's pitch track (60 to 1400 Hz) on
/// the audio halved towards 22.05 kHz.
pub fn tracked_pitch(audio: &Audio, hop_s: f64, frames: usize) -> Vec<Option<f64>> {
    let halved = audio.clone().halved_to(22_050);
    let hop = ((hop_s * f64::from(halved.rate)).round() as usize).max(1);
    let track = Track::of(
        &halved.samples,
        halved.rate,
        hop,
        &SearchRange::new(60.0, 1400.0),
    );
    (0..frames)
        .map(|f| {
            let at = f as f64 * hop_s * f64::from(halved.rate) - (Track::FRAME / 2) as f64;
            let i = (at / hop as f64).round();
            if i < 0.0 {
                return None;
            }
            track.hz.get(i as usize).copied().flatten()
        })
        .collect()
}

/// The comparison `c` drawn: a spectrogram panel per input, then, with
/// `differences`, a panel per input after the first of its levels minus
/// the first's per band; under them the notes on how they were aligned
/// and analysed. `pitch` holds each input's tracked pitch per frame,
/// where `overlay` asks for it.
pub fn draw(
    c: &Comparison,
    style: &Style,
    overlay: &Overlay,
    pitch: &[Vec<Option<f64>>],
    differences: bool,
    about: &[String],
) -> Image {
    let panels = c.labels.len() + if differences { c.labels.len() - 1 } else { 0 };
    let width = LEFT + style.width + RIGHT;
    let notes: Vec<String> = about
        .iter()
        .flat_map(|n| wrap(n, (width - 2 * GAP) / (6 * SCALE)))
        .collect();
    let panel = TITLE + style.axis.height + BELOW;
    let height = GAP + panels * (panel + GAP) + notes.len() * LINE + GAP;
    let mut image = Image::new(width, height, PAPER);
    let harmonics: Vec<Option<Harmonics>> = (0..c.labels.len())
        .map(|i| {
            let frames = c.spectra[i].frames.len();
            let f0 = block_pitch(style, overlay, pitch.get(i), frames)?;
            let top = style.axis.hi_hz;
            let powers = (0..frames)
                .map(|f| {
                    f0.get(f)
                        .copied()
                        .flatten()
                        .map_or_else(Vec::new, |f0| c.spectra[i].harmonics(f, f0, top))
                })
                .collect();
            Some(Harmonics { f0, powers })
        })
        .collect();
    let shared = harmonics
        .iter()
        .flatten()
        .map(|h| percentile(h.all().collect(), 99.7))
        .fold(0.0, f64::max);
    let mut top = GAP;
    for (i, label) in c.labels.iter().enumerate() {
        let unit = match (c.reference, &harmonics[i]) {
            (Reference::FullScale, _) => "dB re full scale",
            (Reference::Shared, _) => "dB re the sheet's 99.7th percentile",
            (Reference::Own, Some(_)) => "dB re its loudest harmonic",
            (Reference::Own, None) => "dB re its peak",
        };
        let title = format!("{label} ({unit})");
        frame(&mut image, style, top, &title, c.alignment.seconds);
        match &harmonics[i] {
            Some(h) => {
                let zero = match c.reference {
                    Reference::Own => h.all().fold(0.0, f64::max),
                    Reference::Shared => shared,
                    Reference::FullScale => 0.5,
                };
                blocks(&mut image, style, top + TITLE, c, i, h, zero);
            }
            None => spectrogram(&mut image, style, top + TITLE, c, i),
        }
        let marked = Overlay {
            f0: if harmonics[i].is_some() {
                None
            } else {
                overlay.f0
            },
            ..overlay.clone()
        };
        marks(&mut image, style, top + TITLE, c, &marked, pitch.get(i));
        legend(
            &mut image,
            style,
            top + TITLE,
            (-style.range_db, 0.0),
            9.0,
            &|v| style.colours.level(1.0 + v / style.range_db),
        );
        top += panel + GAP;
    }
    if differences {
        let band = c.kind.name();
        for i in 1..c.labels.len() {
            let title = format!(
                "{} minus {}, dB per {band} band{}",
                c.labels[i],
                c.labels[0],
                match c.reference {
                    Reference::Own | Reference::Shared => ", each re its overall level",
                    Reference::FullScale => "",
                }
            );
            frame(&mut image, style, top, &title, c.alignment.seconds);
            difference(&mut image, style, top + TITLE, c, i);
            let d = style.difference_db;
            legend(&mut image, style, top + TITLE, (-d, d), 5.0, &|v| {
                ramp(&DIFFERENCES, 0.5 + 0.5 * v / d)
            });
            top += panel + GAP;
        }
    }
    for (n, line) in notes.iter().enumerate() {
        image.text(GAP as isize, (top + n * LINE) as isize, line, SCALE, MUTED);
    }
    image
}

/// A round step (1, 2 or 5 times a power of ten) dividing `lo` to
/// `hi` into at most `most` parts, and its multiples within, highest
/// first.
fn scale_ticks(lo: f64, hi: f64, most: f64) -> (f64, Vec<f64>) {
    let least = (hi - lo) / most;
    let power = 10f64.powf(least.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .iter()
        .map(|m| m * power)
        .find(|s| *s >= least * (1.0 - 1e-9))
        .unwrap_or(10.0 * power);
    let first = (lo / step - 1e-9).ceil() as i64;
    let last = (hi / step + 1e-9).floor() as i64;
    let ticks = (first..=last)
        .rev()
        .map(|k| k as f64 * step + 0.0)
        .collect();
    (step, ticks)
}

/// `tick` with as many decimals as `step` needs, a plus sign where
/// `signed` and above 0.
fn tick_label(tick: f64, step: f64, signed: bool) -> String {
    let decimals = (-step.log10() - 1e-9).ceil().max(0.0) as usize;
    let sign = if signed && tick > 0.0 { "+" } else { "" };
    format!("{sign}{tick:.decimals$}")
}

/// Words of `text` in lines of at most `width` characters.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = lines.last_mut().expect("a line");
        if !line.is_empty() && line.len() + 1 + word.len() > width {
            lines.push(word.to_string());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

/// The title, the frequency axis with its note lines, the time axis and
/// the border of a panel whose title is at `top`.
fn frame(image: &mut Image, style: &Style, top: usize, title: &str, seconds: f64) {
    let (x0, y0) = (LEFT as isize, (top + TITLE) as isize);
    let (w, h) = (style.width as isize, style.axis.height as isize);
    image.text(x0, top as isize, title, SCALE, TEXT);
    for x in [x0 - 1, x0 + w] {
        image.fill(x, y0 - 1, 1, style.axis.height + 2, MUTED);
    }
    for y in [y0 - 1, y0 + h] {
        image.fill(x0 - 1, y, style.width + 2, 1, MUTED);
    }
    match style.mode {
        Mode::Pitch => note_axis(image, style, y0),
        Mode::Vowel | Mode::Modes => tick_axis(image, style, y0),
    }
    let (_, ticks) = time_ticks(seconds, 10);
    let label = |t: f64| format!("{}", (t * 1000.0).round() / 1000.0);
    for &t in &ticks {
        let x = x0 + (t / seconds * style.width as f64).round() as isize;
        image.fill(x, y0 + h, 1, 5, MUTED);
        let label = label(t);
        let half = Image::text_width(&label, SCALE) as isize / 2;
        image.text(x - half, y0 + h + 8, &label, SCALE, TEXT);
    }
    let last = ticks
        .last()
        .map_or(0, |t| Image::text_width(&label(*t), SCALE));
    image.text(x0 + w + 8 + last as isize / 2, y0 + h + 8, "s", SCALE, TEXT);
}

/// A label right of the plot at `hz`.
fn right_label(image: &mut Image, style: &Style, y0: isize, hz: f64, label: &str) {
    let x = (LEFT + style.width) as isize;
    let y = y0 + style.axis.y(hz).round() as isize;
    image.fill(x, y, 5, 1, MUTED);
    image.text(x + 8, y - 7, label, SCALE, MUTED);
}

/// Notes left of the plot (named at every C), round frequencies right.
fn note_axis(image: &mut Image, style: &Style, y0: isize) {
    let x0 = LEFT as isize;
    for (midi, hz) in style.axis.notes(style.a4) {
        let y = y0 + style.axis.y(hz).round() as isize;
        let c = midi.rem_euclid(12) == 0;
        image.fill(
            x0 - if c { 8 } else { 3 },
            y,
            if c { 8 } else { 3 },
            1,
            MUTED,
        );
        if c {
            let name = note_name(midi);
            let left = x0 - 10 - Image::text_width(&name, SCALE) as isize;
            image.text(left, y - 7, &name, SCALE, TEXT);
        }
    }
    for hz in [50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0] {
        if hz < style.axis.lo_hz || hz > style.axis.hi_hz {
            continue;
        }
        let label = if hz >= 1000.0 {
            format!("{}k", hz / 1000.0)
        } else {
            format!("{hz}")
        };
        right_label(image, style, y0, hz, &label);
    }
}

/// The mode's ticks in kHz left of the plot; right of it every 5 Bark
/// on a Bark scale, else the shaded bands' edges.
fn tick_axis(image: &mut Image, style: &Style, y0: isize) {
    let x0 = LEFT as isize;
    for &hz in style.mode.ticks() {
        let y = y0 + style.axis.y(hz).round() as isize;
        image.fill(x0 - 8, y, 8, 1, MUTED);
        let name = format!("{}k", hz / 1000.0);
        let left = x0 - 10 - Image::text_width(&name, SCALE) as isize;
        image.text(left, y - 7, &name, SCALE, TEXT);
    }
    if style.axis.scale != Scale::Bark {
        for &(lo, hi) in style.mode.shaded() {
            for hz in [lo, hi] {
                right_label(image, style, y0, hz, &format!("{}k", hz / 1000.0));
            }
        }
        return;
    }
    let (lo, hi) = (bark(style.axis.lo_hz), bark(style.axis.hi_hz));
    for z in (0..).map(|k| f64::from(5 * k)).take_while(|z| *z <= hi) {
        if z >= lo {
            let hz = style.axis.scale.unwarp(z);
            right_label(image, style, y0, hz, &format!("{z}"));
        }
    }
}

/// The frame shown in column `x`.
fn frame_at(c: &Comparison, style: &Style, input: usize, x: usize) -> usize {
    let s = &c.spectra[input];
    let t = (x as f64 + 0.5) / style.width as f64 * c.alignment.seconds;
    ((t / s.hop_s).round() as usize).min(s.frames.len().saturating_sub(1))
}

fn spectrogram(image: &mut Image, style: &Style, y0: usize, c: &Comparison, input: usize) {
    let s = &c.spectra[input];
    if s.frames.is_empty() {
        return;
    }
    for x in 0..style.width {
        let f = frame_at(c, style, input, x);
        for r in 0..style.axis.height {
            let (lo, hi) = (style.axis.hz(r as f64 + 1.0), style.axis.hz(r as f64));
            let colour = s.pixel(f, lo, hi).map_or(NO_DATA, |p| {
                let level = level_db(p, c.zero[input], style.range_db);
                style.colours.level(1.0 + level / style.range_db)
            });
            image.set((LEFT + x) as isize, (y0 + r) as isize, colour);
        }
    }
    shade(image, style, y0);
    grid(image, style, y0);
}

/// Faint lines across the plot at every C, or at the mode's ticks.
fn grid(image: &mut Image, style: &Style, y0: usize) {
    let lines: Vec<f64> = match style.mode {
        Mode::Pitch => style
            .axis
            .notes(style.a4)
            .into_iter()
            .filter(|(midi, _)| midi.rem_euclid(12) == 0)
            .map(|(_, hz)| hz)
            .collect(),
        Mode::Vowel | Mode::Modes => style.mode.ticks().to_vec(),
    };
    for hz in lines {
        let y = (y0 as f64 + style.axis.y(hz).round()) as isize;
        for x in 0..style.width {
            image.blend((LEFT + x) as isize, y, MUTED, 0.35);
        }
    }
}

/// The mode's bands shaded lightly across the plot.
fn shade(image: &mut Image, style: &Style, y0: usize) {
    for &(lo, hi) in style.mode.shaded() {
        for r in 0..style.axis.height {
            let hz = style.axis.hz(r as f64 + 0.5);
            if lo <= hz && hz < hi {
                for x in 0..style.width {
                    image.blend((LEFT + x) as isize, (y0 + r) as isize, PAPER, 0.13);
                }
            }
        }
    }
}

/// Each frame's pitch where harmonics are drawn as blocks: the style
/// asks for them and `overlay` names a pitch.
fn block_pitch(
    style: &Style,
    overlay: &Overlay,
    tracked: Option<&Vec<Option<f64>>>,
    frames: usize,
) -> Option<Vec<Option<f64>>> {
    if !style.blocks {
        return None;
    }
    match overlay.f0? {
        F0::Hz(hz) => Some(vec![Some(hz); frames]),
        F0::Tracked => tracked.cloned(),
    }
}

/// An input's pitch per frame and the power of each harmonic of it.
struct Harmonics {
    f0: Vec<Option<f64>>,
    powers: Vec<Vec<Option<f64>>>,
}

impl Harmonics {
    fn all(&self) -> impl Iterator<Item = f64> + '_ {
        self.powers.iter().flatten().flatten().copied()
    }
}

/// The level of each harmonic as a block from (k - 0.5) to (k + 0.5)
/// f0, 0 dB at the power `zero`; grey where there is no pitch or below
/// half of it.
fn blocks(
    image: &mut Image,
    style: &Style,
    y0: usize,
    c: &Comparison,
    input: usize,
    h: &Harmonics,
    zero: f64,
) {
    if c.spectra[input].frames.is_empty() {
        return;
    }
    for x in 0..style.width {
        let f = frame_at(c, style, input, x);
        let pitch = h.f0.get(f).copied().flatten();
        for r in 0..style.axis.height {
            let power = pitch.and_then(|f0| {
                let k = (style.axis.hz(r as f64 + 0.5) / f0 + 0.5).floor() as usize;
                h.powers[f].get(k.checked_sub(1)?).copied().flatten()
            });
            let colour = power.map_or(NO_DATA, |p| {
                let level = level_db(p, zero, style.range_db);
                style.colours.level(1.0 + level / style.range_db)
            });
            image.set((LEFT + x) as isize, (y0 + r) as isize, colour);
        }
    }
    shade(image, style, y0);
    grid(image, style, y0);
}

fn marks(
    image: &mut Image,
    style: &Style,
    y0: usize,
    c: &Comparison,
    overlay: &Overlay,
    pitch: Option<&Vec<Option<f64>>>,
) {
    let (x0, y0) = (LEFT as isize, y0 as isize);
    let row = |hz: f64| style.axis.row(hz).map(|r| y0 + r as isize);
    let (harmonics, formants) = (style.colours.harmonics(), style.colours.formants());
    match overlay.f0 {
        Some(F0::Hz(f0)) => {
            for n in 1..=overlay.harmonics {
                if let Some(y) = row(n as f64 * f0) {
                    for x in (0..style.width as isize).filter(|x| x % 10 < 6) {
                        image.set(x0 + x, y, harmonics);
                    }
                }
            }
        }
        Some(F0::Tracked) => {
            for x in 0..style.width {
                let f = frame_at(c, style, 0, x);
                let Some(Some(f0)) = pitch.and_then(|p| p.get(f)) else {
                    continue;
                };
                if style.mode != Mode::Pitch && x % 4 >= 2 {
                    continue;
                }
                for n in 1..=overlay.harmonics {
                    if let Some(y) = row(n as f64 * f0) {
                        image.fill(x0 + x as isize, y - 1, 1, 2, harmonics);
                    }
                }
            }
        }
        None => {}
    }
    for (n, &hz) in overlay.formants.iter().enumerate() {
        if let Some(y) = row(hz) {
            for x in (0..style.width as isize).filter(|x| x % 8 < 4) {
                image.fill(x0 + x, y, 1, 2, formants);
            }
            let label = format!("F{} {hz:.0}", n + 1);
            let left = x0 + style.width as isize - 4 - Image::text_width(&label, SCALE) as isize;
            let w = Image::text_width(&label, SCALE);
            let top = (y - 15).max(y0 + 2);
            for dy in -2..14 {
                for dx in -2..w as isize + 2 {
                    image.blend(left + dx, top + dy, style.colours.backdrop(), 0.7);
                }
            }
            image.text(left, top, &label, SCALE, formants);
        }
    }
}

fn difference(image: &mut Image, style: &Style, y0: usize, c: &Comparison, input: usize) {
    let differences = c.difference(input);
    if differences.is_empty() {
        return;
    }
    let band_of: Vec<Option<usize>> = (0..style.axis.height)
        .map(|r| {
            let hz = style.axis.hz(r as f64 + 0.5);
            c.bands.iter().position(|b| b.lo <= hz && hz < b.hi)
        })
        .collect();
    let d = style.difference_db;
    for x in 0..style.width {
        let f = frame_at(c, style, input, x);
        for (r, band) in band_of.iter().enumerate() {
            let colour = band
                .and_then(|b| differences[f][b])
                .map_or(NO_DATA, |v| ramp(&DIFFERENCES, 0.5 + 0.5 * v / d));
            image.set((LEFT + x) as isize, (y0 + r) as isize, colour);
        }
    }
    for b in &c.bands {
        if let Some(r) = style.axis.row(b.lo) {
            for x in 0..style.width {
                image.blend((LEFT + x) as isize, (y0 + r) as isize, PAPER, 0.5);
            }
        }
    }
    grid(image, style, y0);
}

/// A colour bar right of a panel from `lo` to `hi`, the highest on
/// top, with round ticks dividing it into at most `most` parts.
fn legend(
    image: &mut Image,
    style: &Style,
    y0: usize,
    (lo, hi): (f64, f64),
    most: f64,
    colour: &dyn Fn(f64) -> Rgb,
) {
    let x0 = (LEFT + style.width + 56) as isize;
    let h = style.axis.height;
    let (step, ticks) = scale_ticks(lo, hi, most);
    for r in 0..h {
        let v = hi - (hi - lo) * (r as f64 + 0.5) / h as f64;
        image.fill(x0, (y0 + r) as isize, 14, 1, colour(v));
    }
    for &t in &ticks {
        let y = y0 as isize + ((hi - t) / (hi - lo) * (h - 1) as f64).round() as isize;
        image.fill(x0 + 14, y, 4, 1, MUTED);
        let label = tick_label(t, step, lo < 0.0 && hi > 0.0);
        image.text(
            x0 + 20,
            (y - 7).min((y0 + h) as isize - 14).max(y0 as isize),
            &label,
            SCALE,
            TEXT,
        );
    }
    image.text(x0, y0 as isize - 18, "dB", SCALE, TEXT);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spectrogram::analysis::Analysis;
    use crate::spectrogram::bands::Bands;

    fn style(height: usize, range_db: f64) -> Style {
        Style {
            axis: FreqAxis {
                scale: Scale::Log,
                lo_hz: 50.0,
                hi_hz: 12_000.0,
                height,
            },
            width: 200,
            a4: 440.0,
            range_db,
            difference_db: 20.0,
            colours: Colours::Blue,
            mode: Mode::Pitch,
            blocks: false,
        }
    }

    fn comparison() -> Comparison {
        let samples: Vec<f64> = (0..4410).map(|i| 0.5 * (i as f64 * 0.1).sin()).collect();
        let inputs = ["a", "b"].map(|l| {
            (
                l.to_string(),
                Audio {
                    samples: samples.clone(),
                    rate: 44_100,
                },
            )
        });
        Comparison::of(
            &inputs,
            &Analysis::default(),
            Reference::Own,
            90.0,
            Bands::Third,
            (50.0, 12_000.0),
        )
    }

    #[test]
    fn small_panels_and_high_formants_stay_in_their_frame() {
        let c = comparison();
        for height in [1, 13] {
            draw(
                &c,
                &style(height, 90.0),
                &Overlay::default(),
                &[],
                true,
                &[],
            );
        }
        let overlay = Overlay {
            formants: vec![11_900.0],
            ..Overlay::default()
        };
        let image = draw(&c, &style(400, 90.0), &overlay, &[], false, &[]);
        for y in 0..GAP + TITLE {
            for x in 0..image.width {
                assert_ne!(image.get(x, y), Colours::Blue.formants(), "({x}, {y})");
            }
        }
    }

    #[test]
    fn the_vowel_view_draws_each_harmonic_as_a_block() {
        let c = comparison();
        let hz = 0.1 * 44_100.0 / std::f64::consts::TAU;
        let vowel = |height: usize| Style {
            axis: Mode::Vowel.axis(height),
            mode: Mode::Vowel,
            blocks: true,
            ..style(height, 65.0)
        };
        let overlay = Overlay {
            f0: Some(F0::Hz(hz)),
            ..Overlay::default()
        };
        for height in [1, 13] {
            draw(&c, &vowel(height), &overlay, &[], true, &[]);
        }
        let style = vowel(400);
        let image = draw(&c, &style, &overlay, &[], false, &[]);
        let at = |hz: f64| image.get(LEFT + 100, GAP + TITLE + style.axis.row(hz).unwrap());
        assert_eq!(at(1.4 * hz), Colours::Blue.level(1.0));
        assert_eq!(at(0.6 * hz), Colours::Blue.level(1.0));
        assert_eq!(at(0.4 * hz), NO_DATA);
        assert_ne!(at(2.0 * hz), Colours::Blue.level(1.0));
    }

    #[test]
    fn legends_span_their_whole_scale() {
        let image = draw(
            &comparison(),
            &style(400, 49.0),
            &Overlay::default(),
            &[],
            false,
            &[],
        );
        let bottom = GAP + TITLE + 399;
        let v = -49.0 * 399.5 / 400.0;
        assert_eq!(
            image.get(LEFT + 200 + 56, bottom),
            Colours::Blue.level(1.0 + v / 49.0)
        );
        let labels = |lo: f64, hi: f64, most: f64| {
            let (step, ticks) = scale_ticks(lo, hi, most);
            let signed = lo < 0.0 && hi > 0.0;
            let labels: Vec<String> = ticks.iter().map(|&t| tick_label(t, step, signed)).collect();
            labels.join(" ")
        };
        assert_eq!(
            labels(-90.0, 0.0, 9.0),
            "0 -10 -20 -30 -40 -50 -60 -70 -80 -90"
        );
        assert_eq!(labels(-49.0, 0.0, 9.0), "0 -10 -20 -30 -40");
        assert_eq!(labels(-3.0, 0.0, 9.0), "0.0 -0.5 -1.0 -1.5 -2.0 -2.5 -3.0");
        assert_eq!(labels(-300.0, 0.0, 9.0), "0 -50 -100 -150 -200 -250 -300");
        assert_eq!(labels(-20.0, 20.0, 5.0), "+20 +10 0 -10 -20");
        assert_eq!(labels(-5.0, 5.0, 5.0), "+4 +2 0 -2 -4");
        assert_eq!(labels(-0.4, 0.4, 5.0), "+0.4 +0.2 0.0 -0.2 -0.4");
    }
}
