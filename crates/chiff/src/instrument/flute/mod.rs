//! The flute: Tontreffer's `synth/flute.dart` (`pulsedFlute`, the flute
//! the app plays), an additive tone of the bass, alto and concert flute
//! and the piccolo, blended by pitch or one alone, with its breath, at
//! note loudness, with the vibrato asked for (Tontreffer's
//! `SoundStyle.vibrato`). Its runs are in [`run`].

use core::f64::consts::PI;

use crate::FluteKind;
use crate::instrument::{Flute, FluteSound};
use crate::math::{self, note_of};
use crate::renderer::Scratch;
use crate::signal::{amplitude_db, from_db};
use crate::synth::additive::{
    Breath, BreathOnset, FastFlutter, GatedBreath, PartialPulsing, Swing, Tone, bloom_band,
    bloom_envelopes, bloom_gain, synthesize_tone,
};
use crate::synth::attack_point;
use crate::synth::curve::{Curve, HarmonicCurve, SILENT, curve_at, harmonic_curve_at};
use crate::synth::emphasis::{Change, emphasise};
use crate::synth::loudness::LEVEL_REFERENCE;
use crate::synth::rise;
use crate::time::Micros;

mod emphasis;
pub(crate) mod run;
#[cfg(feature = "tuning")]
pub(crate) mod tuning;

/// A kind of flute, as recorded: its harmonics in dB by note, its attack
/// (`speech`) and the delay of its overtones (`bloom`) in ms by note, a
/// strong vibrato's depth in cents and rate in Hz, and its breath: the
/// low band's lowest Hz, and the high band's strength and the depth of
/// its bursts against the concert flute's; and what an emphasis of 1 and of
/// -1 add to its harmonics.
struct Kind {
    harmonics: &'static HarmonicCurve,
    speech: &'static Curve,
    bloom: &'static Curve,
    vibrato_cents: f64,
    vibrato_rate: f64,
    low_cut: f64,
    air: f64,
    ticks: f64,
    strong: &'static Change,
    gentle: &'static Change,
}

/// Values by MIDI note, linear between them and held beyond, unlike a
/// [`Curve`].
type LinearCurve = [(i32, f64)];

/// Values of the harmonics by MIDI note: the first to the sixth each and
/// those above, linear in note between the rows and held beyond.
type PartialRows = [(i32, [f64; 7])];

/// The bass flute as the University of Iowa recorded it, C3 to B4: its
/// upper partials strong at its bottom.
const BASS_HARMONICS: &HarmonicCurve = &[
    (
        48,
        &[
            0.0, -9.0, -9.0, -19.0, -15.0, -16.0, -15.0, -13.0, -29.0, -27.0, -23.0, -32.0,
        ],
    ),
    (
        54,
        &[
            0.0, -15.0, -12.0, -18.0, -20.0, -22.0, -34.0, -33.0, -39.0, -33.0,
        ],
    ),
];

/// The alto flute as the University of Iowa recorded it, G3 to B4: its
/// third harmonic the strongest at G3.
const ALTO_HARMONICS: &HarmonicCurve = &[
    (
        54,
        &[
            0.0, -3.0, 6.0, 0.0, -6.0, -11.0, -19.0, -21.0, -20.0, -25.0, -24.0, -31.0,
        ],
    ),
    (
        60,
        &[
            0.0, -5.0, -9.0, -11.0, -14.0, -22.0, -28.0, -30.0, -29.0, -35.0, -36.0, -37.0,
        ],
    ),
];

/// The concert flute's harmonics as the medians of the Iowa notes within
/// three semitones of C4 to F♯6, vibrato or not; at C4 up to the
/// sixteenth, 3.9 kHz; at B6 they brighten to the medians of the recorded
/// C6–B6. Tontreffer's `_refittedConcertHarmonics`.
const CONCERT_HARMONICS: &HarmonicCurve = &[
    (
        60,
        &[
            0.0, -1.0, -7.0, -12.0, -14.0, -13.0, -18.0, -23.0, -27.0, -32.0, -33.0, -38.0, -42.0,
            -44.0, -44.0, -47.0,
        ],
    ),
    (
        66,
        &[
            0.0, 0.0, -9.0, -12.0, -13.0, -21.0, -28.0, -32.0, -33.0, -39.0, -39.0, -42.0, -48.0,
        ],
    ),
    (
        72,
        &[
            0.0, -7.0, -10.0, -15.0, -22.0, -35.0, -38.0, -40.0, -43.0, -50.0, -49.0, -59.0, -58.0,
        ],
    ),
    (
        78,
        &[
            0.0, -10.0, -15.0, -29.0, -33.0, -36.0, -43.0, -46.0, -49.0, -54.0,
        ],
    ),
    (
        84,
        &[
            0.0, -17.0, -25.0, -33.0, -35.0, -41.0, -47.0, -51.0, -50.0, -50.0, -60.0, -56.0,
        ],
    ),
    (
        90,
        &[
            0.0, -18.0, -23.0, -37.0, -37.0, -41.0, -44.0, -47.0, -49.0, -55.0, -58.0,
        ],
    ),
    (95, &[0.0, -17.0, -25.0, -34.0, -38.0, -40.0, -46.0, -48.0]),
];

/// The piccolo as good-sounds recorded it (CC BY 4.0), D5 to A♯7
/// sounding: its upper partials fading faster with height.
const PICCOLO_HARMONICS: &HarmonicCurve = &[
    (
        90,
        &[
            0.0, -17.0, -17.0, -32.0, -30.0, -41.0, -43.0, -51.0, -54.0, -54.0, -52.0, -59.0,
        ],
    ),
    (96, &[0.0, -24.0, -25.0, -37.0, -40.0, -49.0, -50.0, -56.0]),
    (102, &[0.0, -23.0, -31.0, -44.0, -51.0, -56.0]),
];

/// The bass flute's attack: quick to speak, 130 ms from 10 to 90 % at
/// C3–B3.
const BASS_SPEECH: &Curve = &[(48, 215.0), (62, 170.0)];

/// The alto flute's attack: 180 ms from 10 to 90 % at G3–B3.
const ALTO_SPEECH: &Curve = &[(55, 305.0), (66, 255.0)];

/// The concert flute's attack, rising from 10 to 90 % about as the Iowa
/// recordings (mf, without vibrato) do in the median of each octave:
/// 240 ms at B3–B4, 130 at C5–B5, 80 from C6 on.
const CONCERT_SPEECH: &Curve = &[(60, 380.0), (72, 230.0), (84, 140.0), (96, 100.0)];

/// The piccolo's attack: 110 ms from 10 to 90 % at C7–B7.
const PICCOLO_SPEECH: &Curve = &[(72, 350.0), (84, 220.0), (96, 185.0)];

/// The bass flute's overtones below 1.2 kHz follow its fundamental by
/// 30 ms at C3–B3 in the median, sooner below C3.
const BASS_BLOOM: &Curve = &[(40, 5.0), (48, 30.0), (62, 10.0)];

/// The alto flute's overtones below 1.2 kHz follow its fundamental by
/// 60 ms at G3–B3 in the median.
const ALTO_BLOOM: &Curve = &[(55, 60.0), (66, 30.0)];

/// The concert flute's overtones below 1.2 kHz reach a tenth of their
/// level 10–15 ms after the fundamental around C4 to B5 in the Iowa
/// recordings, hardly any from C6 on.
const CONCERT_BLOOM: &Curve = &[(56, 30.0), (64, 35.0), (72, 28.0), (84, 14.0), (96, 4.0)];

/// The piccolo's overtones below 1.2 kHz follow its fundamental by 35 ms
/// at C5–B5 in the median.
const PICCOLO_BLOOM: &Curve = &[(72, 35.0), (84, 10.0), (96, 5.0)];

const BASS: Kind = Kind {
    harmonics: BASS_HARMONICS,
    speech: BASS_SPEECH,
    bloom: BASS_BLOOM,
    vibrato_cents: 17.0,
    vibrato_rate: 4.5,
    low_cut: 400.0,
    air: 0.15,
    ticks: 0.4,
    strong: emphasis::BASS_STRONG,
    gentle: emphasis::BASS_GENTLE,
};

const ALTO: Kind = Kind {
    harmonics: ALTO_HARMONICS,
    speech: ALTO_SPEECH,
    bloom: ALTO_BLOOM,
    vibrato_cents: 17.0,
    vibrato_rate: 4.6,
    low_cut: 700.0,
    air: 0.7,
    ticks: 1.0,
    strong: emphasis::ALTO_STRONG,
    gentle: emphasis::ALTO_GENTLE,
};

const CONCERT: Kind = Kind {
    harmonics: CONCERT_HARMONICS,
    speech: CONCERT_SPEECH,
    bloom: CONCERT_BLOOM,
    vibrato_cents: 12.5,
    vibrato_rate: 4.7,
    low_cut: 1000.0,
    air: 1.0,
    ticks: 1.0,
    strong: emphasis::CONCERT_STRONG,
    gentle: emphasis::CONCERT_GENTLE,
};

const PICCOLO: Kind = Kind {
    harmonics: PICCOLO_HARMONICS,
    speech: PICCOLO_SPEECH,
    bloom: PICCOLO_BLOOM,
    vibrato_cents: 5.6,
    vibrato_rate: 5.3,
    low_cut: 1500.0,
    air: 0.5,
    ticks: 0.3,
    strong: emphasis::PICCOLO_STRONG,
    gentle: emphasis::PICCOLO_GENTLE,
};

/// Where each kind plays alone: the bass flute up to C3, the alto at F♯3,
/// the concert flute from C4 to F♯6 and the piccolo from C7, each taking
/// over from the one below over the six semitones up to its own.
const KINDS: [(i32, FluteKind); 5] = [
    (48, FluteKind::Bass),
    (54, FluteKind::Alto),
    (60, FluteKind::Concert),
    (90, FluteKind::Concert),
    (96, FluteKind::Piccolo),
];

fn kind(kind: FluteKind) -> &'static Kind {
    match kind {
        FluteKind::Bass => &BASS,
        FluteKind::Alto => &ALTO,
        FluteKind::Concert => &CONCERT,
        FluteKind::Piccolo => &PICCOLO,
    }
}

/// The depth of a strong vibrato in cents, as Tontreffer's `Vibrato`
/// gives it for a voice; the flute plays a share of its strong vibrato,
/// a depth's share of this.
const STRONG_VIBRATO: f64 = 70.0;

/// The depth in cents of Tontreffer's `Vibrato` for `share` of the
/// strong one: its light 15 and medium 40 at 15/70 and 40/70, exactly.
fn vibrato_cents(share: f64) -> f64 {
    share * STRONG_VIBRATO
}

/// A vibrato sets in this long after the note starts, and grows over as
/// long again.
const VIBRATO_DELAY: Micros = Micros(300_000);
const VIBRATO_FADE_IN: Micros = Micros(300_000);

/// How the harmonics swell with a vibrato in dB per cent, see
/// [`PartialPulsing`]: up to E4 the first by 0.05 dB per cent, the second
/// by 0.25 and those above by 0.42; from F5 by 0.13, 0.19, 0.2 to the sixth
/// and 0.38 above.
const SWELL: &PartialRows = &[
    (64, [0.05, 0.25, 0.42, 0.42, 0.42, 0.42, 0.42]),
    (77, [0.13, 0.19, 0.2, 0.2, 0.2, 0.2, 0.38]),
];

/// How much each harmonic wanders, peak to peak in dB, with a strong
/// vibrato, as the part of the recorded swing not following the pitch.
const WANDER: &PartialRows = &[
    (64, [1.2, 2.7, 5.4, 7.0, 7.0, 7.0, 9.3]),
    (77, [1.8, 4.5, 4.5, 7.0, 7.0, 7.0, 8.2]),
];

/// How much each harmonic wanders without vibrato, as the notes played
/// straight.
const STEADY_WANDER: &PartialRows = &[
    (64, [0.5, 1.0, 2.0, 3.5, 3.5, 3.5, 5.0]),
    (77, [0.7, 1.5, 1.8, 2.5, 2.5, 2.5, 3.5]),
];

/// How much the harmonics waver in level a few times a second.
const FLUTTER: f64 = 0.06;

/// The low band of the breath pulses by this much with the fundamental.
const LOW_PULSE: f64 = 0.3;

/// The first harmonic of the air's bursts by note: 0.55 up to E4, then
/// 0.34 at F4, 0.2 at E5 and 0.08 from D6 on the concert flute.
const TICKS: &LinearCurve = &[(64, 0.55), (65, 0.3375), (76, 0.2), (86, 0.08)];

/// The air bursts 120° after the fundamental's peak, a von Mises bump of
/// concentration 3.5.
const GATE_PEAK: f64 = 2.0 * PI / 3.0;
const GATE_WIDTH: f64 = 3.5;

/// The air wanders slowly by up to 5 dB more.
const COLOUR: f64 = 5.0;

/// The breath swells by 0.15 dB per cent below 1 kHz, rising to 0.53
/// above 8 kHz, with a vibrato.
const BREATH_DB_PER_CENT: [f64; 5] = [0.15, 0.17, 0.21, 0.41, 0.53];

/// The breath wanders by 4 dB with a strong vibrato, 3 without.
const BREATH_WANDER: f64 = 4.0;
const STEADY_BREATH_WANDER: f64 = 3.0;

/// The partials' fast flutter in % RMS by note, the first, the second and
/// third, the fourth to sixth and those above, as measured on the concert
/// flute (Iowa): 0.7, 1.8, 5 and 7.5 % up to E4, at 12 to 40 Hz, more and
/// faster higher up. The other kinds were not measured and flutter alike.
const FAST_FLUTTER: [(i32, [f64; 4]); 3] = [
    (64, [0.7, 1.8, 5.0, 7.5]),
    (78, [0.6, 3.5, 9.0, 12.0]),
    (88, [0.8, 4.0, 9.0, 12.0]),
];

/// The fast flutter's highest Hz by note, see [`FAST_FLUTTER`].
const FLUTTER_TOP: &LinearCurve = &[(64, 40.0), (78, 70.0), (88, 150.0)];

/// The fast flutter's lowest Hz, and the most of the fundamental its
/// highest reaches.
const FLUTTER_LOW: f64 = 12.0;
const FLUTTER_SHARE: f64 = 0.2;

/// The concert flute's air, 17 dB under its low band up to B5, 19 from D6: by
/// ear, as [`PUFF`] and [`HIGH_PUFF`] from D6 are (`tuning/flute`).
const AIR: &LinearCurve = &[(83, 0.14), (86, 0.11)];

/// The concert flute's puff, 5 dB at the start up to B5 and 8 from D6.
const PUFF: &LinearCurve = &[(83, 5.0), (86, 8.0)];

/// The air's share of the puff, falling as the puff grows.
const HIGH_PUFF: &LinearCurve = &[(83, 0.3), (86, 0.1)];

/// How long the breath outlasts the tone, as the recorded notes' by
/// 50–130 ms.
pub(crate) const TAIL: Micros = Micros(70_000);

/// The loudest the breath is against the tone, in dB: the recordings
/// breathe 25–40 dB under up to B6.
const BREATH_CAP: f64 = -25.0;

/// The burst of breath as a note starts: darker noise, 300 Hz to 3 kHz,
/// setting in 40 ms before the tone reaches a tenth of its level and
/// peaking 4 dB over the held breath 20 ms after.
const ONSET: BreathOnset = BreathOnset {
    lead: Micros(40_000),
    peak: 4.0,
    low: 300.0,
    high: 3000.0,
};

/// How long the flute's tone fades out.
pub(crate) const RELEASE: Micros = Micros(80_000);

/// The kinds of flute playing at `hz`, each with its share, adding up to
/// 1, see [`KINDS`]; `alone` by itself if given.
fn kinds_at(hz: f64, alone: Option<FluteKind>) -> Vec<(&'static Kind, f64)> {
    if let Some(alone) = alone {
        return vec![(kind(alone), 1.0)];
    }
    let note = note_of(hz);
    if note <= f64::from(KINDS[0].0) {
        return vec![(kind(KINDS[0].1), 1.0)];
    }
    for i in 1..KINDS.len() {
        let (to, at) = KINDS[i];
        if note >= f64::from(to) {
            continue;
        }
        let (from, before) = KINDS[i - 1];
        if before == at {
            return vec![(kind(at), 1.0)];
        }
        let share = (note - f64::from(from)) / f64::from(to - from);
        return vec![(kind(before), 1.0 - share), (kind(at), share)];
    }
    vec![(kind(KINDS[KINDS.len() - 1].1), 1.0)]
}

/// `value` of the kinds at `hz`, each by its share.
fn mean(hz: f64, value: impl Fn(&Kind) -> f64, alone: Option<FluteKind>) -> f64 {
    kinds_at(hz, alone)
        .into_iter()
        .map(|(kind, share)| share * value(kind))
        .reduce(|a, b| a + b)
        .unwrap_or_default()
}

/// `value` of the kinds at `hz`, each by its share as a power.
fn geometric_mean(hz: f64, value: impl Fn(&Kind) -> f64, alone: Option<FluteKind>) -> f64 {
    kinds_at(hz, alone)
        .into_iter()
        .map(|(kind, share)| value(kind).powf(share))
        .reduce(|a, b| a * b)
        .unwrap_or_default()
}

/// `curve` at `note`.
fn along(note: f64, curve: &LinearCurve) -> f64 {
    if note <= f64::from(curve[0].0) {
        return curve[0].1;
    }
    for i in 1..curve.len() {
        let (to, value) = curve[i];
        if note > f64::from(to) {
            continue;
        }
        let (from, before) = curve[i - 1];
        return before + (value - before) * (note - f64::from(from)) / f64::from(to - from);
    }
    curve[curve.len() - 1].1
}

/// `rows` at `note`: the first harmonic to the sixth and those above.
fn rows_at(note: f64, rows: &PartialRows) -> Vec<f64> {
    (0..7)
        .map(|n| {
            let curve: Vec<(i32, f64)> = rows.iter().map(|&(at, values)| (at, values[n])).collect();
            along(note, &curve)
        })
        .collect()
}

/// `steady` with a vibrato `cents` deep a share of the way to `strong`,
/// the share its depth of a strong one.
fn by_vibrato(cents: f64, steady: f64, strong: f64) -> f64 {
    steady + cents / STRONG_VIBRATO * (strong - steady)
}

/// The flute's vibrato at `hz` when `cents` deep, a strong one as the
/// kinds playing there play it, or `alone`.
fn vibrato_at(hz: f64, cents: f64, alone: Option<FluteKind>) -> Swing {
    Swing {
        from: 0.0,
        cents: cents / STRONG_VIBRATO * mean(hz, |k| k.vibrato_cents, alone),
        rate: mean(hz, |k| k.vibrato_rate, alone),
        delay: VIBRATO_DELAY,
        fade_in: VIBRATO_FADE_IN,
        calms: None,
        tilt: 0.0,
    }
}

/// Harmonics of the flute at `hz`, those of the kinds playing there
/// averaged in dB, or those of `alone`, each played at `emphasis`.
fn harmonics_at(hz: f64, emphasis: f64, alone: Option<FluteKind>) -> Vec<f64> {
    let rows: Vec<(Vec<f64>, f64)> = kinds_at(hz, alone)
        .into_iter()
        .map(|(kind, share)| {
            let mut row = harmonic_curve_at(kind.harmonics, hz);
            emphasise(&mut row, hz, emphasis, kind.strong, kind.gentle);
            (row, share)
        })
        .collect();
    let count = rows.iter().map(|(row, _)| row.len()).max().unwrap_or(0);
    (0..count)
        .map(|n| {
            let db = rows.iter().fold(0.0, |sum, (amplitudes, share)| {
                let amplitude = amplitudes.get(n).copied().unwrap_or(0.0);
                let db = if amplitude > 0.0 {
                    amplitude_db(amplitude)
                } else {
                    SILENT
                };
                sum + share * db
            });
            if db <= SILENT { 0.0 } else { from_db(db) }
        })
        .collect()
}

/// How the flute's harmonics move slowly at `hz` with a vibrato `cents`
/// deep, the same for every kind.
fn pulsing_at(hz: f64, cents: f64) -> PartialPulsing {
    let note = note_of(hz);
    let steady = rows_at(note, STEADY_WANDER);
    let strong = rows_at(note, WANDER);
    PartialPulsing {
        db_per_cent: rows_at(note, SWELL),
        wander: steady
            .iter()
            .zip(&strong)
            .map(|(&steady, &strong)| by_vibrato(cents, steady, strong))
            .collect(),
    }
}

/// Fast flutter of the flute's partials at `hz`.
fn fast_flutter_at(hz: f64) -> FastFlutter {
    let note = note_of(hz);
    let group = |index: usize| {
        let curve: Vec<(i32, f64)> = FAST_FLUTTER
            .iter()
            .map(|&(at, depths)| (at, depths[index]))
            .collect();
        along(note, &curve) / 100.0
    };
    let (second, fourth) = (group(1), group(2));
    FastFlutter {
        depths: vec![group(0), second, second, fourth, fourth, fourth, group(3)],
        low: FLUTTER_LOW,
        high: math::max(
            2.0 * FLUTTER_LOW,
            math::min(FLUTTER_SHARE * hz, along(note, FLUTTER_TOP)),
        ),
    }
}

/// The breath against the tone at `hz`, as heard fitting: 38 dB below the
/// tone at C4 with a strong vibrato and 46 dB without, falling by 3 dB per
/// octave below, growing by up to 16 dB above C6 to B6, a vibrato
/// `cents` deep a share of the way; never above [`BREATH_CAP`].
fn breath_level(hz: f64, cents: f64) -> f64 {
    let heard = 0.5
        * (0.01 + 0.015 * cents / STRONG_VIBRATO)
        * math::min(1.0, hz / 261.63).sqrt()
        * from_db(16.0 * ((note_of(hz) - 84.0) / 11.0).clamp(0.0, 1.0));
    math::min(heard, from_db(BREATH_CAP))
}

/// Breath of the flute at `hz`: from 1 to 3 kHz as the recorded flutes',
/// the bass and alto flute's from lower, the piccolo's from higher, with
/// air up to 10 kHz bursting once per period, with a vibrato `cents`
/// deep; of `alone` if given.
fn breath_at(hz: f64, cents: f64, alone: Option<FluteKind>) -> GatedBreath {
    let note = note_of(hz);
    GatedBreath {
        level: breath_level(hz, cents),
        low_cut: geometric_mean(hz, |k| k.low_cut, alone),
        pulse: LOW_PULSE,
        air: mean(hz, |k| k.air, alone) * along(note, AIR),
        gate: mean(hz, |k| k.ticks, alone) * along(note, TICKS),
        gate_peak: GATE_PEAK,
        gate_width: GATE_WIDTH,
        puff: along(note, PUFF),
        high_puff: along(note, HIGH_PUFF),
        wander: by_vibrato(cents, STEADY_BREATH_WANDER, BREATH_WANDER),
        colour: COLOUR,
        db_per_cent: BREATH_DB_PER_CENT.to_vec(),
        tail: TAIL,
        onset: Some(ONSET),
    }
}

/// The flute's own attack at `hz`, played at `emphasis`, of the kinds playing
/// there or of `alone`: a raised-cosine fade. Up high it is quicker the
/// stronger the note and slower the gentler, but no slower than
/// [`SLOWEST_ATTACK`].
pub(crate) fn attack_at(hz: f64, emphasis: f64, alone: Option<FluteKind>) -> Micros {
    let own = geometric_mean(hz, |k| curve_at(k.speech, hz), alone);
    let by = emphasis::attack(note_of(hz), emphasis);
    let ms = if by > 1.0 {
        math::min(own * by, math::max(own, SLOWEST_ATTACK))
    } else {
        own * by
    };
    Micros((ms * 1000.0).round() as i64)
}

/// How long a gentle note's attack may be made, in ms: a tongued note goes on
/// as one of the flute's own attack once that is over, see
/// [`run::ARTICULATION`].
const SLOWEST_ATTACK: f64 = 380.0;

/// How long after the fundamental the partial at `partial_hz` of a note
/// at `hz` sets in, in seconds: the overtones a little later, those above
/// 1.2 kHz less so.
fn bloom(partial_hz: f64, hz: f64, alone: Option<FluteKind>) -> f64 {
    if partial_hz < 1.5 * hz {
        return 0.0;
    }
    geometric_mean(hz, |k| curve_at(k.bloom, hz), alone) / 1000.0
        * bloom_band(partial_hz, 0.0, 1200.0, 1.0, 2.0)
}

/// The kind `sound` plays alone, if one.
pub(crate) fn alone(sound: FluteSound) -> Option<FluteKind> {
    match sound {
        FluteSound::Blend => None,
        FluteSound::Only(kind) => Some(kind),
    }
}

/// When a note at `hz`, played at `emphasis`, its attack `share` of its own,
/// is heard to start.
pub(crate) fn attack_point(hz: f64, share: f64, alone: Option<FluteKind>, emphasis: f64) -> Micros {
    let attack = attack_at(hz, emphasis, alone).times(share);
    let partials = harmonics_at(hz, emphasis, alone);
    let delays: Vec<f64> = (1..=partials.len())
        .map(|n| bloom(n as f64 * hz, hz, alone) * share)
        .collect();
    let gain = |n: usize, seconds: f64| {
        rise(math::min(1.0, seconds * 1e6 / attack.0.max(1) as f64))
            * bloom_gain(delays[n], seconds)
    };
    attack_point::of_partials(&partials, gain, Micros(1_000_000))
}

/// Appends the flute's note at `hz`, `length` long and 70 ms longer by
/// its breath, to `out` at `rate`, played as `flute` says at `emphasis`, its attack
/// and the delay of its overtones `share` of its own; with `start_only`
/// the start of a longer note, cut at `length` with no release or tail.
/// Returns how many samples it appended.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_note(
    hz: f64,
    length: Micros,
    flute: &Flute,
    emphasis: f64,
    share: f64,
    start_only: bool,
    seed: i64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let start = out.len();
    let alone = alone(flute.sound);
    let cents = vibrato_cents(flute.vibrato);
    let partials = harmonics_at(hz, emphasis, alone);
    let own = attack_at(hz, emphasis, alone);
    let envelopes = bloom_envelopes(
        |partial, f| {
            if share == 1.0 {
                bloom(partial, f, alone)
            } else {
                bloom(partial, f, alone) * share
            }
        },
        hz,
        partials.len(),
        rate,
    );
    let tone = Tone {
        attack: if share == 1.0 { own } else { own.times(share) },
        release: RELEASE,
        flutter: FLUTTER,
        fast_flutter: Some(fast_flutter_at(hz)),
        pulsing: Some(pulsing_at(hz, cents)),
        envelopes: Some(envelopes),
        breath: Some(Breath::Gated(breath_at(hz, cents, alone))),
        vibrato: Some(vibrato_at(hz, cents, alone)),
        seed,
        reference: Some(LEVEL_REFERENCE),
        at_note_loudness: true,
        start_only,
        ..Tone::new(hz, rate, length, &partials)
    };
    synthesize_tone(&tone, &mut scratch.values, out);
    out.len() - start
}

#[cfg(test)]
mod tests;
