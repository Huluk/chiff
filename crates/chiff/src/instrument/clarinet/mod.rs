//! The clarinet: Tontreffer's `synth/clarinet.dart` as
//! `Instrument.clarinet` plays it (`tone/instrument_sound.dart`), an
//! additive tone of a B♭ clarinet, a bass clarinet's below D3, with its
//! breath, at note loudness; and, not from Tontreffer, the bass and
//! the B♭ clarinet alone. Its runs are in [`run`].

use crate::instrument::{ClarinetKind, ClarinetSound};
use crate::math::{self, note_of};
use crate::renderer::Scratch;
use crate::signal::from_db;
use crate::synth::additive::{
    Breath, FormantBreath, Tone, bloom_band, bloom_envelopes, bloom_gain, synthesize_tone,
};
use crate::synth::attack_point;
use crate::synth::curve::{Curve, HarmonicCurve, curve_at, duration_at, harmonic_curve_at};
use crate::synth::emphasis::{Change, emphasise};
use crate::synth::formant::Formant;
use crate::synth::loudness::LEVEL_REFERENCE;
use crate::synth::rise;
use crate::time::Micros;

mod emphasis;
pub(crate) mod run;
#[cfg(feature = "tuning")]
pub(crate) mod tuning;

/// How a clarinet sounds: its harmonics in dB by note, its attack
/// (`speech`) and the delay of its middle partials (`bloom`) in ms by
/// note, the highest Hz by note of the partials fully delayed, how many
/// times Tontreffer's its breath is by note, by how many dB more it starts,
/// the note above which it breathes only from below the note up, and what an
/// emphasis of 1 and of -1 add to its harmonics.
struct Kind {
    harmonics: &'static HarmonicCurve,
    speech: &'static Curve,
    bloom: &'static Curve,
    bloom_top: &'static Curve,
    breath: &'static Curve,
    puff: f64,
    breath_cut_above: f64,
    strong: &'static Change,
    gentle: &'static Change,
}

/// The B♭ clarinet, a bass clarinet's below D3: Tontreffer's clarinet but
/// for its breath.
const BLEND: Kind = Kind {
    harmonics: HARMONICS,
    speech: SPEECH,
    bloom: BLOOM_DELAY,
    bloom_top: BLOOM_TOP,
    breath: &[(44, BASS_BREATH), (50, B_FLAT_BREATH)],
    puff: 3.0,
    breath_cut_above: f64::NEG_INFINITY,
    strong: emphasis::STRONG,
    gentle: emphasis::GENTLE,
};

/// The B♭ clarinet alone, held below D3.
const B_FLAT: Kind = Kind {
    harmonics: HARMONICS.split_at(2).1,
    breath: &[(50, B_FLAT_BREATH)],
    strong: emphasis::STRONG.split_at(2).1,
    gentle: emphasis::GENTLE.split_at(2).1,
    ..BLEND
};

/// The bass clarinet alone, as in [`BLEND`] up to G♯2.
const BASS: Kind = Kind {
    harmonics: BASS_HARMONICS,
    speech: BASS_SPEECH,
    bloom: BASS_BLOOM_DELAY,
    bloom_top: BASS_BLOOM_TOP,
    breath: &[(44, BASS_BREATH)],
    strong: emphasis::BASS_STRONG,
    gentle: emphasis::BASS_GENTLE,
    ..BLEND
};

fn kind(sound: ClarinetSound) -> &'static Kind {
    match sound {
        ClarinetSound::Blend => &BLEND,
        ClarinetSound::Only(ClarinetKind::Bass) => &BASS,
        ClarinetSound::Only(ClarinetKind::BFlat) => &B_FLAT,
    }
}

/// Harmonics of a B♭ clarinet, fitted to the University of Iowa
/// recordings (mf): up to A4 the odd ones strong and the even ones
/// 20–40 dB below, as in a cylindrical bore, with partials up to the
/// twenty-eighth in the lowest notes; above, the second and fourth catch
/// up and ever fewer sound, until from G6 on the second nearly matches
/// the first and the upper ones return, 20–40 dB below. Below D3, the B♭
/// clarinet's lowest note, a bass clarinet's (Iowa, mf), whose low notes
/// keep the odd harmonics strong and buzz up to the fortieth at D2,
/// 12–33 dB below, and up to the seventieth at G♯2, 7 kHz, 13–55 dB
/// below: fully from G♯2 down and held below C2, blending into the B♭
/// clarinet up to D3. Each the median of the recorded notes within about
/// two semitones, in dB against the loudest, of those that found the
/// partial if at least half of them did, from 0.4 to 1 s after the onset,
/// where the tone has built up; held above A♯6 up to C7, as recorded to
/// B6.
const HARMONICS: &HarmonicCurve = &[
    (
        38,
        &[
            -4.0, -39.0, 0.0, -33.0, -6.0, -32.0, -5.0, -28.0, -8.0, -25.0, -13.0, -17.0, -14.0,
            -20.0, -17.0, -23.0, -15.0, -19.0, -12.0, -13.0, -14.0, -13.0, -16.0, -15.0, -19.0,
            -16.0, -22.0, -14.0, -26.0, -15.0, -22.0, -16.0, -23.0, -20.0, -22.0, -26.0, -25.0,
            -31.0, -30.0, -33.0, -34.0, -35.0, -35.0, -32.0, -36.0, -35.0, -35.0, -37.0, -34.0,
            -41.0, -38.0, -40.0, -40.0, -40.0, -40.0, -42.0, -44.0, -38.0, -44.0, -39.0, -49.0,
            -40.0, -43.0, -40.0, -44.0, -42.0, -40.0, -46.0, -42.0, -47.0, -42.0, -39.0, -44.0,
            -50.0, -47.0, -48.0, -48.0, -50.0, -50.0, -50.0, -54.0, -51.0, -49.0,
        ],
    ),
    (
        44,
        &[
            -3.0, -34.0, 0.0, -35.0, -7.0, -39.0, -9.0, -36.0, -14.0, -24.0, -16.0, -19.0, -13.0,
            -16.0, -13.0, -17.0, -15.0, -22.0, -21.0, -16.0, -24.0, -16.0, -27.0, -16.0, -24.0,
            -20.0, -24.0, -35.0, -31.0, -33.0, -37.0, -38.0, -38.0, -43.0, -38.0, -40.0, -39.0,
            -43.0, -40.0, -47.0, -44.0, -44.0, -44.0, -45.0, -47.0, -46.0, -41.0, -41.0, -38.0,
            -44.0, -41.0, -45.0, -40.0, -40.0, -42.0, -42.0, -43.0, -50.0, -52.0, -45.0, -52.0,
            -52.0, -50.0, -53.0, -57.0, -57.0, -56.0, -56.0, -55.0, -55.0, -54.0,
        ],
    ),
    (
        50,
        &[
            0.0, -30.0, -6.0, -24.0, -6.0, -24.0, -7.0, -21.0, -28.0, -30.0, -29.0, -36.0, -40.0,
            -32.0, -23.0, -26.0, -24.0, -34.0, -27.0, -35.0, -36.0, -39.0, -38.0, -47.0, -41.0,
            -40.0, -47.0, -48.0, -49.0,
        ],
    ),
    (
        55,
        &[
            0.0, -38.0, -1.0, -27.0, -5.0, -24.0, -22.0, -29.0, -26.0, -28.0, -30.0, -29.0, -36.0,
            -33.0, -41.0, -41.0, -41.0, -39.0, -40.0, -42.0, -47.0, -51.0, -47.0, -55.0, -51.0,
            -52.0, -58.0, -51.0,
        ],
    ),
    (
        60,
        &[
            0.0, -40.0, -2.0, -24.0, -15.0, -23.0, -27.0, -35.0, -33.0, -31.0, -31.0, -41.0, -39.0,
            -41.0, -47.0, -49.0, -53.0, -59.0, -53.0, -59.0, -54.0, -54.0,
        ],
    ),
    (
        65,
        &[
            0.0, -31.0, -3.0, -22.0, -22.0, -47.0, -28.0, -34.0, -40.0, -48.0, -47.0, -53.0,
        ],
    ),
    (
        69,
        &[
            0.0, -16.0, -10.0, -25.0, -26.0, -28.0, -31.0, -48.0, -53.0, -54.0, -51.0,
        ],
    ),
    (
        74,
        &[0.0, -20.0, -18.0, -30.0, -28.0, -34.0, -43.0, -47.0, -53.0],
    ),
    (79, &[0.0, -15.0, -16.0, -25.0, -37.0, -45.0, -47.0, -50.0]),
    (
        84,
        &[
            0.0, -15.0, -17.0, -28.0, -40.0, -44.0, -48.0, -46.0, -51.0, -54.0, -52.0,
        ],
    ),
    (
        89,
        &[
            0.0, -8.0, -34.0, -40.0, -42.0, -43.0, -49.0, -54.0, -49.0, -49.0, -54.0,
        ],
    ),
    (
        94,
        &[
            0.0, -6.0, -19.0, -21.0, -32.0, -28.0, -35.0, -35.0, -41.0, -38.0, -42.0,
        ],
    ),
];

/// The clarinet's attack in ms by note: raised-cosine fades that rise
/// from 10 to 90 % as the Iowa recordings (mf) do, in the median of each
/// fourth, about 200 ms at C2–F2, 130 at F♯2–B2 (bass clarinet), 110–130
/// at D3–B3, 60–100 at C4–B5 and 25 from C6 on (B♭ clarinet).
const SPEECH: &Curve = &[
    (36, 330.0),
    (46, 220.0),
    (57, 190.0),
    (64, 130.0),
    (76, 110.0),
    (82, 90.0),
    (88, 45.0),
];

/// Delay of the clarinet's middle partials in ms by note, see [`bloom`].
const BLOOM_DELAY: &Curve = &[
    (36, 170.0),
    (46, 85.0),
    (53, 60.0),
    (59, 50.0),
    (66, 40.0),
    (75, 25.0),
    (88, 12.0),
];

/// The middle partials reach up to here in Hz, by note.
const BLOOM_TOP: &Curve = &[(60, 2200.0)];

/// Harmonics of a bass clarinet over its whole range, fitted to the
/// University of Iowa recordings (mf) in `tuning/clarinet`, as
/// [`HARMONICS`] were: up to G♯2 the same; above, some 10 dB brighter from
/// 2 kHz up than the B♭ clarinet at the same pitch, its even harmonics
/// catching up from A4 on, until at A♯5 the first three are alike. Held
/// above A♯5.
const BASS_HARMONICS: &HarmonicCurve = &[
    HARMONICS[0],
    HARMONICS[1],
    (
        49,
        &[
            0.0, -38.0, -7.0, -44.0, -8.0, -27.0, -10.0, -26.0, -13.0, -24.0, -10.0, -21.0, -13.0,
            -20.0, -18.0, -19.0, -22.0, -18.0, -25.0, -21.0, -34.0, -33.0, -35.0, -36.0, -42.0,
            -37.0, -43.0, -35.0, -43.0, -40.0, -40.0, -43.0, -39.0, -44.0, -37.0, -41.0, -36.0,
            -42.0, -38.0, -38.0, -48.0, -35.0, -41.0, -42.0, -46.0, -46.0, -43.0, -53.0, -50.0,
            -54.0,
        ],
    ),
    (
        54,
        &[
            0.0, -40.0, -8.0, -28.0, -9.0, -34.0, -11.0, -20.0, -12.0, -31.0, -18.0, -26.0, -21.0,
            -18.0, -26.0, -25.0, -41.0, -33.0, -45.0, -34.0, -38.0, -37.0, -36.0, -41.0, -36.0,
            -43.0, -38.0, -34.0, -32.0, -42.0, -36.0, -43.0, -35.0, -43.0, -39.0, -45.0, -44.0,
        ],
    ),
    (
        59,
        &[
            0.0, -36.0, -8.0, -23.0, -14.0, -20.0, -15.0, -18.0, -20.0, -18.0, -29.0, -34.0, -41.0,
            -42.0, -40.0, -39.0, -41.0, -39.0, -41.0, -37.0, -38.0, -37.0, -43.0, -40.0, -48.0,
            -51.0,
        ],
    ),
    (
        64,
        &[
            0.0, -32.0, -15.0, -22.0, -14.0, -25.0, -23.0, -24.0, -27.0, -38.0, -42.0, -41.0,
            -43.0, -44.0, -47.0, -41.0, -44.0, -41.0, -50.0, -49.0,
        ],
    ),
    (
        69,
        &[
            0.0, -18.0, -5.0, -20.0, -16.0, -14.0, -25.0, -38.0, -35.0, -38.0, -34.0, -37.0, -37.0,
            -38.0, -46.0, -53.0, -55.0, -55.0, -55.0, -55.0, -49.0, -50.0, -52.0,
        ],
    ),
    (
        74,
        &[
            0.0, -17.0, -6.0, -15.0, -15.0, -29.0, -33.0, -33.0, -31.0, -32.0, -35.0, -53.0, -55.0,
            -51.0, -47.0, -50.0, -47.0, -45.0, -55.0, -52.0, -49.0, -55.0, -50.0, -54.0,
        ],
    ),
    (
        79,
        &[
            0.0, -1.0, -2.0, -18.0, -25.0, -28.0, -31.0, -35.0, -40.0, -49.0, -47.0, -45.0, -42.0,
            -48.0, -43.0, -47.0, -53.0, -48.0, -55.0, -49.0, -52.0, -51.0, -52.0,
        ],
    ),
    (
        82,
        &[
            -1.0, 0.0, -1.0, -18.0, -26.0, -22.0, -30.0, -41.0, -27.0, -36.0, -39.0, -38.0, -42.0,
            -40.0, -41.0, -48.0, -53.0, -46.0, -45.0, -43.0, -46.0,
        ],
    ),
];

/// The bass clarinet's attack in ms by note, as [`SPEECH`] up to A♯2;
/// above, it speaks sooner than the B♭ clarinet, in about 80 ms from 10 to
/// 90 % at C♯3–A4, 50 at D5 and 25 from G5 on.
const BASS_SPEECH: &Curve = &[
    (36, 330.0),
    (46, 220.0),
    (52, 130.0),
    (66, 120.0),
    (74, 80.0),
    (80, 40.0),
];

/// The delay of the bass clarinet's middle partials in ms by note, as
/// [`BLOOM_DELAY`] up to D♯5; above, they set in almost with the
/// fundamental.
const BASS_BLOOM_DELAY: &Curve = &[
    (36, 170.0),
    (46, 85.0),
    (53, 60.0),
    (59, 50.0),
    (66, 40.0),
    (75, 25.0),
    (80, 8.0),
];

/// From F♯3 on, all of the bass clarinet's upper partials set in late, not
/// the middle ones alone.
const BASS_BLOOM_TOP: &Curve = &[(46, 2200.0), (54, 7000.0)];

/// How much the harmonics waver in level a few times a second.
const FLUTTER: f64 = 0.06;

/// How long the clarinet's tone fades out, its breath with it.
pub(crate) const RELEASE: Micros = Micros(60_000);

/// The one formant of the breath: 2.5 kHz, 3 kHz wide.
const FORMANTS: &[Formant] = &[Formant {
    hz: 2500.0,
    bandwidth: 3000.0,
}];

/// The breath of the B♭ clarinet, 7 dB above Tontreffer's, and of the bass
/// clarinet, 14 dB above: as recorded from B4 up on the B♭ clarinet, 8 dB
/// below the recordings on its lower notes and on the bass clarinet, where
/// all of it hisses.
const B_FLAT_BREATH: f64 = 2.24;
const BASS_BREATH: f64 = 5.01;

/// Breath of `kind` at `hz`, steady, a little stronger as the tongue
/// releases the reed, and only from below the note up: Tontreffer's, 50 dB
/// below the tone and from F6 to A♯6 growing by 8 dB, as the recorded notes
/// do there between their fuller partials, times the kind's.
fn breath_at(hz: f64, kind: &Kind) -> FormantBreath<'static> {
    let note = note_of(hz);
    FormantBreath {
        level: 0.003
            * from_db(8.0 * ((note - 89.0) / 5.0).clamp(0.0, 1.0))
            * curve_at(kind.breath, hz),
        formants: FORMANTS,
        pulse: 0.0,
        puff: kind.puff,
        lowest: (note > kind.breath_cut_above).then_some(0.7 * hz),
        step_formants: None,
        sigh: None,
    }
}

/// The own attack at `hz` of the clarinet `sound` says: a raised-cosine
/// fade.
pub(crate) fn attack_at(hz: f64, sound: ClarinetSound) -> Micros {
    duration_at(kind(sound).speech, hz)
}

/// How the clarinet's tone builds up, the delay in seconds of the partial
/// at `partial_hz` of a note at `hz`: the fundamental, the second partial
/// and those above about 3 kHz first, those from 500 Hz to 2.2 kHz later,
/// and those between in part. In the Iowa recordings (mf), the middle
/// partials reach a tenth of their level 50–95 ms after the fundamental in
/// the bass, 35–45 around F3, 25 around F4 and 15 around F5, in the median
/// by register and band; these delays, before each partial rises over as
/// long again, give about the same.
fn bloom(partial_hz: f64, hz: f64, kind: &Kind) -> f64 {
    if partial_hz < 2.5 * hz {
        return 0.0;
    }
    let top = curve_at(kind.bloom_top, hz);
    curve_at(kind.bloom, hz) / 1000.0 * bloom_band(partial_hz, 500.0, top, 1.2, 0.5)
}

/// When a note at `hz`, played at `emphasis`, its attack `share` of its own,
/// is heard to start.
pub(crate) fn attack_point(hz: f64, share: f64, sound: ClarinetSound, emphasis: f64) -> Micros {
    let kind = kind(sound);
    let attack = attack_at(hz, sound).times(share);
    let partials = partials_at(hz, emphasis, kind);
    let delays: Vec<f64> = (1..=partials.len())
        .map(|n| bloom(n as f64 * hz, hz, kind) * share)
        .collect();
    let gain = |n: usize, seconds: f64| {
        rise(math::min(1.0, seconds * 1e6 / attack.0.max(1) as f64))
            * bloom_gain(delays[n], seconds)
    };
    attack_point::of_partials(&partials, gain, Micros(1_000_000))
}

/// The partials of a note at `hz` of `kind`, played at `emphasis`.
fn partials_at(hz: f64, emphasis: f64, kind: &Kind) -> Vec<f64> {
    let mut partials = harmonic_curve_at(kind.harmonics, hz);
    emphasise(&mut partials, hz, emphasis, kind.strong, kind.gentle);
    partials
}

/// Appends the clarinet's note at `hz`, `length` long, to `out` at
/// `rate`, by the kinds `sound` says, played at `emphasis`, its attack and the delay of its
/// partials `share` of its own; with `start_only` the start of a longer
/// note, cut at `length` with no release. Returns how many samples it
/// appended.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_note(
    hz: f64,
    length: Micros,
    sound: ClarinetSound,
    emphasis: f64,
    share: f64,
    start_only: bool,
    seed: i64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let start = out.len();
    let kind = kind(sound);
    let partials = partials_at(hz, emphasis, kind);
    let own = attack_at(hz, sound);
    let envelopes = bloom_envelopes(
        |partial, f| {
            if share == 1.0 {
                bloom(partial, f, kind)
            } else {
                bloom(partial, f, kind) * share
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
        envelopes: Some(envelopes),
        breath: Some(Breath::Formant(breath_at(hz, kind))),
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
