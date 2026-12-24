//! The harp, a concert harp (Tontreffer's `synth/harp.dart`) or a folk harp:
//! a string plucked by a fingertip, alone or rolled in a chord, at note
//! loudness.

mod concert;
mod folk;

use crate::instrument::{Harp, HarpKind};
use crate::renderer::Scratch;
use crate::signal::from_db;
use crate::sound::{Chord, Direction, pitch_order};
use crate::synth::curve::{Curve, duration_at};
use crate::synth::loudness::with_note_loudness;
use crate::synth::modal_string::HIGHEST_PARTIAL;
use crate::synth::plucked::{
    FingerPluck, PluckedModel, PluckedNote, keeps_a_partial, synthesize_plucked,
};
use crate::synth::render_rate;
use crate::time::Micros;

/// What tells the kinds of harp apart: its strings, and how long each takes
/// in ms to slip off the fingertip.
struct Kind {
    strings: &'static PluckedModel,
    releases: &'static Curve,
}

fn kind(harp: &Harp) -> Kind {
    match harp.kind {
        HarpKind::Concert => Kind {
            strings: &concert::STRINGS,
            releases: concert::RELEASES,
        },
        HarpKind::Folk => Kind {
            strings: &folk::STRINGS,
            releases: folk::RELEASES,
        },
    }
}

/// The lowest pitch the harp cannot render at `rate`: its string keeps no
/// partial at or above [`HIGHEST_PARTIAL`] of the rate it renders at
/// ([`render_rate`]).
pub(crate) fn pitch_limit(rate: u32) -> f64 {
    HIGHEST_PARTIAL * f64::from(render_rate(rate))
}

/// Whether `harp` renders `hz` at `rate`: below [`pitch_limit`], with
/// its string's first partial below it too, as the string counts it.
pub(crate) fn renders(harp: &Harp, hz: f64, rate: u32) -> bool {
    (1.0..pitch_limit(rate)).contains(&hz) && keeps_a_partial(hz, rate, kind(harp).strings)
}

/// Appends `harp`'s string at `hz`, `length` long, to `out` at
/// `rate`; returns how many samples it appended.
pub(crate) fn render_note(
    harp: &Harp,
    hz: f64,
    length: Micros,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let kind = kind(harp);
    let string = string(&kind, hz, Micros(0), 1.0);
    render(&kind, &[string], length, rate, scratch, out)
}

/// Appends `chord`, checked, of `harp`'s strings, each starting at its
/// offset in `starts`, to `out` at `rate`; the strings equal in pitch to the
/// accented one, if any, plucked stronger. The strings sound in pitch order,
/// whatever the order of the chord's. Returns how many samples it appended.
pub(crate) fn render_chord(
    harp: &Harp,
    chord: &Chord,
    starts: &[Micros],
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let kind = kind(harp);
    let hz = &chord.hz;
    let strings: Vec<PluckedNote> = pitch_order(hz)
        .into_iter()
        .map(|i| {
            let gain = match &chord.accent {
                // parity: 13
                Some(accent) if hz[i] == hz[accent.index] => from_db(accent.boost_db),
                _ => 1.0,
            };
            string(&kind, hz[i], starts[i], gain)
        })
        .collect();
    render(&kind, &strings, chord.length, rate, scratch, out)
}

/// When each string at `hz` starts as a harpist rolls them in
/// `direction`, one per string in the order of `hz`, each timed by its
/// place in pitch order: one finger after another, [`ROLL_GAP`] apart,
/// each early or late by [`ROLL_UNEVENNESS`] at its place in the roll.
/// Falling, the highest string takes the first place.
pub(crate) fn natural_offsets(hz: &[f64], direction: Direction) -> Vec<Micros> {
    // parity: 11
    let count = hz.len();
    let at = |place: usize| {
        let uneven = ROLL_UNEVENNESS[place % ROLL_UNEVENNESS.len()];
        Micros(place as i64 * ROLL_GAP.0 + uneven * 1000)
    };
    let places: Vec<Micros> = (0..count)
        .map(|i| match direction {
            Direction::Rising => at(i),
            Direction::Falling => at(count - 1 - i),
        })
        .collect();
    let mut offsets = vec![Micros(0); count];
    for (place, i) in pitch_order(hz).into_iter().enumerate() {
        offsets[i] = places[place];
    }
    offsets
}

fn render(
    kind: &Kind,
    strings: &[PluckedNote],
    length: Micros,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let start = out.len();
    synthesize_plucked(strings, rate, kind.strings, length, out);
    with_note_loudness(&mut out[start..], rate, &mut scratch.values);
    out.len() - start
}

/// The string at `hz` plucked at `start` by a fingertip with `gain`: it
/// slips off the finger over the `releases` of `kind`, after its touch rustles
/// 30 dB below it, as the recordings rustle 25–30 dB below their loudest
/// before the note sets in.
fn string(kind: &Kind, hz: f64, start: Micros, gain: f64) -> PluckedNote {
    PluckedNote {
        frequency: hz,
        start,
        excitation: FingerPluck {
            touch: Micros(15_000),
            release: duration_at(kind.releases, hz),
            touch_level: 30.0,
            gain,
        },
    }
}

/// Time from one string to the next as a harpist rolls a chord upwards. A
/// guess: no recording of rolled chords was found to measure. A finger
/// plucks each string, slower than a pick sweeps across a guitar's (7–13
/// ms), so a chord of five notes takes about 0.14 s.
const ROLL_GAP: Micros = Micros(35_000);

/// How many ms each string of a roll comes early or late, by its place, so
/// that the roll does not sound mechanical.
const ROLL_UNEVENNESS: [i64; 8] = [0, 4, -3, 5, -2, 3, -4, 2];

#[cfg(test)]
mod tests {
    use crate::{
        Accent, Chord, Direction, Error, Harp, HarpKind, Instrument, Micros, Note, Renderer, Sound,
        Spread,
    };

    #[test]
    fn renders_pitches_up_to_its_limit() {
        let harp = || Instrument::Harp(Harp::default());
        for (rate, limit) in [(22_050, 9922.5), (48_000, 10_800.0)] {
            let below = f64::next_down(limit);
            let mut renderer = Renderer::new(rate).unwrap();
            let mut render = |hz: f64| {
                let note = Sound::Note(Note::new(harp(), hz, Micros(20_000)));
                let chord = Sound::Chord(Chord::new(harp(), vec![220.0, hz], Micros(50_000)));
                (renderer.render(&note), renderer.render(&chord))
            };
            let (note, chord) = render(below);
            assert!(note.is_ok() && chord.is_ok(), "{rate}");
            assert_eq!(
                render(limit),
                (
                    Err(Error::InvalidPitch {
                        hz: limit,
                        at: None
                    }),
                    Err(Error::InvalidPitch {
                        hz: limit,
                        at: Some(1)
                    })
                ),
                "{rate}"
            );
        }
    }

    #[test]
    fn refuses_or_renders_every_pitch_around_its_limit() {
        let harp = || Instrument::Harp(Harp::default());
        let rates = (8_000..=192_000)
            .step_by(1_009)
            .chain([8_034, 9_297, 11_016, 22_032, 44_064, 96_911, 192_000]);
        for rate in rates {
            let mut renderer = Renderer::new(rate).unwrap();
            let limit = super::pitch_limit(rate);
            for hz in [f64::next_down(limit), limit, f64::next_up(limit)] {
                let note = Sound::Note(Note::new(harp(), hz, Micros(20_000)));
                let chord = Sound::Chord(Chord::new(harp(), vec![220.0, hz], Micros(50_000)));
                for (sound, at) in [(note, None), (chord, Some(1))] {
                    match renderer.render(&sound) {
                        Ok(_) => {}
                        Err(error) => assert_eq!(error, Error::InvalidPitch { hz, at }, "{rate}"),
                    }
                }
            }
        }
    }

    #[test]
    fn ends_at_its_length() {
        let render = |rate, length| {
            let note = Note::new(Instrument::Harp(Harp::default()), 440.0, Micros(length));
            Renderer::new(rate)
                .unwrap()
                .render(&Sound::Note(note))
                .unwrap()
                .samples
        };
        let held = render(48_000, 500_000);
        assert_eq!(held.len(), 24_000);
        assert_eq!(held.last(), Some(&0.0));
        assert_eq!(render(44_100, 10_000).len(), 440);
    }

    #[test]
    fn knocks_only_the_folk_harp() {
        // Below its fundamental a string is silent; the body is not.
        let below = |kind| {
            let harp = Instrument::Harp(Harp::default().kind(kind));
            let note = Note::new(harp, 1760.0, Micros(300_000));
            let samples = Renderer::new(48_000)
                .unwrap()
                .render(&Sound::Note(note))
                .unwrap()
                .samples;
            let part = |hz: f64| {
                let sum = |f: fn(f64) -> f64| -> f64 {
                    let turn = core::f64::consts::TAU * hz / 48_000.0;
                    let from = samples.iter().enumerate().skip(1_000).take(4_800);
                    from.map(|(i, &s)| f64::from(s) * f(turn * i as f64)).sum()
                };
                sum(f64::sin).hypot(sum(f64::cos))
            };
            part(670.0) / part(1760.0)
        };
        let (concert, folk) = (below(HarpKind::Concert), below(HarpKind::Folk));
        assert!(folk > 0.01 && folk < 0.2, "{folk}");
        assert!(concert < folk / 4.0, "{concert} {folk}");
    }

    #[test]
    fn renders_a_chord_of_no_pitches_as_silence() {
        let render = |hz: Vec<f64>| {
            let chord = Chord::new(Instrument::Harp(Harp::default()), hz, Micros(10_000));
            Renderer::new(44_100)
                .unwrap()
                .render(&Sound::Chord(chord))
                .unwrap()
                .samples
        };
        let silence = render(vec![]);
        assert_eq!(silence.len(), render(vec![440.0]).len());
        assert!(!silence.is_empty() && silence.iter().all(|&s| s == 0.0));
    }

    #[test]
    fn sounds_any_order_by_pitch() {
        let harp = || Instrument::Harp(Harp::default());
        let ms = |ms: &[i64]| ms.iter().map(|&m| Micros(m * 1000)).collect::<Vec<_>>();
        let render = |hz: &[f64], accent: usize, spread: Spread, direction| {
            let chord = Chord::new(harp(), hz.to_vec(), Micros(200_000))
                .accent(Accent::new(accent, 6.0))
                .spread(spread)
                .direction(direction);
            Renderer::new(44_100)
                .unwrap()
                .render(&Sound::Chord(chord))
                .unwrap()
        };
        let sorted = [220.0, 277.0, 330.0, 440.0];
        let shuffled = [330.0, 220.0, 440.0, 277.0];
        for direction in [Direction::Rising, Direction::Falling] {
            assert_eq!(
                render(&shuffled, 2, Spread::Natural, direction),
                render(&sorted, 3, Spread::Natural, direction),
            );
        }
        assert_eq!(
            render(
                &shuffled,
                0,
                Spread::Offsets(ms(&[30, 0, 5, 60])),
                Direction::Rising
            ),
            render(
                &sorted,
                2,
                Spread::Offsets(ms(&[0, 60, 30, 5])),
                Direction::Rising
            ),
        );
        assert_eq!(
            render(
                &[330.0, 220.0, 330.0],
                0,
                Spread::Offsets(ms(&[0, 10, 20])),
                Direction::Rising
            ),
            render(
                &[220.0, 330.0, 330.0],
                1,
                Spread::Offsets(ms(&[10, 0, 20])),
                Direction::Rising
            ),
        );
    }
}
