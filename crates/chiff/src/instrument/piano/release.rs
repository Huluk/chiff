//! The piano's release: a key let go, its damper falling on the strings as
//! they ring and its action falling back.

use super::body::{KNOCK, diffuse, swell};
use super::{PEAK, RELEASE, Struck, hammer_speed};
use crate::math::note_of;
use crate::renderer::Scratch;
use crate::synth::body::Burst;
use crate::synth::curve::{Curve, curve_at};
use crate::synth::let_go::{Level, Ringing, damping};
use crate::synth::{TAPS, double_rate};
use crate::time::{Micros, samples_for};

/// Seconds in which the damped strings fall by 1/e: the medians by region
/// of the keyboard over the Steinway B and the Kawai grand of VCSL
/// (Versilian Studios, CC0), each partial's fall from 3 to 13 dB below its
/// peak; alike from the first partials to those at 7 kHz. Measured again in
/// `tuning/piano`.
const DAMPED: &Curve = &[
    (24, 0.07),
    (36, 0.062),
    (48, 0.042),
    (60, 0.032),
    (72, 0.026),
    (84, 0.018),
];

/// The highest key with a damper, D♯6: the highest let go in the
/// recordings of both grands is D6 and D♯6, the next ones recorded, E6 and
/// F♯6, have no release. Above it the strings ring on.
const LAST_DAMPER: f64 = 87.0;

/// The action falling back and the damper landing, as two bands of noise and
/// each one's level in dB below the note's first 0.3 s, over its first
/// 30 ms: so that the noise between the partials of a release lies in each
/// octave from 60 Hz to 4 kHz within 5 dB of the medians over both grands
/// and the Knight upright of VCSL from C4 up. In the tenor theirs is up to
/// 12 dB quieter above 500 Hz; above 4 kHz they are louder, some 80 dB below
/// the note.
const ACTION: [(Burst, f64); 2] = [
    (
        Burst {
            lowest: 60.0,
            highest: 500.0,
            fade: Micros(80_000),
        },
        36.0,
    ),
    (
        Burst {
            lowest: 500.0,
            highest: 2000.0,
            fade: Micros(60_000),
        },
        46.0,
    ),
];

/// Sets the noise of the action apart from the knock of the note's start.
const ACTION_SEED: u64 = 0x6461_6d70;

/// The shortest a release is, for the noise of the action to fade.
const SHORTEST: Micros = Micros(300_000);

/// How many times [`DAMPED`] a release lasts: the strings fall by 50 dB.
const FALLS: f64 = 5.8;

/// How long the end of a release fades out.
const FADE: Micros = Micros(100_000);

/// How long strings without a damper ring on at most, fading out over
/// [`UNDAMPED_FADE`] at the end.
const UNDAMPED: Micros = Micros(2_000_000);
const UNDAMPED_FADE: Micros = Micros(1_000_000);

/// How long a note is rendered to find its level: any note rendered as
/// long or longer has the same, as the planner's clips are.
const LEVELLED: Micros = Micros(580_000);

/// How long before the key is let go the synthesis starts: longer than
/// the swell, and than the filters and all-passes take to forget that it
/// starts there.
const BEFORE: Micros = Micros(150_000);

/// Whether the strings of the note at `hz` have a damper.
fn has_damper(hz: f64) -> bool {
    note_of(hz) < LAST_DAMPER + 0.5
}

/// How long the release of the note at `hz` sounds: 300 ms, in the bass up
/// to 406 ms; without a damper 2 s.
pub(crate) fn length(hz: f64) -> Micros {
    if !has_damper(hz) {
        return UNDAMPED;
    }
    let falls = Micros((FALLS * curve_at(DAMPED, hz) * 1e6).round() as i64);
    falls.max(SHORTEST)
}

/// Appends what sounds of the piano's note at `hz`, struck with `emphasis`,
/// with `seed` from `held` on, its key let go there, to `out` at `sample_rate`; returns how many
/// samples it appended.
///
/// The strings, the soundboard and the filters stand at `held` as in the
/// note held longer, so the release goes on from it without a step; from
/// there the damper damps the strings, where there is one, and the action
/// falls back. Levelled as the note rendered for [`LEVELLED`] or longer.
pub(crate) fn render(
    hz: f64,
    emphasis: f64,
    held: Micros,
    seed: u64,
    sample_rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    sound_from(
        hz,
        hammer_speed(emphasis),
        held,
        seed,
        sample_rate,
        true,
        scratch,
        out,
    )
}

/// [`render`] where `let_go`; otherwise the note held on, its end faded as
/// a release's.
#[allow(clippy::too_many_arguments)]
fn sound_from(
    hz: f64,
    speed: f64,
    held: Micros,
    seed: u64,
    sample_rate: u32,
    let_go: bool,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let struck = Struck::of(hz, speed, sample_rate);
    let rate = struck.rate;
    let times = (sample_rate / rate) as usize;
    let full = |sound: Vec<f64>| {
        if times == 2 {
            double_rate(&sound)
        } else {
            sound
        }
    };
    let (note, knock) = struck.sound(hz, LEVELLED, seed);
    let actions = ACTION.map(|(burst, level)| {
        let seed = seed ^ ACTION_SEED ^ burst.lowest.to_bits();
        burst.noise(&note, hz, seed, rate, level)
    });
    let level = Level::of(full(note), sample_rate, RELEASE, PEAK, scratch);

    let count = samples_for(length(hz), sample_rate) as usize;
    let at = samples_for(held, sample_rate) as usize;
    // Damped a little after `at`, where the interpolation to the full rate
    // no longer reaches back before it.
    let damped = at.div_ceil(times) + TAPS;
    let from = (at / times).saturating_sub(samples_for(BEFORE, rate) as usize);
    let until = (at + count).div_ceil(times) + TAPS;
    let seconds = if let_go && has_damper(hz) {
        curve_at(DAMPED, hz)
    } else {
        f64::INFINITY
    };
    let (from, mut sound) = ringing_on(&struck, from, until, damped, damping(seconds, rate));
    diffuse(&mut sound, hz, rate);
    if from == 0 {
        swell(&mut sound, hz, rate);
    }
    let knocks = KNOCK.unlevelled(until, hz, seed, rate);
    for (value, &noise) in sound.iter_mut().zip(knocks.iter().skip(from)) {
        *value += knock * noise;
    }
    for (noise, gain) in actions.iter().filter(|_| let_go) {
        for (value, &noise) in sound[damped - from..].iter_mut().zip(noise) {
            *value += gain * noise;
        }
    }
    let sound = full(sound);
    let start = at - times * from;
    let fade = if has_damper(hz) { FADE } else { UNDAMPED_FADE };
    let fade = samples_for(fade, sample_rate) as usize;
    level.finish(&sound[start..start + count], fade, out);
    count
}

/// What the soundboard radiates of `struck` from sample `from` up to
/// `until`, its strings falling by the factor `damping` per sample faster
/// from `damped` on; and the sample it starts from, 0 where `from` lies
/// under the hammer.
fn ringing_on(
    struck: &Struck,
    from: usize,
    until: usize,
    damped: usize,
    damping: f64,
) -> (usize, Vec<f64>) {
    let board = &struck.soundboard;
    let (free, mut bridge) = Ringing::struck(&struck.strings, &struck.force, board, struck.rate);
    let contact = bridge.len();
    let damped = damped.saturating_sub(contact);
    if from < contact {
        bridge.extend(free.force(0, until.saturating_sub(contact), damped, damping));
        bridge.truncate(until);
        return (0, board.radiate(&bridge));
    }
    let start = from - contact;
    let force = free.force(start, until - from, damped, damping);
    (
        from,
        board.radiate_from(&force, &free.board_before(board, start)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Instrument, MAX_RELEASE, Note, Piano, Renderer, Sound};

    fn note(hz: f64, length: Micros, seed: u64) -> Note {
        struck(0.0, hz, length, seed)
    }

    fn struck(emphasis: f64, hz: f64, length: Micros, seed: u64) -> Note {
        let note = Note::new(Instrument::Piano(Piano::default()), hz, length);
        note.seed(seed).emphasis(emphasis)
    }

    /// The release starts as the note, held on, goes on: at every pitch,
    /// rate and time, from under the hammer to where the strings have all
    /// but died away.
    #[test]
    fn goes_on_from_the_note() {
        for (rate, hz, seed, emphasis) in [
            (48_000, 27.5, 0, 0.0),
            (48_000, 65.406, 3, 0.0),
            (48_000, 65.406, 3, -1.0),
            (44_100, 261.626, 0, 0.0),
            (44_101, 440.0, 1, 0.0),
            (44_101, 440.0, 1, 1.0),
            (22_050, 440.0, 0, 0.0),
            (48_000, 1046.502, 0, 0.0),
            (48_000, 3520.0, 0, 0.0),
            (96_000, 180.0, 9, 0.0),
        ] {
            let mut renderer = Renderer::new(rate).unwrap();
            let long = struck(emphasis, hz, Micros(7_700_000), seed);
            let long = renderer.render(&Sound::Note(long)).unwrap().samples;
            let mut scratch = Scratch::default();
            for held in [
                21, 1_000, 9_900, 12_345, 45_678, 160_001, 299_999, 1_000_000, 5_500_000,
            ] {
                let held = Micros(held);
                let at = samples_for(held, rate) as usize;
                let mut on = Vec::new();
                sound_from(
                    hz,
                    hammer_speed(emphasis),
                    held,
                    seed,
                    rate,
                    false,
                    &mut scratch,
                    &mut on,
                );
                let fade = if has_damper(hz) { FADE } else { UNDAMPED_FADE };
                let unfaded = on.len() - samples_for(fade, rate) as usize;
                for (i, (&on, &long)) in on.iter().zip(&long[at..]).take(unfaded).enumerate() {
                    assert!(
                        (on - long).abs() < 2e-7,
                        "{hz} Hz at {rate}, {held:?}: {on} for {long} at {i}"
                    );
                }
                let release = renderer.render(&Sound::Release(struck(emphasis, hz, held, seed)));
                let release = release.unwrap().samples;
                assert_eq!(release.len(), on.len());
                // The action's noise rises within 1 ms.
                assert!((release[0] - long[at]).abs() < 2e-4, "{hz} {held:?}");
            }
        }
    }

    /// Damped strings and undamped ones die away within the limit; those
    /// above the last damper ring longer.
    #[test]
    fn dies_away_within_the_limit() {
        let mut renderer = Renderer::new(48_000).unwrap();
        let peak = |s: &[f32]| s.iter().fold(0.0f32, |a, &b| a.max(b.abs()));
        for key in [21, 36, 60, 87, 88, 108] {
            let hz = crate::__hz_of_note(f64::from(key));
            assert_eq!(length(hz) > Micros(500_000), key > 87, "{key}");
            assert!(length(hz) <= MAX_RELEASE, "{key}");
            let release = renderer.render(&Sound::Release(note(hz, Micros(100_000), 0)));
            let release = release.unwrap().samples;
            assert_eq!(release.last(), Some(&0.0));
            let end = &release[release.len() - 2_400..];
            assert!(peak(end) < 0.02 * peak(&release), "{key}");
        }
    }
}
