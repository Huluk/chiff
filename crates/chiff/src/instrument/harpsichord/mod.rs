//! The harpsichord: after Tontreffer's `synth/harpsichord.dart`, the
//! strings of a key that the quills of the stops drawn pull aside and let
//! go at once, driving the soundboard together, at note loudness.

mod body;
pub(crate) mod release;
mod stops;

pub use self::stops::{Harpsichord, HarpsichordRegistration, HarpsichordStop};

use self::body::{add_thud, direct, soundboard, swell_in};
use crate::math;
use crate::renderer::Scratch;
use crate::synth::additive::{finish_tone, peak_gain};
use crate::synth::body::{Soundboard, loud_of};
use crate::synth::curve::{Curve, curve_at, duration_at};
use crate::synth::double_rate;
use crate::synth::let_go::{Level, Start};
use crate::synth::loudness::with_note_loudness;
use crate::synth::modal_string::{
    Detuned, HIGHEST_PARTIAL, ModalString, Modes, keeps_first_partial, retune_below,
};
use crate::synth::render_rate;
use crate::time::{Micros, samples_for};

/// Whether the harpsichord renders `hz` at `rate`: from 1 Hz, with the
/// first of its strings keeping its first partial below
/// [`HIGHEST_PARTIAL`] of the full rate, as the string counts it. That
/// string is tuned a little flat, so the highest pitch lies a little above
/// that share of the rate.
pub(crate) fn renders(registration: HarpsichordRegistration, hz: f64, rate: u32) -> bool {
    let Some(stop) = registration.stops().next() else {
        return false;
    };
    hz >= 1.0 && {
        let first = string_hz(hz, stop.string(), 0.0);
        keeps_first_partial(first, curve_at(STIFFNESS, first), rate)
    }
}

/// Appends the harpsichord's note of `registration` at `hz`, `length`
/// long, with `seed`, to `out` at `rate`; returns how many samples it
/// appended.
pub(crate) fn render_note(
    registration: HarpsichordRegistration,
    hz: f64,
    length: Micros,
    seed: u64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let start = out.len();
    let (to_peak, begun) = synthesize_harpsichord(registration, hz, rate, length, seed, out);
    scratch.level = Some(Level {
        to_peak,
        to_loudness: with_note_loudness(&mut out[start..], rate, &mut scratch.values),
        start: Some(begun),
    });
    out.len() - start
}

/// The fade at the end of every harpsichord tone.
const RELEASE: Micros = Micros(80_000);

/// The peak the tone is normalised to before its loudness is set.
const PEAK: f64 = 0.8;

/// The most partials of a string.
const PARTIALS: u32 = 200;

/// The strings of a key that `registration` sounds, each pulled aside by a
/// quill and let go at once, driving the soundboard together, appended to
/// `out`. Higher up the quill plucks relatively further in, as treble
/// strings are shorter; high partials decay in proportion to their
/// frequency. The strings are stretched a little and lowered until the note
/// sounds at `frequency`.
///
/// Rendered at [`render_rate`], except for the partials above
/// [`HALF_BAND`] of it, which ring up to 20 kHz in the first tenths of a
/// second. They are rendered at the full `sample_rate` and radiated by the
/// soundboard without its resonances, which end at 10 kHz. Strings tuned
/// in unison beat in their first [`BEATING`] partials, see
/// [`APART_SHIFTS`], and ring as one above, and each string also swings
/// across the soundboard, see [`ACROSS`]. The tone is faded out over [`RELEASE`] within its length
/// and normalised to [`PEAK`], by the gain returned, with what the tone
/// starts with. `seed` varies the thud of key and jack.
fn synthesize_harpsichord(
    registration: HarpsichordRegistration,
    frequency: f64,
    sample_rate: u32,
    duration: Micros,
    seed: u64,
    out: &mut Vec<f32>,
) -> (f64, Start) {
    let strings = Strings::of(registration, frequency, sample_rate);
    let (mut sound, start) = strings.plucked(frequency, sample_rate, duration, seed);
    finish_tone(&mut sound, sample_rate, RELEASE, PEAK, out);
    (peak_gain(&sound, PEAK), start)
}

/// The strings of a key on their soundboard: the partials rendered at
/// `rate` and those at the full rate.
struct Strings {
    rate: u32,
    soundboard: Soundboard,
    low: Vec<Modes>,
    high: Vec<Modes>,
}

impl Strings {
    /// Those `registration` sounds of the note at `frequency`, tuned to it.
    fn of(registration: HarpsichordRegistration, frequency: f64, sample_rate: u32) -> Strings {
        let rate = render_rate(sample_rate);
        let soundboard = soundboard(rate);
        let free = |f: f64| LOSS * f;
        let muted = |f: f64| LOSS * f + padded(frequency, f);
        let grazed = |f: f64| LOSS * f + PADS_ACROSS * padded(frequency, f);
        let string = |pluck: &PluckedString, cents: f64| {
            let damping: &dyn Fn(f64) -> f64 = if pluck.muted { &muted } else { &free };
            harpsichord_string(frequency, pluck, cents, damping)
        };
        let plucks = registration.strings();
        let first = plucks[0];
        // Only the partials through the soundboard set the pitch; those above
        // ring for the click and, stretched, would lower it too far.
        let tuning = retune_below(
            &[string(first, 0.0).modes(sample_rate, PARTIALS)],
            |hz| soundboard.gain_at(hz),
            sample_rate,
            HIGHEST_PARTIAL * f64::from(rate),
        );
        let shifts = ACROSS_SHIFTS;
        let shift = |n: u32| shifts[n as usize - 1];
        let apart = APART_SHIFTS;
        let at = |level: f64| Detuned {
            level,
            ..Detuned::NONE
        };
        let (mut low, mut high) = (Vec::<Modes>::new(), Vec::<Modes>::new());
        for pluck in plucks {
            let tuned = string(pluck, tuning);
            let unison = !low.is_empty()
                && (pluck.cents - first.cents).abs() < 50.0
                && pluck.muted == first.muted;
            let split = if unison {
                low[0].len()
            } else {
                let half_band = HALF_BAND * f64::from(rate);
                let modes = tuned.modes(sample_rate, PARTIALS);
                modes.hz.iter().filter(|&&hz| hz < half_band).count()
            };
            // How far a string in unison with the first drifts off it.
            let drift = |n: u32| match apart.get(n as usize - 1) {
                Some(hz) if unison => *hz,
                _ => 0.0,
            };
            let mut below =
                tuned.detuned_modes(rate, split as u32, at(pluck.level), None, Some(&drift));
            for k in 0..below.len().min(BEATING) {
                below.bridge[k] *= 1.0 - ACROSS;
            }
            let keep = |n: u32| n as usize > split;
            let above =
                tuned.detuned_modes(sample_rate, PARTIALS, at(pluck.level), Some(&keep), None);
            if unison {
                low[0].absorb(&below, BEATING);
                high[0].absorb(&above, 0);
                low.push(below.take(BEATING));
            } else {
                low.push(below);
                high.push(above);
            }
            let across = split.min(BEATING) as u32;
            let tuned = ModalString {
                damping: if pluck.muted { &grazed } else { &free },
                ..tuned
            };
            low.push(tuned.detuned_modes(
                rate,
                across,
                at(pluck.level * ACROSS),
                None,
                Some(&|n| shift(n) + drift(n)),
            ));
        }
        for modes in &mut low {
            soundboard.even_fundamental(modes);
        }
        for modes in low.iter_mut().chain(&mut high) {
            for (bridge, &hz) in modes.bridge.iter_mut().zip(&modes.hz) {
                *bridge *= brilliance(hz);
            }
        }
        Strings {
            rate,
            soundboard,
            low,
            high,
        }
    }

    /// The note held `duration`, before its fade and its level, and what it
    /// starts with, its thud.
    fn plucked(
        &self,
        frequency: f64,
        sample_rate: u32,
        duration: Micros,
        seed: u64,
    ) -> (Vec<f64>, Start) {
        let Strings {
            rate,
            soundboard,
            low,
            high,
        } = self;
        let rate = *rate;
        let rung = |strings: &[Modes], rate: u32| {
            let length = samples_for(duration, rate) as usize;
            let let_go = vec![1.0; length];
            let mut bridge = vec![0.0; length];
            for string in strings {
                string.ring(&let_go, &mut bridge);
            }
            bridge
        };
        let mut sound = soundboard.radiate(&rung(low, rate));
        if rate != sample_rate {
            sound = double_rate(&sound);
        }
        let above = direct(sample_rate).radiate(&rung(high, sample_rate));
        for (value, &high) in sound.iter_mut().zip(&above) {
            *value += high;
        }
        swell_in(&mut sound, sample_rate, duration_at(SWELLS, frequency));
        let noise = add_thud(
            &mut sound,
            frequency,
            seed,
            sample_rate,
            curve_at(THUDS, frequency),
        );
        let loud = loud_of(&sound, sample_rate);
        (sound, Start { loud, noise })
    }
}

/// One string of a key, tuned `cents` from the note, plucked at `pluck`
/// of its length by the pitch it sounds at and mixed in at `level`;
/// `muted` by the pads of the lute stop.
struct PluckedString {
    cents: f64,
    pluck: &'static Curve,
    level: f64,
    muted: bool,
}

/// By how much per s and Hz a string's higher partials decay faster.
const LOSS: f64 = 4.5e-4;

/// By how much per s the pads of the lute stop damp a partial at `f` Hz of
/// the note at `frequency`: by [`PADS`] of its frequency, less below 400 Hz
/// and towards 8 kHz, as measured on the same strings with and without.
fn padded(frequency: f64, f: f64) -> f64 {
    curve_at(PADS, frequency) * f / ((1.0 + 400.0 / f) * (1.0 + f / 8000.0))
}

/// Share of the pads' damping of a string's swing across the soundboard,
/// which slides along them: what is left of the overtones after 0.4 s.
const PADS_ACROSS: f64 = 0.25;

/// By how much per s and Hz the pads damp the higher partials.
const PADS: &Curve = &[(36, 7e-3), (60, 6.5e-3), (72, 6e-3), (84, 4.5e-3)];

/// The frequency of `pluck`'s string of the note at `frequency`, tuned
/// `cents` more.
fn string_hz(frequency: f64, pluck: &PluckedString, cents: f64) -> f64 {
    frequency * math::pow(2.0, (pluck.cents + cents) / 1200.0)
}

/// `pluck`'s string of the note at `frequency`, tuned `cents` more: a
/// metre long, plucked relatively further in above C4, its partials at f
/// Hz decaying `damping`(f) per s faster.
fn harpsichord_string<'a>(
    frequency: f64,
    pluck: &PluckedString,
    cents: f64,
    damping: &'a dyn Fn(f64) -> f64,
) -> ModalString<'a> {
    let hz = string_hz(frequency, pluck, cents);
    ModalString {
        frequency: hz,
        length: 1.0,
        inharmonicity: curve_at(STIFFNESS, hz),
        strike: curve_at(pluck.pluck, hz),
        decay: curve_at(DECAYS, hz),
        damping,
        corner: f64::INFINITY,
        softening: 18.0,
        spread: None,
    }
}

/// How long in ms the body of a plucked tone, below 2 kHz, takes to swell
/// from −20 dB to its full level; the click of the quill above starts at
/// once. Recorded (VCSL), the treble is there within 1–3 ms and the whole
/// rises from 10 to 90 % in 4–40 ms: French 11, 16, 25, 5 and 4 ms from C2
/// to C6, Flemish 37, 40, 9, 31 and 12. At once, it plucked like a click.
const SWELLS: &Curve = &[(36, 30.0), (48, 30.0), (60, 22.0), (72, 18.0), (84, 10.0)];

/// Thud of key and jack against the note in dB, fitted to the
/// harpsichords of VCSL: low and long, and strongest in the treble.
const THUDS: &Curve = &[(36, 22.0), (60, 16.0), (84, 18.0)];

/// Partials of strings tuned in unison that beat against each other.
const BEATING: usize = 20;

/// Share of the swing of a string's first [`BEATING`] partials across the
/// soundboard, the rest along it. The bridge holds the string differently
/// in each direction, so the partials across lie [`ACROSS_SHIFTS`] off
/// and beat slowly with those along, each as deep as its own, as measured.
const ACROSS: f64 = 1.0 / 3.0;

/// How far in Hz partials across the soundboard lie from those along it:
/// 0.2 to 0.6 Hz either way, drawn once.
const ACROSS_SHIFTS: [f64; BEATING] = [
    -0.592, 0.423, -0.350, -0.520, -0.328, 0.515, -0.448, 0.404, 0.268, -0.529, 0.584, -0.520,
    0.510, -0.417, -0.582, 0.254, 0.245, -0.292, -0.243, -0.236,
];

/// How far in Hz each of the first [`BEATING`] partials of the front string
/// lies from the back one's: 0.1 to 0.5 Hz either way, drawn once, less
/// in the first two. Recorded, two strings together sound as strong at every
/// partial as their powers add up to, from the attack on; detuned evenly,
/// their overtones would all fade out against each other in turn, half a
/// second into the note, and dull it.
const APART_SHIFTS: [f64; BEATING] = [
    -0.054, -0.085, -0.414, -0.469, 0.394, -0.480, 0.448, -0.481, 0.112, 0.448, -0.354, 0.468,
    0.193, 0.290, 0.251, 0.402, -0.108, 0.461, -0.255, -0.414,
];

/// By what factor the board radiates a partial at `hz` better than the
/// soundboard's filters say, up to 4 dB.
fn brilliance(hz: f64) -> f64 {
    let share = hz / BRILLIANT;
    f64::min(1.6, math::sqrt(1.0 + share * share))
}

/// Hz at which the strings sound 3 dB stronger, fitted to the share of the
/// sound above 2 and 5 kHz in the choirs recorded alone.
const BRILLIANT: f64 = 5000.0;

/// Share of the [`render_rate`] up to which partials are rendered at it,
/// below where the interpolation to the full rate starts to dull and
/// mirror them.
const HALF_BAND: f64 = 0.4;

/// Decay times in s of a harpsichord string's fundamental.
const DECAYS: &Curve = &[(36, 1.7), (48, 1.45), (60, 0.87), (72, 0.62), (84, 0.35)];

/// Inharmonicity of harpsichord strings, thin and short in the treble.
const STIFFNESS: &Curve = &[
    (36, 1.5e-5),
    (48, 1.7e-5),
    (60, 2.7e-5),
    (72, 7e-5),
    (84, 1.5e-4),
];

#[cfg(test)]
mod tests {
    use crate::{
        Chord, Error, Harpsichord, HarpsichordRegistration, HarpsichordStop, Instrument, Micros,
        Note, Renderer, Sound,
    };

    fn drawn(stops: &[HarpsichordStop]) -> Instrument {
        let registration = HarpsichordRegistration::new(stops);
        Instrument::Harpsichord(Harpsichord::default().registration(registration))
    }

    /// The power of `samples` at `hz`.
    fn power_at(samples: &[f32], hz: f64) -> f64 {
        let turn = core::f64::consts::TAU * hz / 48_000.0;
        let (mut re, mut im) = (0.0, 0.0);
        for (i, &s) in samples.iter().enumerate() {
            re += f64::from(s) * (turn * i as f64).cos();
            im += f64::from(s) * (turn * i as f64).sin();
        }
        re * re + im * im
    }

    /// Every set of stops but none sounds, each differently, as a note, a
    /// chord and a release; none is refused.
    #[test]
    fn sounds_any_stops_but_none() {
        let mut renderer = Renderer::new(48_000).unwrap();
        let mut heard: Vec<Vec<f32>> = Vec::new();
        for bits in 0..16 {
            let stops: Vec<_> = HarpsichordStop::ALL
                .iter()
                .enumerate()
                .filter(|(i, _)| bits >> i & 1 == 1)
                .map(|(_, &stop)| stop)
                .collect();
            let note = Note::new(drawn(&stops), 261.63, Micros(300_000));
            let chord = Chord::new(drawn(&stops), vec![220.0, 330.0], Micros(300_000));
            let sounds = [
                Sound::Note(note.clone()),
                Sound::Release(note),
                Sound::Chord(chord),
            ];
            if stops.is_empty() {
                for sound in &sounds {
                    assert_eq!(renderer.render(sound), Err(Error::InvalidRegistration));
                }
                continue;
            }
            for sound in &sounds {
                let samples = renderer.render(sound).unwrap().samples;
                assert!(samples.iter().all(|s| s.is_finite()), "{stops:?}");
                assert!(samples.iter().any(|&s| s.abs() > 1e-3), "{stops:?}");
                assert!(!heard.contains(&samples), "{stops:?}");
                heard.push(samples);
            }
        }
    }

    /// The 4′ alone sounds an octave up, and its limit lies an octave lower.
    #[test]
    fn sounds_the_four_foot_an_octave_up() {
        let mut renderer = Renderer::new(48_000).unwrap();
        let four = drawn(&[HarpsichordStop::Choir4]);
        let note = Note::new(four.clone(), 220.0, Micros(500_000));
        let samples = renderer.render(&Sound::Note(note)).unwrap().samples;
        assert!(power_at(&samples, 440.0) > 1e2 * power_at(&samples, 220.0));
        let high = Note::new(four, 12_000.0, Micros(20_000));
        assert!(renderer.render(&Sound::Note(high)).is_err());
    }

    /// The lute stop's overtones die away far sooner than those of the 8′,
    /// its fundamental about as slowly.
    #[test]
    fn mutes_the_overtones_of_the_lute_stop() {
        let mut renderer = Renderer::new(48_000).unwrap();
        let mut fall = |stop, partial: f64| {
            let note = Note::new(drawn(&[stop]), 261.63, Micros(700_000));
            let samples = renderer.render(&Sound::Note(note)).unwrap().samples;
            let hz = 261.63 * partial;
            let level = |from: usize| 10.0 * power_at(&samples[from..from + 4800], hz).log10();
            level(2400) - level(24_000)
        };
        let (open, muted) = (HarpsichordStop::Back8, HarpsichordStop::Lute8);
        assert!(fall(muted, 7.0) > fall(open, 7.0) + 10.0);
        assert!((fall(muted, 1.0) - fall(open, 1.0)).abs() < 6.0);
    }

    #[test]
    fn draws_stops() {
        let double = HarpsichordRegistration::DOUBLE;
        assert_eq!(
            double.with(HarpsichordStop::Choir4),
            HarpsichordRegistration::default()
        );
        assert_eq!(
            double.without(HarpsichordStop::Front8),
            HarpsichordRegistration::SINGLE
        );
        assert!(!double.contains(HarpsichordStop::Lute8));
        assert_eq!(
            format!("{double:?}"),
            "HarpsichordRegistration[Back8, Front8]"
        );
        assert_eq!(HarpsichordStop::Choir4.footage(), 4.0);
    }

    fn note(hz: f64, length: Micros) -> Sound {
        Sound::Note(Note::new(
            Instrument::Harpsichord(Harpsichord::default()),
            hz,
            length,
        ))
    }

    /// The lowest pitch at which Tontreffer throws at each rate, found by
    /// bisection on the doubles (fixture script harpsichord_limit.dart):
    /// chiff refuses it and renders the double below.
    #[test]
    fn refuses_pitches_where_tontreffer_throws() {
        for (rate, throws) in [
            (8_000, 3600.6238865165906),
            (31_998, 14401.595390094733),
            (44_100, 19848.439174422703),
            (48_000, 21603.743319099543),
        ] {
            let mut renderer = Renderer::new(rate).unwrap();
            let below = f64::next_down(throws);
            assert!(
                renderer.render(&note(below, Micros(20_000))).is_ok(),
                "{rate}"
            );
            assert_eq!(
                renderer.render(&note(throws, Micros(20_000))),
                Err(Error::InvalidPitch {
                    hz: throws,
                    at: None
                }),
                "{rate}"
            );
        }
        let mut renderer = Renderer::new(48_000).unwrap();
        for hz in [f64::next_down(1.0), f64::NAN, f64::INFINITY] {
            assert!(renderer.render(&note(hz, Micros(20_000))).is_err());
        }
    }

    /// A note of one sample at the full rate has no thud to measure, so it
    /// gets none, where Tontreffer divides 0 by 0.
    #[test]
    fn renders_a_single_sample() {
        for (rate, length) in [(22_050, 46), (44_101, 23), (8_000, 125)] {
            let mut renderer = Renderer::new(rate).unwrap();
            let mut clip = Vec::new();
            let sound = note(440.0, Micros(length));
            renderer.render_clip_into(&sound, &mut clip).unwrap();
            assert_eq!(clip.len(), 1, "{rate}");
            assert!(clip[0].is_finite(), "{rate}");
            let got = renderer.render(&sound).unwrap();
            assert_eq!(got.held, 1, "{rate}");
            assert!(got.samples.iter().all(|s| s.is_finite()), "{rate}");
        }
    }

    /// Another seed thuds differently, at the same length and about the
    /// same level.
    #[test]
    fn varies_its_thud_by_seed() {
        let mut renderer = Renderer::new(48_000).unwrap();
        let render = |renderer: &mut Renderer, seed| {
            let sound = Note::new(
                Instrument::Harpsichord(Harpsichord::default()),
                261.63,
                Micros(300_000),
            );
            renderer
                .render(&Sound::Note(sound.seed(seed)))
                .unwrap()
                .samples
        };
        let peak = |s: &[f32]| s.iter().fold(0.0f32, |a, &b| a.max(b.abs()));
        let plain = render(&mut renderer, 0);
        for seed in [1, 7, 1 << 63] {
            let seeded = render(&mut renderer, seed);
            assert_ne!(seeded, plain, "{seed}");
            assert_eq!(seeded.len(), plain.len());
            assert!(seeded.iter().all(|s| s.is_finite()));
            assert!(
                (peak(&seeded) - peak(&plain)).abs() <= peak(&plain) * 0.1,
                "{seed}"
            );
        }
    }
}
