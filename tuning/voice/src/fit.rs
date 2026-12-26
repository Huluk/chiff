//! A voice's formants, pulse and tilt fitted to a group of singers at once:
//! F1 and F2 of each vowel, how long the folds open and close, and how the
//! harmonics fall off. No singer is fitted alone.

use crate::Sung;
use chiff::tuning::voice::{gain, pulse};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

/// The vowels, in the order of the formants.
pub const VOWELS: [char; 5] = ['a', 'e', 'i', 'o', 'u'];

/// Harmonics are compared up to here in Hz.
const TOP: f64 = 6500.0;

/// Quieter than this, in dB against a note's loudest, a harmonic counts as
/// this loud.
const FLOOR: f64 = -70.0;

/// F1 stays so many times above the note.
const F1_ABOVE: f64 = 1.1;

/// How many notes of a singer count, spread over their takes.
const PER_SINGER: usize = 120;

/// A note, as the fit needs it.
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    /// Its vowel's place in [`VOWELS`].
    pub vowel: usize,
    pub f0: f64,
    /// In dB against the loudest.
    pub harmonics: Vec<Option<f64>>,
}

/// The takes of one singer, each its notes on one vowel.
pub type Takes = Vec<Vec<Heard>>;

/// A take's notes, where it is on one vowel.
pub fn take(vowel: Option<char>, notes: &[Sung]) -> Option<Vec<Heard>> {
    let vowel = VOWELS.iter().position(|v| Some(*v) == vowel)?;
    let notes = notes.iter().map(|Sung { note, .. }| Heard {
        vowel,
        f0: note.f0,
        harmonics: note.harmonics.clone(),
    });
    Some(notes.collect()).filter(|notes: &Vec<Heard>| !notes.is_empty())
}

/// What of a voice the fit starts from and what of it stays.
#[derive(Debug, Clone)]
pub struct Start {
    /// F1 to F4 of each vowel.
    pub formants: [[f64; 4]; 5],
    pub bandwidths: [f64; 4],
    /// The formants above, Hz and bandwidth.
    pub higher: [(f64, f64); 3],
    pub opening: f64,
    pub closing: f64,
}

/// The voice of eleven men in VocalSet that Tontreffer started from. On
/// Tontreffer's measurements [`crate::first`] gives it back to its 10 Hz.
pub const MEN: Start = Start {
    formants: [
        [700.0, 1150.0, 2710.0, 3430.0],
        [410.0, 1940.0, 2660.0, 3430.0],
        [280.0, 2050.0, 2830.0, 3460.0],
        [430.0, 850.0, 2590.0, 3210.0],
        [300.0, 800.0, 2370.0, 3040.0],
    ],
    bandwidths: [80.0, 220.0, 130.0, 230.0],
    higher: [(4720.0, 230.0), (4900.0, 600.0), (6200.0, 800.0)],
    opening: 0.56,
    closing: 0.2,
};

/// The same of nine women, started from formants 15 to 20 % above the men's.
pub const WOMEN: Start = Start {
    formants: [
        [840.0, 1220.0, 3100.0, 3930.0],
        [440.0, 2030.0, 2970.0, 3950.0],
        [310.0, 2430.0, 3180.0, 4090.0],
        [480.0, 950.0, 3090.0, 3820.0],
        [350.0, 900.0, 2810.0, 3750.0],
    ],
    bandwidths: [85.0, 220.0, 260.0, 240.0],
    higher: [(4820.0, 440.0), (5600.0, 700.0), (7000.0, 900.0)],
    opening: 0.62,
    closing: 0.28,
};

/// F1 and F2 of each vowel, then opening and closing.
type Free = [f64; 12];

/// A voice fitted.
#[derive(Debug, Clone, PartialEq)]
pub struct Voice {
    /// F1 and F2 of each vowel in Hz.
    pub formants: [[f64; 2]; 5],
    pub opening: f64,
    pub closing: f64,
}

/// `start` fitted to all of `singers`' notes that [`trained`] gives, F1 and F2
/// held towards where they start and at most `limit` of it away.
pub fn fitted(start: &Start, singers: &[Takes], limit: f64) -> Voice {
    let notes = trained(singers);
    let model = Model::new(start);
    let from: Free = std::array::from_fn(|i| match i {
        10 => start.opening,
        11 => start.closing,
        _ => start.formants[i / 2][i % 2],
    });
    let cost = |x: &Free| {
        if !within(x, &from, start, limit) {
            return f64::INFINITY;
        }
        let away = (0..10).map(|i| ((x[i] / from[i]).ln() / limit).powi(2));
        let away = away.sum::<f64>() / notes.len() as f64 * 50.0;
        (model.error(x, 0.0, &notes).powi(2) + away).sqrt()
    };
    let mut x = from;
    let mut least = cost(&x);
    for step in [0.08, 0.04, 0.02, 0.01, 0.005] {
        loop {
            let before = least;
            for i in 0..x.len() {
                for step in [step, -step] {
                    let mut y = x;
                    y[i] = if i < 10 {
                        y[i] * (1.0 + step)
                    } else {
                        y[i] + step
                    };
                    let there = cost(&y);
                    if there < least - 1e-4 {
                        (x, least) = (y, there);
                    }
                }
            }
            if least == before {
                break;
            }
        }
    }
    Voice {
        formants: std::array::from_fn(|v| [x[2 * v], x[2 * v + 1]]),
        opening: x[10],
        closing: x[11],
    }
}

/// Of `tilts`, in dB per octave of harmonic number, the one at which `voice`
/// lies closest to the notes, and its error in dB.
pub fn tilt(start: &Start, voice: &Voice, singers: &[Takes], tilts: &[f64]) -> (f64, f64) {
    let notes = trained(singers);
    let model = Model::new(start);
    let x = free(voice);
    let errors = tilts.iter().map(|&t| (t, model.error(&x, t, &notes)));
    errors
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((0.0, f64::NAN))
}

/// How far `voice` with `tilt` lies from `notes`, in dB by harmonic.
pub fn error(start: &Start, voice: &Voice, tilt: f64, notes: &[&Heard]) -> f64 {
    Model::new(start).error(&free(voice), tilt, notes)
}

/// The notes of the takes held back of `singers`.
pub fn held(singers: &[Takes]) -> Vec<&Heard> {
    singers.iter().flat_map(|takes| split(takes).1).collect()
}

/// How a singer differs from `voice` on their `notes`: the factor on every
/// formant, a further one on F2, the share their folds close in and the tilt
/// on top of `tilt`. For the spread of a group only.
pub fn apart(start: &Start, voice: &Voice, tilt: f64, notes: &[&Heard]) -> [f64; 4] {
    let most = [(0.75, 1.3), (0.75, 1.35), (0.04, 0.45), (-12.0, 12.0)];
    let cost = |x: &[f64; 4]| {
        let inside = x.iter().zip(most).all(|(x, (a, b))| *x > a && *x < b);
        if !inside || voice.opening + x[2] >= 0.95 {
            return f64::INFINITY;
        }
        let mut start = start.clone();
        start
            .formants
            .iter_mut()
            .flatten()
            .for_each(|hz| *hz *= x[0]);
        start
            .higher
            .iter_mut()
            .for_each(|formant| formant.0 *= x[0]);
        let formants = voice.formants.map(|[f1, f2]| [x[0] * f1, x[0] * x[1] * f2]);
        let own = Voice {
            formants,
            opening: voice.opening,
            closing: x[2],
        };
        error(&start, &own, tilt + x[3], notes)
    };
    let mut x = [1.0, 1.0, voice.closing, 0.0];
    let mut least = cost(&x);
    for scale in [4.0, 2.0, 1.0, 0.5, 0.25, 0.125, 0.0625, 0.03125] {
        loop {
            let before = least;
            for (i, step) in [0.03, 0.03, 0.03, 0.5].into_iter().enumerate() {
                for step in [scale * step, -scale * step] {
                    let mut y = x;
                    y[i] += step;
                    let there = cost(&y);
                    if there < least - 1e-4 {
                        (x, least) = (y, there);
                    }
                }
            }
            if least == before {
                break;
            }
        }
    }
    x
}

fn free(voice: &Voice) -> Free {
    std::array::from_fn(|i| match i {
        10 => voice.opening,
        11 => voice.closing,
        _ => voice.formants[i / 2][i % 2],
    })
}

fn within(x: &Free, from: &Free, start: &Start, limit: f64) -> bool {
    let formants = (0..10).all(|i| (x[i] / from[i] - 1.0).abs() <= limit);
    let pulse = (10..12).all(|i| (x[i] - from[i]).abs() <= 0.1);
    let rising = (0..5).all(|v| x[2 * v] < x[2 * v + 1] && x[2 * v + 1] < start.formants[v][2]);
    formants && pulse && rising && x[10] > 0.2 && x[11] > 0.04 && x[10] + x[11] < 0.95
}

/// The notes a voice is fitted to: up to [`PER_SINGER`] of each singer, from
/// the takes not held back.
pub fn trained(singers: &[Takes]) -> Vec<&Heard> {
    let mut notes = Vec::new();
    for takes in singers {
        let own = split(takes).0;
        let step = (own.len() as f64 / PER_SINGER as f64).max(1.0);
        let count = own.len().min(PER_SINGER);
        notes.extend((0..count).map(|i| own[(i as f64 * step) as usize]));
    }
    notes
}

/// A singer's notes to fit and those held back: every fifth take by vowel
/// and pitch, the middle one of fewer than five.
fn split(takes: &Takes) -> (Vec<&Heard>, Vec<&Heard>) {
    let pitch = |take: &Vec<Heard>| {
        let mut hz: Vec<f64> = take.iter().map(|n| n.f0).collect();
        hz.sort_by(f64::total_cmp);
        hz[hz.len() / 2]
    };
    let mut order: Vec<usize> = (0..takes.len()).collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (&takes[a], &takes[b]);
        let vowels = a[0].vowel.cmp(&b[0].vowel);
        vowels.then(pitch(a).total_cmp(&pitch(b)))
    });
    let held = |place: usize| match takes.len() {
        0..5 => place == takes.len() / 2,
        _ => place % 5 == 2,
    };
    let held: Vec<usize> = (0..order.len())
        .filter(|&p| held(p))
        .map(|p| order[p])
        .collect();
    let (mut fit, mut back) = (Vec::new(), Vec::new());
    for (i, take) in takes.iter().enumerate() {
        if held.contains(&i) {
            back.extend(take);
        } else {
            fit.extend(take);
        }
    }
    (fit, back)
}

/// The levels of a voice's harmonics, without rendering it.
struct Model<'a> {
    start: &'a Start,
    /// Levels in dB of the pulse's harmonics by its opening and closing in
    /// thousandths.
    pulses: RefCell<HashMap<(i64, i64), Vec<f64>>>,
}

impl<'a> Model<'a> {
    fn new(start: &'a Start) -> Model<'a> {
        Model {
            start,
            pulses: RefCell::new(HashMap::new()),
        }
    }

    /// The error in dB over `notes`.
    fn error(&self, x: &Free, tilt: f64, notes: &[&Heard]) -> f64 {
        let key = [x[10], x[11]].map(|share| (share * 1e3).round() as i64);
        let mut pulses = self.pulses.borrow_mut();
        let pulse = pulses.entry((key[0], key[1])).or_insert_with(|| {
            let amplitudes = pulse(120, key[0] as f64 / 1e3, key[1] as f64 / 1e3);
            let levels = amplitudes.iter().map(|a| 20.0 * (a + 1e-12).log10());
            levels.collect()
        });
        let (mut sum, mut weight) = (0.0, 0.0);
        for note in notes {
            let sung = self.sung(x, tilt, note, pulse);
            let heard: Vec<(f64, f64, f64)> = sung
                .iter()
                .zip(&note.harmonics)
                .zip(1..)
                .filter_map(|((sung, level), n)| {
                    let hz = f64::from(n) * note.f0;
                    Some((hz, level.as_ref()?.max(FLOOR), sung.max(FLOOR)))
                })
                .collect();
            let apart = heard.iter().map(|(_, level, sung)| level - sung);
            let louder = apart.sum::<f64>() / heard.len() as f64;
            for (w, (_, level, sung)) in weights(&heard).iter().zip(&heard) {
                sum += w * (level - sung - louder).powi(2);
                weight += w;
            }
        }
        (sum / weight).sqrt()
    }

    /// The levels in dB of `note`'s harmonics as the voice sings them,
    /// against the loudest.
    fn sung(&self, x: &Free, tilt: f64, note: &Heard, pulse: &[f64]) -> Vec<f64> {
        let v = note.vowel;
        let hz = [
            x[2 * v].max(F1_ABOVE * note.f0),
            x[2 * v + 1],
            self.start.formants[v][2],
            self.start.formants[v][3],
        ];
        let mut formants: Vec<(f64, f64)> = hz.into_iter().zip(self.start.bandwidths).collect();
        formants.extend(self.start.higher);
        let count = (TOP / note.f0) as usize;
        let levels = pulse.iter().take(count).zip(1..).map(|(pulse, n)| {
            let n = f64::from(n);
            pulse - tilt * n.log2() + 20.0 * gain(n * note.f0, &formants).log10()
        });
        let levels: Vec<f64> = levels.collect();
        let loudest = levels.iter().copied().fold(f64::MIN, f64::max);
        levels.iter().map(|l| l - loudest).collect()
    }
}

/// How much each of a note's harmonics, Hz and level first, counts: quiet
/// ones less, and each third of an octave as much as any other.
fn weights(heard: &[(f64, f64, f64)]) -> Vec<f64> {
    let band = |hz: f64| (3.0 * (hz / 100.0).log2()).floor() as i64;
    let mut count: BTreeMap<i64, f64> = BTreeMap::new();
    for (hz, ..) in heard {
        *count.entry(band(*hz)).or_default() += 1.0;
    }
    let weight = |&(hz, level, _): &(f64, f64, f64)| {
        ((level + 70.0) / 40.0).clamp(0.25, 1.0) / count[&band(hz)]
    };
    heard.iter().map(weight).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Takes on each vowel at two pitches as `voice` would sing them.
    fn sung(start: &Start, voice: &Voice, tilt: f64) -> Takes {
        let model = Model::new(start);
        let pulse = pulse(120, voice.opening, voice.closing);
        let pulse: Vec<f64> = pulse.iter().map(|a| 20.0 * (a + 1e-12).log10()).collect();
        let take = |(vowel, low): (usize, f64)| {
            let notes = [1.0, 1.12, 1.26, 1.5].map(|step| {
                let mut note = Heard {
                    vowel,
                    f0: low * step,
                    harmonics: Vec::new(),
                };
                let levels = model.sung(&free(voice), tilt, &note, &pulse);
                note.harmonics = levels.into_iter().map(Some).collect();
                note
            });
            notes.to_vec()
        };
        let vowels = (0..5).flat_map(|vowel| [(vowel, 98.0), (vowel, 131.0), (vowel, 147.0)]);
        vowels.map(take).collect()
    }

    fn near(a: f64, b: f64, share: f64) -> bool {
        (a / b - 1.0).abs() < share
    }

    #[test]
    fn finds_the_voice_that_sang() {
        let mut voice = Voice {
            formants: MEN.formants.map(|f| [f[0], f[1]]),
            opening: 0.5,
            closing: 0.16,
        };
        voice.formants[0] = [760.0, 1250.0];
        voice.formants[3] = [470.0, 930.0];
        let singers = vec![sung(&MEN, &voice, -2.0); 3];
        let tilted = |tilt: f64| error(&MEN, &voice, tilt, &held(&singers));
        assert!(tilted(-2.0) < 0.01 && tilted(0.0) > 0.5);
        assert_eq!(tilt(&MEN, &voice, &singers, &[-3.0, -2.0, -1.0]).0, -2.0);

        let singers = vec![sung(&MEN, &voice, 0.0); 3];
        let found = fitted(&MEN, &singers, 0.25);
        for (found, voice) in found.formants.iter().zip(voice.formants) {
            assert!(near(found[0], voice[0], 0.04), "{found:?} for {voice:?}");
            assert!(near(found[1], voice[1], 0.04), "{found:?} for {voice:?}");
        }
        assert!((found.closing - voice.closing).abs() < 0.03, "{found:?}");
    }

    #[test]
    fn finds_how_a_singer_differs() {
        let voice = Voice {
            formants: WOMEN.formants.map(|f| [f[0], f[1]]),
            opening: WOMEN.opening,
            closing: WOMEN.closing,
        };
        let mut start = WOMEN;
        start
            .formants
            .iter_mut()
            .flatten()
            .for_each(|hz| *hz *= 0.93);
        start
            .higher
            .iter_mut()
            .for_each(|formant| formant.0 *= 0.93);
        let smaller = Voice {
            formants: voice.formants.map(|f| f.map(|hz| 0.93 * hz)),
            ..voice.clone()
        };
        let takes = sung(&start, &smaller, 0.0);
        let notes: Vec<&Heard> = takes.iter().flatten().collect();
        let [scale, f2, closing, tilt] = apart(&WOMEN, &voice, 0.0, &notes);
        assert!(near(scale, 0.93, 0.01), "{scale}");
        assert!(near(f2, 1.0, 0.02), "{f2}");
        assert!((closing - voice.closing).abs() < 0.03, "{closing}");
        assert!(tilt.abs() < 0.5, "{tilt}");
    }

    #[test]
    fn holds_every_fifth_take_back() {
        let voice = Voice {
            formants: MEN.formants.map(|f| [f[0], f[1]]),
            opening: MEN.opening,
            closing: MEN.closing,
        };
        let takes = sung(&MEN, &voice, 0.0);
        let (fit, back) = split(&takes);
        assert_eq!((fit.len(), back.len()), (48, 12));
        assert_eq!(split(&takes[..3].to_vec()).1.len(), 4);
    }
}
