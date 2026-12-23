//! The piano: Tontreffer's `synth/piano.dart`, the modal piano of Bank,
//! Zambon and Fontana (2010) at note loudness. A felt hammer strikes a
//! stiff string whose partials are resonators, the other strings of the
//! unison ring along, and the force on the bridge drives a soundboard.

mod body;
pub(crate) mod release;

use self::body::{shape_body, soundboard};
use crate::math::{self, note_of};
use crate::renderer::Scratch;
use crate::synth::additive::{INAUDIBLE, finish_tone};
use crate::synth::body::Soundboard;
use crate::synth::curve::{Curve, curve_at};
use crate::synth::double_rate;
use crate::synth::loudness::with_note_loudness;
use crate::synth::modal_string::{
    Detuned, HIGHEST_PARTIAL, ModalString, Modes, keeps_first_partial, sharpness_cents,
};
use crate::synth::{lerp, render_rate};
use crate::time::{Micros, samples_for};

/// The lowest pitch the piano cannot render at `rate`: its string keeps
/// no partial at or above [`HIGHEST_PARTIAL`] of the rate it renders at
/// ([`render_rate`]).
pub(crate) fn pitch_limit(rate: u32) -> f64 {
    HIGHEST_PARTIAL * f64::from(render_rate(rate))
}

/// Whether the piano renders `hz` at `rate`: below [`pitch_limit`],
/// with its struck string's first partial below it too, as the string
/// counts it.
pub(crate) fn renders(hz: f64, rate: u32) -> bool {
    (1.0..pitch_limit(rate)).contains(&hz)
        && keeps_first_partial(hz, inharmonicity(hz), render_rate(rate))
}

/// The fade at the end of every piano tone.
const RELEASE: Micros = Micros(80_000);

/// The peak the tone is normalised to before its loudness is set.
const PEAK: f64 = 0.8;

/// How fast the hammer strikes a note of no emphasis, in m/s: Tontreffer's
/// default.
const MEZZO_FORTE: f64 = 3.0;

/// How many times as fast it strikes one of emphasis -1, and of 1: 1 m/s
/// and 6 m/s, about a pianist's softest and hardest strokes.
pub(crate) const SLOWEST: f64 = 1.0 / 3.0;
pub(crate) const FASTEST: f64 = 2.0;

/// How fast the hammer strikes a note of `emphasis`, -1 to 1, in m/s.
pub(crate) fn hammer_speed(emphasis: f64) -> f64 {
    let times = if emphasis < 0.0 { SLOWEST } else { FASTEST };
    MEZZO_FORTE * math::pow(times, emphasis.abs())
}

/// How much further up partials ring unsoftened, the harder the hammer
/// strikes: [`VOICING`] times the speed against [`MEZZO_FORTE`] to
/// this power, as felt pressed harder is stiffer. Set by ear and eye, not
/// fitted: the strike alone hardly brightens above mezzo-forte, where the
/// voicing covers it.
const BRIGHTENING: f64 = 0.5;

/// Appends the piano's note at `hz`, `length` long, with `seed`, struck with
/// `emphasis`, to `out` at `rate`; returns how many samples it appended.
///
/// The hammer strikes the struck string, at full rate, as it touches it
/// only briefly; the strings and the soundboard are rendered at
/// [`render_rate`], as above the soundboard's roll-off little is left
/// that high. The string's partials are stretched like a concert
/// grand's, which sounds sharp, so the note is lowered until it sounds
/// at `hz`, as tuners stretch a piano. Partials too soft to hear are left
/// out. The tone is faded out over [`RELEASE`] within its length and
/// normalised to [`PEAK`] before its loudness is set.
pub(crate) fn render_note(
    hz: f64,
    emphasis: f64,
    length: Micros,
    seed: u64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let start = out.len();
    synthesize_piano(hz, hammer_speed(emphasis), rate, length, seed, out);
    with_note_loudness(&mut out[start..], rate, &mut scratch.values);
    out.len() - start
}

/// Tontreffer's `synthesizePiano` at its default release and peak, appended to `out`; `seed` varies the knock of the action.
fn synthesize_piano(
    frequency: f64,
    speed: f64,
    sample_rate: u32,
    duration: Micros,
    seed: u64,
    out: &mut Vec<f32>,
) {
    let struck = Struck::of(frequency, speed, sample_rate);
    let (sound, _) = struck.sound(frequency, duration, seed);
    // parity: 12
    let mut sound = if struck.rate == sample_rate {
        sound
    } else {
        double_rate(&sound)
    };
    finish_tone(&mut sound, sample_rate, RELEASE, PEAK, out);
}

/// The strings of a note on their soundboard, rendered at `rate`, and the
/// force of the hammer on them.
struct Struck {
    rate: u32,
    soundboard: Soundboard,
    strings: Vec<Modes>,
    force: Vec<f64>,
}

impl Struck {
    /// Those of the note at `frequency`, tuned to it, struck at `speed`
    /// m/s. A string is tuned once, as it sounds at
    /// [`MEZZO_FORTE`], and keeps its pitch however hard it is
    /// struck.
    fn of(frequency: f64, speed: f64, sample_rate: u32) -> Struck {
        let rate = render_rate(sample_rate);
        let damping = |hz: f64| 4e-8 * hz * hz;
        let string = piano_string(frequency, speed, &damping);
        let hammer = Hammer::at(frequency);
        let soundboard = soundboard(rate);
        let heard_of = |string: &ModalString<'_>, speed: f64| {
            let untuned = unison_modes(string, frequency, rate, 0.0, None);
            let (_, power) = strike(string, &hammer, speed, sample_rate, rate, 0.0);
            let first = &untuned[0];
            let heard: Vec<f64> = (0..first.len())
                .map(|k| power[k] * math::pow(soundboard.gain_at(first.hz[k]), 2.0))
                .collect();
            (untuned, heard)
        };
        let (untuned, heard) = heard_of(&string, speed);
        let tuning = if speed == MEZZO_FORTE {
            -sharpness_cents(&untuned, &heard, rate)
        } else {
            let string = piano_string(frequency, MEZZO_FORTE, &damping);
            let (untuned, heard) = heard_of(&string, MEZZO_FORTE);
            -sharpness_cents(&untuned, &heard, rate)
        };
        // parity: 9
        let loudest = heard[1..].iter().fold(heard[0], |a, &b| math::max(a, b));
        let keep = |n: u32| {
            let n = n as usize;
            n <= heard.len() && heard[n - 1] > loudest * INAUDIBLE * INAUDIBLE
        };
        let mut strings = unison_modes(&string, frequency, rate, tuning, Some(&keep));
        for s in &mut strings {
            soundboard.even(s);
        }
        let (force, _) = strike(&string, &hammer, speed, sample_rate, rate, tuning);
        Struck {
            rate,
            soundboard,
            strings,
            force,
        }
    }

    /// The note held `duration`, at its [`Struck::rate`], before its fade
    /// and its level, and the gain of its knock.
    fn sound(&self, frequency: f64, duration: Micros, seed: u64) -> (Vec<f64>, f64) {
        let mut bridge = vec![0.0; samples_for(duration, self.rate) as usize];
        for s in &self.strings {
            s.ring(&self.force, &mut bridge);
        }
        let mut sound = self.soundboard.radiate(&bridge);
        let knock = shape_body(&mut sound, frequency, seed, self.rate);
        (sound, knock)
    }
}

/// The struck string's modes and those of the other strings of its
/// unison at `frequency`, tuned `cents` off, those numbered n where
/// `keep` holds, if given.
fn unison_modes(
    string: &ModalString<'_>,
    frequency: f64,
    rate: u32,
    cents: f64,
    keep: Option<&dyn Fn(u32) -> bool>,
) -> Vec<Modes> {
    let struck = Detuned {
        cents,
        ..Detuned::NONE
    };
    let mut modes = vec![string.detuned_modes(rate, 120, struck, keep, None)];
    for other in unison_at(frequency) {
        let detuned = Detuned {
            cents: cents + other.cents,
            ..other
        };
        modes.push(string.detuned_modes(rate, 40, detuned, keep, None));
    }
    modes
}

/// The force of the hammer at `speed` m/s on the string tuned `cents` off,
/// struck at `sample_rate` for [`CONTACT`] and averaged down to `rate`, and the
/// power of each partial at the bridge afterwards.
fn strike(
    string: &ModalString<'_>,
    hammer: &Hammer,
    speed: f64,
    sample_rate: u32,
    rate: u32,
    cents: f64,
) -> (Vec<f64>, Vec<f64>) {
    let detuned = Detuned {
        cents,
        ..Detuned::NONE
    };
    let modes = string.detuned_modes(sample_rate, 120, detuned, None, None);
    let samples = samples_for(CONTACT, sample_rate) as usize;
    let (force, power) = hammer.strike(&modes, speed, sample_rate, samples);
    let step = (sample_rate / rate) as usize;
    // parity: 7
    let averaged = force
        .chunks_exact(step)
        .map(|chunk| chunk[1..].iter().fold(chunk[0], |a, &b| a + b) / step as f64)
        .collect();
    (averaged, power)
}

/// Time after which the hammer has left the string.
const CONTACT: Micros = Micros(10_000);

/// The inharmonicity of the piano's string at `frequency`, fitted to a
/// Steinway D (Jaatinen and Pätynen 2022).
fn inharmonicity(frequency: f64) -> f64 {
    7e-4 * math::pow(frequency / 440.0, 1.7) + 2e-4 * math::pow(27.5 / frequency, 2.0)
}

/// A string of a concert grand, with inharmonicity fitted to a Steinway D
/// (Jaatinen and Pätynen 2022), struck an eighth along up to C5, nearer
/// the end above, by a hammer at `speed` m/s. Higher partials decay a
/// little faster, by `damping`.
fn piano_string<'a>(
    frequency: f64,
    speed: f64,
    damping: &'a dyn Fn(f64) -> f64,
) -> ModalString<'a> {
    let brighter = math::pow(speed / MEZZO_FORTE, BRIGHTENING);
    ModalString {
        frequency,
        // parity: 9
        length: math::min(1.9, 0.62 * math::pow(frequency / 261.63, -0.85)),
        inharmonicity: inharmonicity(frequency),
        strike: 0.12 * math::min(1.0, math::pow(523.25 / frequency, 0.33)),
        decay: curve_at(DECAYS, frequency),
        damping,
        corner: frequency * curve_at(VOICING, frequency) * brighter,
        softening: 18.0,
        spread: None,
    }
}

/// Decay times in s of the struck string's fundamental, after a Steinway B
/// played mezzo-forte: long in the bass and tenor, short from C4 up. Its
/// treble falls by 28–37 dB/s over the first 0.3 s; this one by 21–27, as
/// faster the attack sounded too punchy.
const DECAYS: &Curve = &[(36, 1.0), (56, 0.6), (60, 0.22), (72, 0.2), (84, 0.26)];

/// Voicing: partials above this multiple of the fundamental are softened
/// by 18 dB per octave, as a technician voices hammers. Fitted to a
/// Steinway B: up to C4 above 2.1 kHz, where its bass falls steeply, then
/// ever nearer the fundamental, as its treble is nearly a sine.
const VOICING: &Curve = &[(36, 32.0), (60, 8.0), (68, 3.0), (72, 1.7), (88, 1.3)];

/// The other strings of a unison: tuned `cents` off, with inharmonicity
/// scaled by `stiffness`, at `level` of the struck string, decaying
/// `slower`. Detuned alike, they beat against the struck string but
/// hardly against each other. Fitted to a Steinway B, which changes
/// between A♭3 and C4: below, the partials beat by about 15 dB, a few
/// tenths of a hertz, and decay evenly; above, the tone decays in two
/// stages, here with a louder second stage against a punchy attack.
///
/// Coupling the strings through the bridge (Weinreich 1977) would derive
/// these from physics, but computing partials from a soundboard parameter
/// is claimed by Modartt in US 7,915,515 until 2027-10-20.
type Unison = [Detuned; 2];

const fn other(cents: f64, stiffness: f64, level: f64, slower: f64) -> Detuned {
    Detuned {
        cents,
        stiffness,
        level,
        slower,
    }
}

const LOW_UNISON: Unison = [other(0.8, 1.04, 1.0, 1.0), other(1.2, 0.97, 0.5, 1.0)];

const HIGH_UNISON: Unison = [other(0.6, 1.04, 0.5, 5.0), other(0.9, 0.97, 0.3, 5.0)];

/// Below C2 the Steinway B has fewer strings to a note: its partials beat
/// by about 5 dB at E1 and A♭1, 1–2 dB at B0 and C1. Its other strings
/// beating as in the tenor twanged like a rubber band.
const BASS_UNISON: Unison = [other(0.8, 1.04, 0.35, 1.0), other(1.2, 0.97, 0.0, 1.0)];

/// The unison at `frequency`: up to A♭1 the bass one, from C2 to A♭3 the
/// low one, from C4 the high one, interpolated in between.
fn unison_at(frequency: f64) -> Unison {
    let note = note_of(frequency);
    if note < 46.0 {
        between(
            &BASS_UNISON,
            &LOW_UNISON,
            ((note - 32.0) / 4.0).clamp(0.0, 1.0),
        )
    } else {
        between(
            &LOW_UNISON,
            &HIGH_UNISON,
            ((note - 56.0) / 4.0).clamp(0.0, 1.0),
        )
    }
}

fn between(low: &Unison, high: &Unison, t: f64) -> Unison {
    let at = |i: usize| Detuned {
        cents: lerp(low[i].cents, high[i].cents, t),
        stiffness: lerp(low[i].stiffness, high[i].stiffness, t),
        level: lerp(low[i].level, high[i].level, t),
        slower: lerp(low[i].slower, high[i].slower, t),
    };
    [at(0), at(1)]
}

/// A felt hammer of `mass` in kg pushing with `stiffness` × compression
/// ^ `exponent`, compression in m.
struct Hammer {
    mass: f64,
    stiffness: f64,
    exponent: f64,
}

/// Hammers of grands at C2, C4 and C6 (Bank et al. 2003, Table 1): note,
/// mass, stiffness and exponent.
const MEASURED_HAMMERS: [(i32, f64, f64, f64); 3] = [
    (36, 4.9e-3, 4.0e8, 2.3),
    (60, 2.97e-3, 4.5e9, 2.5),
    (84, 2.2e-3, 1.0e12, 3.0),
];

impl Hammer {
    /// The hammer for `frequency`, interpolated between the measured
    /// hammers.
    fn at(frequency: f64) -> Hammer {
        let note = note_of(frequency);
        let i = if note < f64::from(MEASURED_HAMMERS[1].0) {
            0
        } else {
            1
        };
        let (a, b) = (MEASURED_HAMMERS[i], MEASURED_HAMMERS[i + 1]);
        let t = ((note - f64::from(a.0)) / f64::from(b.0 - a.0)).clamp(0.0, 1.0);
        Hammer {
            mass: lerp(a.1, b.1, t),
            stiffness: math::exp(lerp(math::ln(a.2), math::ln(b.2), t)),
            exponent: lerp(a.3, b.3, t),
        }
    }

    /// Force on `string` when struck at `speed` in m/s, for `samples`
    /// samples at `sample_rate`, and the power of each partial at the
    /// bridge afterwards.
    fn strike(
        &self,
        string: &Modes,
        speed: f64,
        sample_rate: u32,
        samples: usize,
    ) -> (Vec<f64>, Vec<f64>) {
        let rate = f64::from(sample_rate);
        let dt = 1.0 / rate;
        let count = string.len();
        // parity: 7
        let mut force = vec![0.0; samples];
        let (mut y1, mut y2) = (vec![0.0; count], vec![0.0; count]);
        let (mut position, mut velocity) = (0.0, speed);
        for f_out in force.iter_mut() {
            let mut displacement = 0.0;
            for k in 0..count {
                displacement += string.shape[k] * y1[k];
            }
            let compression = position - displacement;
            let f = if compression > 0.0 {
                self.stiffness * math::pow(compression, self.exponent)
            } else {
                0.0
            };
            *f_out = f;
            velocity -= f / self.mass * dt;
            position += velocity * dt;
            for k in 0..count {
                let y = string.gain[k] * f - string.a1[k] * y1[k] - string.a2[k] * y2[k];
                y2[k] = y1[k];
                y1[k] = y;
            }
        }
        let power = (0..count)
            .map(|k| {
                let theta = 2.0 * core::f64::consts::PI * string.hz[k] / rate;
                let amplitude = (y1[k] * y1[k] + y2[k] * y2[k]
                    - 2.0 * y1[k] * y2[k] * math::cos(theta))
                    / math::pow(math::sin(theta), 2.0);
                amplitude * string.bridge[k] * string.bridge[k]
            })
            .collect();
        (force, power)
    }
}

#[cfg(test)]
mod tests {
    use crate::fixtures::{BIT_EXACT, double, fields, int, sound_miss};
    use crate::{Error, Instrument, Micros, Note, Piano, Renderer, Sound};

    const PIANO: &str = include_str!("../../../fixtures/piano.txt");

    fn note(hz: f64, length: Micros) -> Sound {
        Sound::Note(Note::new(Instrument::Piano(Piano::default()), hz, length))
    }

    /// Tontreffer renders just below the limit at these rates and throws
    /// at it; just below, chiff refuses only where the string's first
    /// partial rounds up to the limit, where Tontreffer throws too.
    #[test]
    fn refuses_or_renders_every_pitch_around_its_limit() {
        let rates = (8_000..=192_000).step_by(1_009).chain([
            8_000, 22_050, 31_998, 32_000, 44_100, 44_101, 48_000, 192_000,
        ]);
        for rate in rates {
            let mut renderer = Renderer::new(rate).unwrap();
            let limit = super::pitch_limit(rate);
            let below = f64::next_down(limit);
            match renderer.render(&note(below, Micros(20_000))) {
                Ok(_) => {}
                Err(error) => assert_eq!(
                    error,
                    Error::InvalidPitch {
                        hz: below,
                        at: None
                    }
                ),
            }
            for hz in [limit, f64::next_up(limit)] {
                assert_eq!(
                    renderer.render(&note(hz, Micros(20_000))),
                    Err(Error::InvalidPitch { hz, at: None }),
                    "{rate}"
                );
            }
        }
        for (rate, limit) in [(8_000, 3600.0), (44_100, 9922.5), (48_000, 10_800.0)] {
            assert_eq!(super::pitch_limit(rate), limit);
            let below = Renderer::new(rate)
                .unwrap()
                .render(&note(f64::next_down(limit), Micros(20_000)));
            assert!(below.is_ok(), "{rate}");
        }
    }

    #[test]
    fn ends_at_its_length() {
        let render = |rate, length| {
            Renderer::new(rate)
                .unwrap()
                .render(&note(440.0, Micros(length)))
                .unwrap()
                .samples
        };
        let held = render(48_000, 500_000);
        assert_eq!(held.len(), 24_000);
        assert_eq!(held.last(), Some(&0.0));
        assert_eq!(render(44_100, 10_000).len(), 440);
    }

    /// Another seed knocks differently, at the same length and about the
    /// same level.
    #[test]
    fn varies_its_knock_by_seed() {
        let mut renderer = Renderer::new(48_000).unwrap();
        let render = |renderer: &mut Renderer, seed| {
            let sound = Note::new(Instrument::Piano(Piano::default()), 261.63, Micros(300_000));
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
                (peak(&seeded) - peak(&plain)).abs() <= peak(&plain) * 0.05,
                "{seed}"
            );
        }
    }

    /// Bit for bit against Tontreffer on the fixtures' platform (named in
    /// their header); elsewhere the lines stored in full within 2^-20.
    /// Tontreffer's piano has no seed: every line renders at seed 0.
    #[test]
    fn sounds_as_dart() {
        let mut checked = 0;
        let mut misses = Vec::new();
        for line in fields(PIANO) {
            if !BIT_EXACT && line[5] != "full" {
                continue;
            }
            let sound = Note::new(
                Instrument::Piano(Piano::default()),
                double(line[2]),
                Micros(int(line[3])),
            );
            let mut renderer = Renderer::new(int(line[1]) as u32).unwrap();
            let got = renderer.render(&Sound::Note(sound)).unwrap().samples;
            if let Some(miss) = sound_miss(&got, line[5], &line[6..]) {
                misses.push(format!("{}: {miss}", line[..5].join(" ")));
            }
            checked += 1;
        }
        assert!(misses.is_empty(), "{}", misses.join("\n"));
        assert_eq!(checked, if BIT_EXACT { 110 } else { 39 });
    }
}
