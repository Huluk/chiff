//! The voice's model: Tontreffer's `synthesizeVoice` (`lib/synth/voice.dart`
//! at 9c4d57a1d) for a single note, sung with its high notes as fitted and
//! with the sung onset: the harmonics of a Rosenberg pulse through the
//! formants of the vowel, moving with the vibrato and wandering, breath
//! through the formants.

use core::f64::consts::{LN_2, PI};

use super::kind::{F1_ABOVE, Kind, PitchLevels, Register, level_at};
use super::onset::{Take, onset_for};
use super::{Phone, Singer, Voice, Vowel, VowelFormants, VowelSet};
use crate::math;
use crate::random::seed_for;
use crate::renderer::Scratch;
use crate::signal::from_db;
use crate::synth::additive::{
    Breath, Envelopes, FormantBreath, Swing, Tone, smooth_noise, sway_at, synthesize_tone,
};
use crate::synth::formant::{Formant, formant_gain, formant_response};
use crate::synth::glide::{PitchStep, by_step_at, frequency_at};
use crate::synth::loudness::with_note_loudness;
use crate::synth::{lerp, render_rate, rise};
use crate::time::{Micros, samples_for};

/// The hum: the lips closed, the sound let out through the nose, on the
/// formants of U. Its murmur keeps a strong low resonance and loses the
/// middle to an antiformant at 750–1250 Hz (Fujimura 1962, men): here
/// 1000 Hz for men, 1150 for women, 150 Hz wide; F2 and above twice as
/// wide, a weak nasal pole at 1400 Hz (men; women's higher by as much as
/// their antiformant), 400 Hz wide; the harmonics 2 dB per octave darker.
/// Tontreffer's `Consonant.m`.
struct Hum;

impl Hum {
    const VOWEL: usize = 4;
    const ANTIFORMANT_MALE: f64 = 1000.0;
    const ANTIFORMANT_FEMALE: f64 = 1150.0;
    const ANTI_BANDWIDTH: f64 = 150.0;
    const POLE: Formant = Formant {
        hz: 1400.0,
        bandwidth: 400.0,
    };
    const WIDEN: f64 = 2.0;
    const TILT: f64 = 2.0;
    /// It sets in within 20 ms, then swells by 4 dB over 80 ms, its
    /// harmonics 3 dB per octave darker at first for men, 10 for women,
    /// brightening over 50 ms.
    const ATTACK: Micros = Micros(20_000);
    const SWELL_DB: f64 = 4.0;
    const SWELL: Micros = Micros(80_000);
    const DARK_MALE: f64 = 3.0;
    const DARK_FEMALE: f64 = 10.0;
    const BRIGHTEN: Micros = Micros(50_000);
}

/// How a note fades out.
const RELEASE: Micros = Micros(100_000);

/// How far below the Nyquist frequency of the rendering the high band
/// ends, so harmonics swinging up stay below it.
const BELOW_NYQUIST_HZ: f64 = 1000.0;

/// How many octaves each side of its anchor a positive offset of the high
/// band fades in over.
const FADE_OCTAVES: f64 = 0.25;

/// The formants wander by up to ±3 %, heading somewhere new about 1.5
/// times a second, on a grid of 100 control points a second.
pub(super) const WANDER_DEPTH: f64 = 0.03;
const WANDER_RATE: f64 = 1.5;
const CONTROL_RATE: u32 = 100;

/// Points of one period of the vocal-fold pulse.
const PULSE_POINTS: usize = 1024;

/// The harmonics' levels waver by up to 4 %; the pitch drifts by up to 4
/// cents, each period varies in length by up to 12 cents and in level by
/// up to 6 %; the harmonics brighten with the vibrato by n ^ 0.2.
const FLUTTER: f64 = 0.04;
const DRIFT_CENTS: f64 = 4.0;
const JITTER_CENTS: f64 = 12.0;
const SHIMMER: f64 = 0.06;
const VIBRATO_TILT: f64 = 0.2;

/// A harmonic: its amplitude and the phase of its sine.
#[derive(Clone, Copy)]
struct Harmonic {
    amplitude: f64,
    phase: f64,
}

/// The high band as sung: above `anchor_hz`, harmonics at least the
/// formants' gain at `anchor_hz`, raised by `slope_db` per octave and by
/// `offset_db` at the note.
struct Floor<'a> {
    anchor_hz: f64,
    slope_db: f64,
    offset_db: &'a PitchLevels,
}

/// Appends `voice`'s note at `hz`, `length` long, to `out` at `rate`,
/// sung with `seed` at note loudness; returns how many samples it
/// appended.
pub(crate) fn render_note(
    hz: f64,
    length: Micros,
    voice: &Voice,
    seed: i64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let start = out.len();
    let singer = &voice.singer;
    let kind = singer.kind();
    let take = Take::of(seed);
    // parity: 104
    let span = Micros(length.0 - take.late.0);
    if span.0 <= 0 {
        out.resize(start + samples_for(length, rate).max(0) as usize, 0.0);
        return out.len() - start;
    }
    let held = voice.phone == Phone::Hum;
    let fit = &kind.high_notes;
    let register = &kind.register;
    let lowest_f1 = |at: f64| lerp(F1_ABOVE, fit.head_f1, head_share(register, at)) * at;
    let f1_floor = lowest_f1(hz);
    let (vowel_formants, band_vowel) = match voice.phone {
        Phone::Hum => (
            formants_from(
                &kind.formants_in(voice.vowel_set, Hum::VOWEL),
                f1_floor,
                kind,
                singer,
            ),
            None,
        ),
        Phone::Vowel(Vowel::Formants(target)) => (
            formants_from(
                &target_formants(kind, voice, target),
                f1_floor,
                kind,
                singer,
            ),
            None,
        ),
        Phone::Vowel(vowel) => {
            let index = vowel_index(vowel);
            (
                formants_from(
                    &kind.formants_in(voice.vowel_set, index),
                    f1_floor,
                    kind,
                    singer,
                ),
                Some(index),
            )
        }
    };
    let formants = if held {
        held_formants(&vowel_formants, kind, singer)
    } else {
        vowel_formants
    };
    let antiformants: Vec<Formant> = if held {
        vec![Formant {
            hz: antiformant_hz(kind, singer),
            bandwidth: Hum::ANTI_BANDWIDTH,
        }]
    } else {
        Vec::new()
    };
    let held_tilt = if held { Hum::TILT } else { 0.0 };
    let band = &kind.high_band;
    let floor = band_vowel
        .filter(|_| voice.preview.high_band)
        .map(|index| Floor {
            anchor_hz: band.anchor_hz,
            slope_db: band.slope_db,
            offset_db: kind.band_offsets(voice.vowel_set)[index],
        });
    let top_hz = match floor {
        None => kind.top_hz,
        Some(_) => math::max(
            kind.top_hz,
            math::min(
                band.top_hz,
                f64::from(render_rate(rate)) / 2.0 - BELOW_NYQUIST_HZ,
            ),
        ),
    };
    let count = ((top_hz / hz) as usize).max(1);
    let (closing, tilt, h1_boost_db) = register_source(singer, hz, register);
    let source = glottal_harmonics(count, kind.opening, closing);
    let anchor_gain = floor.as_ref().map_or(0.0, |floor| {
        formant_gain(floor.anchor_hz, &formants, &antiformants)
    });
    let offset_db = floor
        .as_ref()
        .map_or(0.0, |floor| level_at(floor.offset_db, hz));
    let mut harmonics: Vec<Harmonic> = source
        .iter()
        .enumerate()
        .map(|(index, harmonic)| {
            let at = (index + 1) as f64 * hz;
            // parity: 7
            let darker = -(kind.tilt + tilt + held_tilt) * math::ln((index + 1) as f64) / LN_2;
            let (gain, phase) = formant_response(at, &formants, &antiformants);
            let least = least_gain(floor.as_ref(), at, anchor_gain, offset_db);
            Harmonic {
                amplitude: harmonic.amplitude * from_db(darker) * math::max(gain, least),
                phase: harmonic.phase + phase,
            }
        })
        .collect();
    keep_fundamental(&mut harmonics, kind.fundamental_share);
    if h1_boost_db != 0.0 {
        harmonics[0].amplitude *= from_db(h1_boost_db);
    }
    let amplitudes: Vec<f64> = harmonics.iter().map(|h| h.amplitude).collect();
    let phases: Vec<f64> = harmonics.iter().map(|h| h.phase).collect();
    let onset = onset_for(hz, voice.approach_for.unwrap_or(length), seed);
    let vibrato_rate = take.vibrato_rate_of(singer);
    let swing = Swing {
        cents: voice.vibrato * singer.vibrato_depth,
        tilt: VIBRATO_TILT,
        rate: vibrato_rate,
        delay: onset.vibrato_delay,
        fade_in: Micros((1e6 / vibrato_rate).round() as i64),
    };
    let half = render_rate(rate);
    let mut envelopes = moving_formants(
        hz,
        half,
        span,
        &formants,
        &antiformants,
        count,
        &swing,
        floor.as_ref(),
        &lowest_f1,
        seed,
    );
    if held {
        start_held(&mut envelopes, kind, half);
    }
    let breath_at = |at: f64| from_db(level_at(fit.breath_db, at));
    let unsteady_at = |at: f64| from_db(level_at(fit.unsteady_db, at));
    let tone = Tone {
        phases: Some(&phases),
        half_rate: true,
        envelopes: Some(envelopes),
        flutter: FLUTTER,
        vibrato: Some(swing),
        drift_cents: DRIFT_CENTS,
        jitter_cents: JITTER_CENTS,
        jitter_puff: onset.jitter_puff,
        approach: Some(onset.approach),
        shimmer: SHIMMER,
        breath: Some(Breath::Formant(FormantBreath {
            level: kind.breath * singer.breath,
            formants: &formants,
            pulse: 1.0,
            puff: onset.puff_db,
            lowest: None,
            step_formants: None,
        })),
        breath_at: Some(&breath_at),
        unsteady_at: (!fit.unsteady_db.is_empty()).then_some(&unsteady_at as &dyn Fn(f64) -> f64),
        attack: if held { Hum::ATTACK } else { singer.attack },
        release: RELEASE,
        seed,
        ..Tone::new(hz, rate, span, &amplitudes)
    };
    // parity: 103
    out.resize(start + samples_for(take.late, rate) as usize, 0.0);
    synthesize_tone(&tone, &mut scratch.values, out);
    with_note_loudness(&mut out[start..], rate, &mut scratch.values);
    out.len() - start
}

/// F1–F3 in Hz of what `voice` sings, at its singer's formant and F2
/// scales, before F1 is raised to the note.
pub(super) fn sung_formants(voice: &Voice) -> [f64; 3] {
    let (kind, singer) = (voice.singer.kind(), &voice.singer);
    let [f1, f2, f3, ..] = match voice.phone {
        Phone::Hum => kind.formants_in(voice.vowel_set, Hum::VOWEL),
        Phone::Vowel(Vowel::Formants(target)) => {
            let [f1, f2, f3, f4] = target_formants(kind, voice, target);
            [f1, f2, f3, f4, 0.0]
        }
        Phone::Vowel(vowel) => kind.formants_in(voice.vowel_set, vowel_index(vowel)),
    };
    let scale = singer.formant_scale;
    [scale * f1, scale * singer.f2_scale * f2, scale * f3]
}

/// The place of a named vowel in a kind's tables.
fn vowel_index(vowel: Vowel) -> usize {
    match vowel {
        Vowel::A => 0,
        Vowel::E => 1,
        Vowel::I => 2,
        Vowel::O => 3,
        Vowel::U | Vowel::Formants(_) => 4,
    }
}

/// F1–F4 of `target` for `voice`: F4 the kind's, F3 as given or from the
/// singer's vowels, see [`third_formant`].
fn target_formants(kind: &Kind, voice: &Voice, target: VowelFormants) -> [f64; 4] {
    let f3 = target
        .f3
        .unwrap_or_else(|| third_formant(kind, voice.vowel_set, target.f1, target.f2));
    [target.f1, target.f2, f3, kind.f4]
}

/// F3 for a vowel of `f1` and `f2` Hz from the five of `kind` in `set`:
/// theirs weighted by the inverse square of how far their F1 and F2 lie
/// in octaves, so a vowel's own F1 and F2 give its own F3.
pub(super) fn third_formant(kind: &Kind, set: VowelSet, f1: f64, f2: f64) -> f64 {
    let (mut sum, mut weights) = (0.0, 0.0);
    for vowel in 0..5 {
        let own = kind.formants_in(set, vowel);
        let octaves = |hz: f64, own: f64| math::ln(hz / own) / LN_2;
        let (one, two) = (octaves(f1, own[0]), octaves(f2, own[1]));
        let distance = one * one + two * two;
        if distance == 0.0 {
            return own[2];
        }
        sum += own[2] / distance;
        weights += 1.0 / distance;
    }
    sum / weights
}

/// The first `count` harmonics of the vocal folds' sound: a Rosenberg
/// airflow pulse, opening over `opening` of a period, closing over
/// `closing`, then shut, differentiated as the lips radiate it.
fn glottal_harmonics(count: usize, opening: f64, closing: f64) -> Vec<Harmonic> {
    let flow: Vec<f64> = (0..PULSE_POINTS)
        .map(|i| rosenberg_flow(i as f64 / PULSE_POINTS as f64, opening, closing))
        .collect();
    (1..=count).map(|n| radiated(&flow, n)).collect()
}

/// The airflow at `t`, from 0 to 1 over a period.
fn rosenberg_flow(t: f64, opening: f64, closing: f64) -> f64 {
    if t < opening {
        rise(t / opening)
    } else if t < opening + closing {
        math::cos(PI / 2.0 * (t - opening) / closing)
    } else {
        0.0
    }
}

/// Harmonic `n` of one period of `flow`, times n for the radiation.
fn radiated(flow: &[f64], n: usize) -> Harmonic {
    let (mut re, mut im) = (0.0, 0.0);
    let points = flow.len() as f64;
    for (i, &value) in flow.iter().enumerate() {
        // parity: 7
        let angle = 2.0 * PI * n as f64 * i as f64 / points;
        re += value * math::cos(angle);
        im -= value * math::sin(angle);
    }
    Harmonic {
        amplitude: n as f64 * math::sqrt(re * re + im * im) / points,
        phase: math::atan2(im, re) + PI,
    }
}

/// The formants of `hz_list` (F1–F4, F5 if given) with `kind`'s
/// bandwidths and higher formants, F5 if given in place of the first of
/// those, each at the singer's formant scale, F2 also at its F2 scale,
/// F1 raised to `f1_floor` Hz if below.
fn formants_from(hz_list: &[f64], f1_floor: f64, kind: &Kind, singer: &Singer) -> Vec<Formant> {
    let scale = singer.formant_scale;
    let low = hz_list.iter().take(4).enumerate().map(|(k, &hz)| Formant {
        hz: match k {
            0 => math::max(scale * hz, f1_floor),
            1 => scale * singer.f2_scale * hz,
            _ => scale * hz,
        },
        bandwidth: kind.bandwidths[k],
    });
    let high = kind.higher.iter().enumerate().map(|(k, formant)| Formant {
        hz: scale * hz_list.get(4 + k).copied().unwrap_or(formant.hz),
        bandwidth: formant.bandwidth,
    });
    low.chain(high).collect()
}

/// `formants` held on the hum: F2 and above wider, the nasal pole after
/// them.
fn held_formants(formants: &[Formant], kind: &Kind, singer: &Singer) -> Vec<Formant> {
    let mut held: Vec<Formant> = formants
        .iter()
        .enumerate()
        .map(|(k, &formant)| {
            if k == 0 {
                formant
            } else {
                Formant {
                    hz: formant.hz,
                    bandwidth: formant.bandwidth * Hum::WIDEN,
                }
            }
        })
        .collect();
    held.push(Formant {
        // parity: 7
        hz: Hum::POLE.hz * antiformant_hz(kind, singer) / Hum::ANTIFORMANT_MALE,
        bandwidth: Hum::POLE.bandwidth,
    });
    held
}

/// The hum's antiformant in Hz for `singer` of `kind`.
fn antiformant_hz(kind: &Kind, singer: &Singer) -> f64 {
    singer.formant_scale
        * lerp(
            Hum::ANTIFORMANT_MALE,
            Hum::ANTIFORMANT_FEMALE,
            kind.female_weight,
        )
}

/// `envelopes` at `rate` starting as the hum does: swelling and
/// brightening over its first 80 ms.
fn start_held(envelopes: &mut Envelopes, kind: &Kind, rate: u32) {
    let dark = lerp(Hum::DARK_MALE, Hum::DARK_FEMALE, kind.female_weight);
    let reached = |seconds: f64, over: Micros| {
        let share = seconds * 1e6 / over.0 as f64;
        if share >= 1.0 { 1.0 } else { rise(share) }
    };
    let step = envelopes.step;
    let points = envelopes.gains[0].len();
    for j in 0..points {
        let seconds = (j * step) as f64 / f64::from(rate);
        if seconds >= 1.0 {
            break;
        }
        let swell = from_db(-Hum::SWELL_DB * (1.0 - reached(seconds, Hum::SWELL)));
        let dark_now = dark * (1.0 - reached(seconds, Hum::BRIGHTEN));
        for (n, gains) in envelopes.gains.iter_mut().enumerate() {
            // parity: 7
            gains[j] *= swell * from_db(-dark_now * math::ln((n + 1) as f64) / LN_2);
        }
    }
}

/// Raises the fundamental of `harmonics` in place to at least `share` of
/// their power.
fn keep_fundamental(harmonics: &mut [Harmonic], share: f64) {
    if share <= 0.0 || harmonics.len() < 2 {
        return;
    }
    let least = fundamental_floor(harmonics[1..].iter().map(|h| h.amplitude), share);
    if harmonics[0].amplitude < least {
        harmonics[0].amplitude = least;
    }
}

/// The least fundamental that holds `share` of the power beside
/// `overtones`.
fn fundamental_floor(overtones: impl Iterator<Item = f64>, share: f64) -> f64 {
    let mut power = 0.0;
    for value in overtones {
        power += value * value;
    }
    math::sqrt(share * power / (1.0 - share))
}

/// How far `hz` is into head voice across `register`: 0 at or below its
/// low end, 1 at or above its high end, smoothly between.
fn head_share(register: &Register, hz: f64) -> f64 {
    if hz <= register.low_hz {
        0.0
    } else if hz >= register.high_hz {
        1.0
    } else {
        rise(math::ln(hz / register.low_hz) / math::ln(register.high_hz / register.low_hz))
    }
}

/// The closing, tilt and H1 boost of `singer` at `hz`, blending toward
/// head voice across `register` without pulling back a singer already
/// past it.
fn register_source(singer: &Singer, hz: f64, register: &Register) -> (f64, f64, f64) {
    if hz <= register.low_hz {
        return (singer.closing, singer.tilt_db, singer.h1_boost_db);
    }
    let t = head_share(register, hz);
    (
        lerp(
            singer.closing,
            math::max(singer.closing, register.head_closing),
            t,
        ),
        lerp(
            singer.tilt_db,
            math::max(singer.tilt_db, register.head_tilt),
            t,
        ),
        lerp(
            singer.h1_boost_db,
            math::max(singer.h1_boost_db, register.head_h1_boost_db),
            t,
        ),
    )
}

/// The least gain `floor` keeps at `hz` where the formants' gain at its
/// anchor is `anchor_gain` and its offset `offset_db`: an offset of 0 or
/// below holds in full above the anchor, a positive one fades in linearly
/// in dB over [`FADE_OCTAVES`] each side of it. 0 without a floor, and
/// below where it starts.
fn least_gain(floor: Option<&Floor<'_>>, hz: f64, anchor_gain: f64, offset_db: f64) -> f64 {
    let Some(floor) = floor else {
        return 0.0;
    };
    let octaves = math::ln(hz / floor.anchor_hz) / LN_2;
    let from = if offset_db > 0.0 { -FADE_OCTAVES } else { 0.0 };
    if octaves <= from {
        return 0.0;
    }
    let share = if offset_db > 0.0 {
        math::min(1.0, (octaves + FADE_OCTAVES) / (2.0 * FADE_OCTAVES))
    } else {
        1.0
    };
    anchor_gain * from_db(offset_db * share + floor.slope_db * math::max(0.0, octaves))
}

/// Volume curves of `count` harmonics of `frequency`, `duration` long at
/// `sample_rate`, while each of `formants` wanders and the harmonics
/// slide along them with the vibrato `swing`, relative to the formants at
/// rest; F1 at or above `lowest_f1` of the note; the harmonics above the
/// anchor of `floor`, if given, keeping to it. Tontreffer's
/// `movingFormants` for a single note.
#[allow(clippy::too_many_arguments)]
fn moving_formants(
    frequency: f64,
    sample_rate: u32,
    duration: Micros,
    formants: &[Formant],
    antiformants: &[Formant],
    count: usize,
    swing: &Swing,
    floor: Option<&Floor<'_>>,
    lowest_f1: &dyn Fn(f64) -> f64,
    seed: i64,
) -> Envelopes {
    let steps: &[PitchStep] = &[];
    let step = (sample_rate / CONTROL_RATE) as usize;
    let points = samples_for(duration, CONTROL_RATE) as usize + 2;
    // parity: 102
    let paths: Vec<Vec<f64>> = (0..formants.len())
        .map(|k| {
            smooth_noise(
                points,
                CONTROL_RATE,
                seed_for(10 + k as i64, seed),
                WANDER_RATE,
            )
        })
        .collect();
    let anchor_gain_of =
        |at: &[Formant]| floor.map_or(0.0, |floor| formant_gain(floor.anchor_hz, at, antiformants));
    let gain_at = |hz: f64, at: &[Formant], anchor_gain: f64, offset_db: f64| {
        math::max(
            formant_gain(hz, at, antiformants),
            least_gain(floor, hz, anchor_gain, offset_db),
        )
    };
    let offset_at = |note_hz: f64, seconds: f64| {
        floor.map_or(0.0, |floor| {
            by_step_at(
                &[level_at(floor.offset_db, note_hz)],
                steps,
                seconds,
                |a, b, t| lerp(*a, *b, t),
            )
        })
    };
    let rest_offset = offset_at(frequency, 0.0);
    let rest_anchor = anchor_gain_of(formants);
    let at_rest: Vec<f64> = (1..=count)
        .map(|n| gain_at(n as f64 * frequency, formants, rest_anchor, rest_offset))
        .collect();
    let mut gains = vec![vec![0.0; points]; count];
    for j in 0..points {
        let seconds = j as f64 / f64::from(CONTROL_RATE);
        let note_hz = frequency_at(frequency, steps, seconds);
        let floor_f1 = lowest_f1(note_hz);
        let moved: Vec<Formant> = formants
            .iter()
            .enumerate()
            .map(|(k, formant)| Formant {
                hz: math::max(
                    formant.hz * (1.0 + WANDER_DEPTH * paths[k][j]),
                    if k == 0 { floor_f1 } else { 0.0 },
                ),
                bandwidth: formant.bandwidth,
            })
            .collect();
        // parity: 7
        let hz = note_hz * math::pow(2.0, swing.cents * sway_at(swing, seconds) / 1200.0);
        let anchor_gain = anchor_gain_of(&moved);
        let offset_db = offset_at(note_hz, seconds);
        for (n, gains) in gains.iter_mut().enumerate() {
            let harmonic_hz = (n + 1) as f64 * hz;
            gains[j] = gain_at(harmonic_hz, &moved, anchor_gain, offset_db) / at_rest[n];
        }
    }
    Envelopes { step, gains }
}
