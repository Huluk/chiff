//! The voice's model: Tontreffer's `synthesizeVoice` (`lib/synth/voice.dart`
//! at 9c4d57a1d) for a legato line, its notes gliding into one another,
//! a vowel per step (a single note a line of no steps), sung with its high
//! notes as fitted and with the sung onset: the harmonics of a Rosenberg
//! pulse through the formants of the vowel, moving with the vibrato and
//! wandering, breath through the formants.

use core::f64::consts::{LN_2, PI};

use super::blend::{Blending, in_room, tail};
use super::kind::{F1_ABOVE, Kind, PitchLevels, Register, level_at};
use super::onset::{Take, onset_for};
use super::{Phone, Singer, Voice, Vowel, VowelFormants, VowelSet};
use crate::math;
use crate::random::seed_for;
use crate::renderer::Scratch;
use crate::signal::{from_db, peak_of};
use crate::synth::additive::{
    Breath, Calming, Envelopes, FormantBreath, Sigh, Swing, Tone, smooth_noise, sway_at,
    synthesize_tone,
};
use crate::synth::formant::{Formant, formant_gain, formant_response};
use crate::synth::glide::{PitchStep, by_step_at, frequency_at};
use crate::synth::loudness::{LEVEL_REFERENCE, loudest_of, note_loudness_gain, with_note_loudness};
use crate::synth::{attack_point, fade_out, lerp, render_rate, rise};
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
pub(crate) const RELEASE: Micros = Micros(100_000);

/// The low pass a line ends up under as it dies away, and after what share of that time
/// (`inputs.toml` of the voice's recipe).
const DULL_HZ: f64 = 700.0;
const DULL_WITHIN: f64 = 0.6;

/// How long before a line dies away its singer begins to let go: it gets duller, and its
/// breath grows.
const LETS_GO: Micros = Micros(150_000);

/// How much sooner than that its vibrato begins to calm down; it is at rest halfway through
/// the dying away.
const CALMS_SOONER: Micros = Micros(250_000);

/// How much its breath grows by until it is silent, in dB.
const SIGH_DB: f64 = 18.0;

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

/// A harmonic: its amplitude and the phase of its sine.
#[derive(Clone, Copy)]
pub(super) struct Harmonic {
    pub(super) amplitude: f64,
    phase: f64,
}

/// The high band as sung: above `anchor_hz`, harmonics at least the
/// formants' gain at `anchor_hz`, raised by `slope_db` per octave and by
/// the offset in dB at the note of the vowel sung, one of `offsets_db` for
/// each step of a legato line in turn, or one for all.
struct Floor {
    anchor_hz: f64,
    slope_db: f64,
    offsets_db: Vec<&'static PitchLevels>,
}

/// How a line of notes is sung: its `steps` gliding into one another
/// (none for a single note), their `vowels` one per step if given, faded
/// out over `release`, its approach sized for a first note `first_note`
/// long, `slide` of it sung; at the level of its first `level_over`, sung on
/// for that long at least, where given, else of all of it.
pub(super) struct Line<'a> {
    pub(super) steps: &'a [PitchStep],
    pub(super) vowels: Option<&'a [Vowel]>,
    pub(super) release: Micros,
    pub(super) level_over: Option<Micros>,
    pub(super) first_note: Micros,
    pub(super) slide: f64,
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
    let line = Line {
        steps: &[],
        vowels: None,
        release: RELEASE,
        level_over: Some(LEVEL_REFERENCE),
        first_note: voice.approach_for.unwrap_or(length),
        slide: 1.0,
    };
    sing(hz, length, voice, &line, seed, rate, scratch, out)
}

/// How many samples a note of `voice`, `length` long, sung with `seed`
/// comes to at `rate` ([`sing`]).
pub(crate) fn note_samples(voice: &Voice, length: Micros, seed: i64, rate: u32) -> usize {
    dry_samples(length, seed, rate) + tail(voice, rate)
}

/// How late a line sung with `seed` sets in, all its notes with it.
pub(super) fn late(seed: i64) -> Micros {
    Take::of(seed).late
}

/// When a note of `voice` sung with `seed` is heard to start: as its tone
/// sets in, though its pitch may still be on its way.
pub(crate) fn attack_point(voice: &Voice, seed: i64) -> Micros {
    let late = late(seed);
    let over = if voice.phone == Phone::Hum {
        Hum::ATTACK
    } else {
        voice.singer.attack
    };
    let up = |seconds: f64, over: Micros| rise(math::min(1.0, seconds * 1e6 / over.0 as f64));
    let gain = |seconds: f64| {
        let swell = if voice.phone == Phone::Hum {
            from_db(-Hum::SWELL_DB * (1.0 - up(seconds, Hum::SWELL)))
        } else {
            1.0
        };
        up(seconds, over) * swell
    };
    Micros(late.0 + attack_point::of_gain(gain, Micros(400_000)).0)
}

/// [`note_samples`] without what the room adds.
fn dry_samples(length: Micros, seed: i64, rate: u32) -> usize {
    let late = Take::of(seed).late;
    let span = Micros(length.0 - late.0);
    let sung = if span.0 <= 0 {
        samples_for(length, rate)
    } else {
        let half = render_rate(rate);
        samples_for(late, rate) + samples_for(span, half) * i64::from(rate / half)
    };
    sung.max(0) as usize
}

/// Appends `voice`'s `line`, starting at `hz`, `length` long, to `out`
/// at `rate`, sung with `seed` at note loudness; returns how many samples
/// it appended. Tontreffer's `synthesizeVoice` with the sung onset and
/// high notes, blended as `singInChoir` (its `inRoom` among others),
/// then `withNoteLoudness`.
#[allow(clippy::too_many_arguments)]
pub(super) fn sing(
    hz: f64,
    length: Micros,
    voice: &Voice,
    line: &Line<'_>,
    seed: i64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let start = out.len();
    let singer = &voice.singer;
    let kind = singer.kind();
    let take = Take::of(seed);
    let blending = Blending::of(voice, &take);
    let sung = length.max(line.level_over.unwrap_or(length));
    let span = Micros(sung.0 - take.late.0);
    if length <= take.late {
        out.resize(
            start + samples_for(length, rate).max(0) as usize + tail(voice, rate),
            0.0,
        );
        return out.len() - start;
    }
    let scattered: Vec<PitchStep>;
    let (hz, steps) = match blending.ratio {
        None => (hz, line.steps),
        Some(ratio) => {
            scattered = line
                .steps
                .iter()
                .map(|step| PitchStep {
                    frequency: step.frequency * ratio,
                    ..*step
                })
                .collect();
            (hz * ratio, &scattered[..])
        }
    };
    let held = voice.phone == Phone::Hum;
    let vowels = if held { None } else { line.vowels };
    let low_hz = steps
        .iter()
        .fold(hz, |lowest, step| math::min(lowest, step.frequency));
    let fit = &kind.high_notes;
    let register = &kind.register;
    let lowest_f1 = |at: f64| lerp(F1_ABOVE, fit.head_f1, head_share(register, at)) * at;
    let f1_floor = lowest_f1(low_hz);
    let first = match voice.phone {
        Phone::Hum => None,
        Phone::Vowel(vowel) => Some(vowels.map_or(vowel, |vowels| vowels[0])),
    };
    let vowel_formants = match first {
        None => formants_from(
            &kind.formants_in(voice.vowel_set, Hum::VOWEL),
            f1_floor,
            kind,
            singer,
        ),
        Some(vowel) => sung_vowel(kind, voice, vowel, f1_floor),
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
    let step_formants: Option<Vec<Vec<Formant>>> = vowels
        .filter(|vowels| vowels.iter().any(|vowel| *vowel != vowels[0]))
        .map(|vowels| {
            vowels
                .iter()
                .map(|&vowel| sung_vowel(kind, voice, vowel, f1_floor))
                .collect()
        });
    let band = &kind.high_band;
    let named = |vowel: &Vowel| !matches!(vowel, Vowel::Formants(_));
    let band_vowels: Option<Vec<usize>> = match (first, &step_formants) {
        (Some(first), None) if named(&first) => Some(vec![vowel_index(first)]),
        (Some(_), Some(_)) => vowels
            .filter(|vowels| vowels.iter().all(named))
            .map(|vowels| vowels.iter().map(|&vowel| vowel_index(vowel)).collect()),
        _ => None,
    };
    let floor = band_vowels
        .filter(|_| voice.high_band)
        .map(|indices| Floor {
            anchor_hz: band.anchor_hz,
            slope_db: band.slope_db,
            offsets_db: indices
                .iter()
                .map(|&index| kind.band_offsets(voice.vowel_set)[index])
                .collect(),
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
    let count = ((top_hz / low_hz) as usize).max(1);
    let (closing, tilt, h1_boost_db) = register_source(singer, low_hz, register);
    let source = glottal_harmonics(count, kind.opening, closing);
    let anchor_gain = floor.as_ref().map_or(0.0, |floor| {
        formant_gain(floor.anchor_hz, &formants, &antiformants)
    });
    let offset_db = floor
        .as_ref()
        .map_or(0.0, |floor| level_at(floor.offsets_db[0], low_hz));
    let mut harmonics: Vec<Harmonic> = source
        .iter()
        .enumerate()
        .map(|(index, harmonic)| {
            let at = (index + 1) as f64 * low_hz;
            let darker = -(kind.tilt + tilt + held_tilt) * ((index + 1) as f64).ln() / LN_2;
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
    let onset_hz = steps.first().map_or(hz, |step| step.frequency);
    let onset = onset_for(onset_hz, line.first_note, seed, line.slide * blending.slide);
    let vibrato_rate = take.vibrato_rate_of(singer);
    let waver = &kind.waver;
    // A line that dies away.
    let lets_go = (line.level_over.is_none() && line.release > super::GLIDE)
        .then(|| Micros((span.0 - line.release.0 - LETS_GO.0).max(0)));
    let swing = Swing {
        cents: voice.vibrato * take.vibrato_depth_of(voice, waver.depth_spread) * blending.swing,
        tilt: waver.vibrato_tilt,
        rate: vibrato_rate,
        from: waver.swing_from * take.swing_from,
        delay: onset.vibrato_delay,
        fade_in: Micros((1e6 / vibrato_rate).round() as i64),
        calms: lets_go.map(|from| Calming {
            from: Micros((from.0 - CALMS_SOONER.0).max(0)),
            until: Micros(span.0 - line.release.0 / 2),
        }),
    };
    let half = render_rate(rate);
    let mut colour =
        (!steps.is_empty()).then(|| Colour::new(kind, singer, count, held_tilt, low_hz));
    let legato = Legato {
        steps,
        top_hz,
        amplitudes: &amplitudes,
        fundamental_share: kind.fundamental_share,
    };
    let mut envelopes = moving_formants(
        low_hz,
        half,
        span,
        &formants,
        &antiformants,
        count,
        &swing,
        &legato,
        step_formants.as_deref(),
        floor.as_ref(),
        &lowest_f1,
        colour.as_mut(),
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
        flutter: waver.flutter,
        vibrato: Some(swing),
        steps,
        drift_cents: waver.drift_cents,
        drift_settles: waver.drift_settles,
        jitter_cents: waver.jitter_cents,
        jitter_puff: onset.jitter_puff,
        approach: Some(onset.approach),
        shimmer: waver.shimmer,
        breath: Some(Breath::Formant(FormantBreath {
            level: kind.breath * singer.breath,
            formants: &formants,
            pulse: 1.0,
            puff: onset.puff_db,
            lowest: None,
            step_formants: step_formants.as_deref(),
            sigh: lets_go.map(|from| Sigh {
                from,
                until: span,
                db: SIGH_DB,
            }),
        })),
        breath_at: Some(&breath_at),
        unsteady_at: (!fit.unsteady_db.is_empty()).then_some(&unsteady_at as &dyn Fn(f64) -> f64),
        attack: if held { Hum::ATTACK } else { singer.attack },
        release: line.release,
        seed,
        ..Tone::new(low_hz, rate, span, &amplitudes)
    };
    out.resize(start + samples_for(take.late, rate) as usize, 0.0);
    synthesize_tone(&tone, &mut scratch.values, out);
    let room = |out: &mut Vec<f32>, values: &mut Vec<f64>| {
        if !blending.room {
            return;
        }
        let mut pitches = vec![hz];
        for step in steps {
            if !pitches.contains(&step.frequency) {
                pitches.push(step.frequency);
            }
        }
        let least_db = kind.room_keeps_db;
        in_room(out, start, &pitches, least_db, seed, rate, values);
    };
    let Some(over) = line.level_over else {
        if line.release > super::GLIDE {
            darken(&mut out[start..], line.release, rate);
        }
        room(out, &mut scratch.values);
        with_note_loudness(&mut out[start..], rate, &mut scratch.values);
        return out.len() - start;
    };
    let ended = (sung > length).then(|| {
        let mut ended = out.clone();
        ended.truncate(start + dry_samples(length, seed, rate));
        let release = samples_for(line.release, rate) as usize;
        fade_out(&mut ended[start..], release);
        ended
    });
    room(out, &mut scratch.values);
    let measured = (samples_for(over, rate) as usize).min(out.len() - start);
    let measured = &out[start..start + measured];
    let loudest = loudest_of(measured, rate, &mut scratch.values);
    if let Some(mut ended) = ended {
        room(&mut ended, &mut scratch.values);
        *out = ended;
    }
    let gain = note_loudness_gain(loudest, peak_of(&out[start..]));
    for sample in &mut out[start..] {
        *sample = (f64::from(*sample) * gain) as f32;
    }
    out.len() - start
}

/// Takes the brightness out of `samples` as their singer lets go of them, dying away over
/// their last `release`: bit by bit to a low pass at [`DULL_HZ`], from [`LETS_GO`] before they
/// do until [`DULL_WITHIN`] of it.
fn darken(samples: &mut [f32], release: Micros, rate: u32) {
    let of = |time: Micros| samples_for(time, rate) as usize;
    let release_from = samples.len().saturating_sub(of(release));
    let from = release_from.saturating_sub(of(LETS_GO));
    let until = release_from as f64 + of(release) as f64 * DULL_WITHIN;
    let keeps = (-2.0 * PI * DULL_HZ / f64::from(rate)).exp();
    let mut low = 0.0;
    for (i, sample) in samples.iter_mut().enumerate().skip(from) {
        let value = f64::from(*sample);
        low = lerp(value, low, keeps);
        let share = math::min(1.0, (i - from) as f64 / (until - from as f64));
        *sample = lerp(value, low, rise(share)) as f32;
    }
}

/// The formants of `vowel` as `voice` sings it, F1 at least `f1_floor`.
fn sung_vowel(kind: &Kind, voice: &Voice, vowel: Vowel, f1_floor: f64) -> Vec<Formant> {
    match vowel {
        Vowel::Formants(target) => formants_from(
            &target_formants(kind, voice, target),
            f1_floor,
            kind,
            &voice.singer,
        ),
        named => formants_from(
            &kind.formants_in(voice.vowel_set, vowel_index(named)),
            f1_floor,
            kind,
            &voice.singer,
        ),
    }
}

/// The colour of a singer's source at each pitch of a line against its
/// lowest: the harmonics of its pulse, tilt and H1 boost there, as its
/// register blends them, over those at the lowest. Each blend's pulse is
/// computed once.
struct Colour<'a> {
    kind: &'a Kind,
    singer: &'a Singer,
    count: usize,
    held_tilt: f64,
    sources: Vec<([u64; 3], Vec<f64>)>,
    base: Vec<f64>,
}

impl<'a> Colour<'a> {
    fn new(kind: &'a Kind, singer: &'a Singer, count: usize, held_tilt: f64, low_hz: f64) -> Self {
        let mut colour = Colour {
            kind,
            singer,
            count,
            held_tilt,
            sources: Vec::new(),
            base: Vec::new(),
        };
        colour.base = colour.source_at(low_hz);
        colour
    }

    /// The harmonics of the source at `hz`.
    fn source_at(&mut self, hz: f64) -> Vec<f64> {
        let (closing, tilt, h1_boost_db) = register_source(self.singer, hz, &self.kind.register);
        let key = [closing.to_bits(), tilt.to_bits(), h1_boost_db.to_bits()];
        if let Some((_, source)) = self.sources.iter().find(|(at, _)| *at == key) {
            return source.clone();
        }
        let kind = self.kind;
        let source: Vec<f64> = glottal_harmonics(self.count, kind.opening, closing)
            .iter()
            .enumerate()
            .map(|(index, harmonic)| {
                let darker =
                    -(kind.tilt + tilt + self.held_tilt) * ((index + 1) as f64).ln() / LN_2;
                let boost = if index == 0 {
                    from_db(h1_boost_db)
                } else {
                    1.0
                };
                harmonic.amplitude * from_db(darker) * boost
            })
            .collect();
        self.sources.push((key, source.clone()));
        source
    }

    /// Each harmonic's factor at `hz`.
    fn at(&mut self, hz: f64) -> Vec<f64> {
        self.source_at(hz)
            .iter()
            .zip(&self.base)
            .map(|(value, base)| value / base)
            .collect()
    }
}

/// The notes of a line, `steps`, of a voice whose harmonics, at
/// `amplitudes`, fade out above `top_hz`, each note keeping its level
/// and `fundamental_share`.
struct Legato<'a> {
    steps: &'a [PitchStep],
    top_hz: f64,
    amplitudes: &'a [f64],
    fundamental_share: f64,
}

/// F1–F3 in Hz of `phone` as `voice` sings it, at its singer's formant
/// and F2 scales, before F1 is raised to the note.
pub(super) fn sung_formants(voice: &Voice, phone: Phone) -> [f64; 3] {
    let (kind, singer) = (voice.singer.kind(), &voice.singer);
    let [f1, f2, f3, ..] = match phone {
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
    [target.f1, target.f2, f3, kind.fourth()]
}

/// F3 for a vowel of `f1` and `f2` Hz from the five of `kind` in `set`:
/// theirs weighted by the inverse square of how far their F1 and F2 lie
/// in octaves, so a vowel's own F1 and F2 give its own F3.
pub(super) fn third_formant(kind: &Kind, set: VowelSet, f1: f64, f2: f64) -> f64 {
    let (mut sum, mut weights) = (0.0, 0.0);
    for vowel in 0..5 {
        let own = kind.formants_in(set, vowel);
        let octaves = |hz: f64, own: f64| (hz / own).ln() / LN_2;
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
pub(super) fn glottal_harmonics(count: usize, opening: f64, closing: f64) -> Vec<Harmonic> {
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
        (PI / 2.0 * (t - opening) / closing).cos()
    } else {
        0.0
    }
}

/// Harmonic `n` of one period of `flow`, times n for the radiation.
fn radiated(flow: &[f64], n: usize) -> Harmonic {
    let (mut re, mut im) = (0.0, 0.0);
    let points = flow.len() as f64;
    for (i, &value) in flow.iter().enumerate() {
        let angle = 2.0 * PI * n as f64 * i as f64 / points;
        re += value * angle.cos();
        im -= value * angle.sin();
    }
    Harmonic {
        amplitude: n as f64 * (re * re + im * im).sqrt() / points,
        phase: im.atan2(re) + PI,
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
    let high = kind
        .higher()
        .into_iter()
        .enumerate()
        .map(|(k, formant)| Formant {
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
        hz: Hum::POLE.hz * antiformant_hz(kind, singer) / Hum::ANTIFORMANT_MALE,
        bandwidth: Hum::POLE.bandwidth,
    });
    held
}

/// The hum's antiformant in Hz for `singer` of `kind`.
fn antiformant_hz(kind: &Kind, singer: &Singer) -> f64 {
    singer.formant_scale
        * kind.middle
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
            gains[j] *= swell * from_db(-dark_now * ((n + 1) as f64).ln() / LN_2);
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
    (share * power(overtones) / (1.0 - share)).sqrt()
}

/// The sum of the squares of `values`.
fn power(values: impl Iterator<Item = f64>) -> f64 {
    let mut sum = 0.0;
    for value in values {
        sum += value * value;
    }
    sum
}

/// How far `hz` is into head voice across `register`: 0 at or below its
/// low end, 1 at or above its high end, smoothly between.
fn head_share(register: &Register, hz: f64) -> f64 {
    if hz <= register.low_hz {
        0.0
    } else if hz >= register.high_hz {
        1.0
    } else {
        rise((hz / register.low_hz).ln() / (register.high_hz / register.low_hz).ln())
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
fn least_gain(floor: Option<&Floor>, hz: f64, anchor_gain: f64, offset_db: f64) -> f64 {
    let Some(floor) = floor else {
        return 0.0;
    };
    let octaves = (hz / floor.anchor_hz).ln() / LN_2;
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
/// slide along them with the vibrato `swing` and the glides of `legato`,
/// relative to the formants at rest; each step of the line through its own
/// `step_formants` if given, keeping its level; F1 at or above
/// `lowest_f1` of the note; each harmonic scaled by `colour` at the note
/// if given; the harmonics above the anchor of `floor`, if given, keeping
/// to it. Tontreffer's `movingFormants`.
#[allow(clippy::too_many_arguments)]
fn moving_formants(
    frequency: f64,
    sample_rate: u32,
    duration: Micros,
    formants: &[Formant],
    antiformants: &[Formant],
    count: usize,
    swing: &Swing,
    legato: &Legato<'_>,
    step_formants: Option<&[Vec<Formant>]>,
    floor: Option<&Floor>,
    lowest_f1: &dyn Fn(f64) -> f64,
    mut colour: Option<&mut Colour<'_>>,
    seed: i64,
) -> Envelopes {
    let steps = legato.steps;
    let step = (sample_rate / CONTROL_RATE) as usize;
    let points = samples_for(duration, CONTROL_RATE) as usize + 2;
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
            let levels: Vec<f64> = floor
                .offsets_db
                .iter()
                .map(|levels| level_at(levels, note_hz))
                .collect();
            by_step_at(&levels, steps, seconds, |a, b, t| lerp(*a, *b, t))
        })
    };
    let rest_offset = offset_at(frequency, 0.0);
    let rest_anchor = anchor_gain_of(formants);
    let at_rest: Vec<f64> = (1..=count)
        .map(|n| gain_at(n as f64 * frequency, formants, rest_anchor, rest_offset))
        .collect();
    let top_fade = |hz: f64| {
        if hz <= legato.top_hz {
            1.0
        } else if hz >= legato.top_hz + frequency {
            0.0
        } else {
            1.0 - rise((hz - legato.top_hz) / frequency)
        }
    };
    let share = legato.fundamental_share;
    let rest_rms = |note_hz: f64, colour: Option<&mut Colour<'_>>| {
        let rest_formants = moved(formants, &paths, 0, 0.0, lowest_f1(note_hz));
        let offset_db = offset_at(note_hz, 0.0);
        let anchor_gain = anchor_gain_of(&rest_formants);
        let scale = colour.map(|colour| colour.at(note_hz));
        let mut levels: Vec<f64> = (0..count)
            .map(|n| {
                let at = (n + 1) as f64 * note_hz;
                legato.amplitudes[n]
                    * scale.as_ref().map_or(1.0, |scale| scale[n])
                    * top_fade(at)
                    * gain_at(at, &rest_formants, anchor_gain, offset_db)
                    / at_rest[n]
            })
            .collect();
        if share > 0.0 && count >= 2 {
            levels[0] = math::max(
                levels[0],
                fundamental_floor(levels[1..].iter().copied(), share),
            );
        }
        power(levels.iter().copied()).sqrt()
    };
    let base_rms = if steps.is_empty() {
        1.0
    } else {
        rest_rms(frequency, colour.as_deref_mut())
    };
    let mut gains = vec![vec![0.0; points]; count];
    for j in 0..points {
        let seconds = j as f64 / f64::from(CONTROL_RATE);
        let note_hz = frequency_at(frequency, steps, seconds);
        let sounding = match step_formants {
            None => moved(formants, &paths, j, WANDER_DEPTH, lowest_f1(note_hz)),
            Some(by_step) => moved(
                &formants_at(by_step, steps, seconds),
                &paths,
                j,
                WANDER_DEPTH,
                lowest_f1(note_hz),
            ),
        };
        let hz = note_hz * 2f64.powf(swing.cents * sway_at(swing, seconds) / 1200.0);
        let level = if steps.is_empty() {
            1.0
        } else {
            base_rms / rest_rms(note_hz, colour.as_deref_mut())
        };
        let scale = colour.as_deref_mut().map(|colour| colour.at(note_hz));
        let anchor_gain = anchor_gain_of(&sounding);
        let offset_db = offset_at(note_hz, seconds);
        for (n, gains) in gains.iter_mut().enumerate() {
            let harmonic_hz = (n + 1) as f64 * hz;
            gains[j] = level
                * scale.as_ref().map_or(1.0, |scale| scale[n])
                * top_fade((n + 1) as f64 * note_hz)
                * gain_at(harmonic_hz, &sounding, anchor_gain, offset_db)
                / at_rest[n];
        }
        if !steps.is_empty() && share > 0.0 && count >= 2 {
            let amplitudes = legato.amplitudes;
            let least = fundamental_floor((1..count).map(|n| amplitudes[n] * gains[n][j]), share);
            if amplitudes[0] * gains[0][j] < least {
                gains[0][j] = least / amplitudes[0];
            }
        }
    }
    Envelopes { step, gains }
}

/// `formants` moved along `paths` at control point `j` by up to
/// ±`depth`, F1 kept at or above `f1_floor` Hz.
fn moved(
    formants: &[Formant],
    paths: &[Vec<f64>],
    j: usize,
    depth: f64,
    f1_floor: f64,
) -> Vec<Formant> {
    formants
        .iter()
        .enumerate()
        .map(|(k, formant)| Formant {
            hz: math::max(
                formant.hz * (1.0 + depth * paths[k][j]),
                if k == 0 { f1_floor } else { 0.0 },
            ),
            bandwidth: formant.bandwidth,
        })
        .collect()
}

/// The formants `seconds` into a line whose `steps` each sing those of
/// `by_step`, moving from one step's to the next as the pitch glides.
fn formants_at(by_step: &[Vec<Formant>], steps: &[PitchStep], seconds: f64) -> Vec<Formant> {
    by_step_at(by_step, steps, seconds, |from, to, t| {
        from.iter()
            .zip(to)
            .map(|(formant, next)| Formant {
                hz: formant.hz + (next.hz - formant.hz) * t,
                bandwidth: formant.bandwidth,
            })
            .collect()
    })
}
