//! The harp, a concert harp (Tontreffer's `synth/harp.dart`) or a folk harp:
//! a string plucked by a fingertip, alone or rolled in a chord, at note
//! loudness.

mod concert;
mod folk;
#[cfg(feature = "tuning")]
pub(crate) mod tuning;

use crate::instrument::{Harp, HarpKind};
use crate::plan::MIN_CLIP;
use crate::renderer::Scratch;
use crate::signal::from_db;
use crate::sound::{Chord, Direction, pitch_order};
use crate::synth::curve::{Curve, duration_at};
use crate::synth::let_go::Level;
use crate::synth::loudness::with_dying_loudness;
use crate::synth::modal_string::HIGHEST_PARTIAL;
use crate::synth::plucked::{
    FingerPluck, PluckedModel, PluckedNote, keeps_a_partial, plucked_let_go, plucked_level,
    synthesize_plucked,
};
use crate::synth::render_rate;
use crate::time::{Micros, samples_for};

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

/// Appends what sounds of [`render_note`]'s string from `held` on, a finger
/// stopping it there; returns how many samples it appended.
pub(crate) fn let_go(
    harp: &Harp,
    hz: f64,
    held: Micros,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let kind = kind(harp);
    let string = string(&kind, hz, Micros(0), 1.0);
    let held = samples_for(held, rate) as usize;
    stop(&kind, &[string], MIN_CLIP, held, rate, scratch, out)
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
    let strings = rolled(&kind, chord, starts);
    render(&kind, &strings, chord.length, rate, scratch, out)
}

/// Appends what sounds of [`render_chord`]'s chord from sample `held` on, all
/// strings stopped there; returns how many samples it appended.
pub(crate) fn let_go_chord(
    harp: &Harp,
    chord: &Chord,
    starts: &[Micros],
    held: usize,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let kind = kind(harp);
    let strings = rolled(&kind, chord, starts);
    stop(&kind, &strings, chord.length, held, rate, scratch, out)
}

/// The strings of `chord`, from the lowest up, each starting at its offset in
/// `starts`.
fn rolled(kind: &Kind, chord: &Chord, starts: &[Micros]) -> Vec<PluckedNote> {
    let hz = &chord.hz;
    pitch_order(hz)
        .into_iter()
        .map(|i| {
            let gain = match &chord.accent {
                Some(accent) if hz[i] == hz[accent.index] => from_db(accent.boost_db),
                _ => 1.0,
            };
            string(kind, hz[i], starts[i], gain)
        })
        .collect()
}

/// When each string at `hz` starts as a harpist rolls them in
/// `direction`, one per string in the order of `hz`, each timed by its
/// place in pitch order: one finger after another, [`ROLL_GAP`] apart,
/// each early or late by [`ROLL_UNEVENNESS`] at its place in the roll.
/// Falling, the highest string takes the first place.
pub(crate) fn natural_offsets(hz: &[f64], direction: Direction) -> Vec<Micros> {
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
    let last = strings.iter().map(|s| s.start).max().unwrap_or(Micros(0));
    with_dying_loudness(&mut out[start..], last, rate, &mut scratch.values);
    out.len() - start
}

/// What [`render`] gives `strings` from sample `held` on, all stopped there,
/// at the level it gives them over `length`.
fn stop(
    kind: &Kind,
    strings: &[PluckedNote],
    length: Micros,
    held: usize,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let level = Level::held(scratch, |scratch| {
        plucked_level(strings, rate, kind.strings, length, scratch)
    });
    let count = samples_for(RELEASE, rate) as usize;
    let sound = plucked_let_go(strings, rate, kind.strings, held, count, STOPPED);
    level.finish(&sound, samples_for(RELEASE_FADE, rate) as usize, out);
    count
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

/// How long a string stopped by the hand takes to fall to 1/e, in s: the
/// median of 657 partials stopped quickly in the recordings of HARPSET, which
/// differ little by pitch and by partial (`tuning/harp`).
const STOPPED: f64 = 0.028;

/// How long a release sounds, and the fade at its end.
pub(crate) const RELEASE: Micros = Micros(300_000);
const RELEASE_FADE: Micros = Micros(100_000);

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
        Accent, Chord, Direction, Error, Event, Harp, HarpKind, Instrument, Micros, Note, NoteEnd,
        Pitch, Renderer, Session, Sound, Spread, Style, Track, TrackChord, TrackNote,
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
    fn is_let_go_at_its_length() {
        let render = |rate, length| {
            let note = Note::new(Instrument::Harp(Harp::default()), 440.0, Micros(length));
            Renderer::new(rate)
                .unwrap()
                .render(&Sound::Note(note))
                .unwrap()
        };
        let note = render(48_000, 500_000);
        assert_eq!((note.held, note.samples.len()), (24_000, 38_400));
        assert_eq!(note.samples.last(), Some(&0.0));
        assert_eq!(render(44_100, 10_000).held, 441);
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

    /// A note and a chord let go go on from the very sample they are held to,
    /// without a click, and fall as a stopped string does.
    #[test]
    fn lets_its_strings_go() {
        let session = Session::new(48_000).unwrap();
        let mixed = |track: &Track| {
            let plan = session.plan(track).unwrap();
            let mut renderer = session.renderer();
            let mut out = vec![0.0f32; plan.samples() as usize];
            for p in plan.placements() {
                let clip = renderer.render_clip(&plan.clips()[p.clip]).unwrap().samples;
                for j in 0..p.count {
                    let left = p.count - 1 - j;
                    let fading = if left < p.fade_out {
                        crate::synth::rise(left as f64 / p.fade_out as f64)
                    } else {
                        1.0
                    };
                    out[p.at as usize + j] += (f64::from(clip[j]) * p.gain * fading) as f32;
                }
            }
            (plan, out)
        };
        let bend = |s: &[f32]| {
            let bends = s.windows(3).map(|s| (s[2] - 2.0 * s[1] + s[0]).abs());
            bends.fold(0.0, f32::max)
        };
        for kind in [HarpKind::Concert, HarpKind::Folk] {
            for (keys, length) in [
                (&[36][..], 700),
                (&[60], 40),
                (&[60], 1500),
                (&[88], 300),
                (&[48, 55, 60, 64], 100),
                (&[48, 55, 60, 64], 900),
            ] {
                let track = |ms: i64| {
                    let harp = Instrument::Harp(Harp::default().kind(kind));
                    let keys: Vec<Pitch> = keys.iter().map(|&key| Pitch::Key(key)).collect();
                    let length = Micros(ms * 1000);
                    let event = match keys[..] {
                        [key] => Event::Note(TrackNote::new(key, Micros(0), length)),
                        _ => {
                            let chord = TrackChord::new(keys, Micros(0), length);
                            Event::Chord(chord.spread(Spread::Offsets(
                                [0, 20, 40, 80].map(|ms| Micros(ms * 1000)).to_vec(),
                            )))
                        }
                    };
                    Track::new(harp, Style::Single, vec![event])
                };
                let released = track(length).note_end(NoteEnd::Release);
                let (plan, out) = mixed(&released);
                let (_, held) = mixed(&track(length + 600));
                assert_eq!(plan.placements().len(), 2, "{keys:?}");
                let at = plan.placements()[1].at as usize;
                // As the next string would speak.
                assert_eq!(at as i64, 48 * (length + 17));
                assert!(out[..at] == held[..at], "{kind:?} {keys:?} {length}");
                let around = at - 480..at + 480;
                assert!(bend(&out[around.clone()]) <= 1.3 * bend(&held[around]));
                // Its strings are 20 dB down after some 65 ms.
                let power = |s: &[f32]| s.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>();
                let span = |ms: usize| at + 48 * ms..at + 48 * (ms + 30);
                let fall = 10.0 * (power(&out[span(60)]) / power(&held[span(60)])).log10();
                assert!((-32.0..-14.0).contains(&fall), "{kind:?} {keys:?} {fall}");
            }
        }
    }

    /// What is left of a string's swing goes on under its new pluck: no gap
    /// before it, but for the fall that its finger brings.
    #[test]
    fn plucks_a_ringing_string_again() {
        let session = Session::new(48_000).unwrap();
        for kind in [HarpKind::Concert, HarpKind::Folk] {
            for ms in [100, 300] {
                let note = |i: i64| {
                    TrackNote::new(Pitch::Key(67), Micros(i * ms * 1000), Micros(ms * 1000))
                };
                let harp = Instrument::Harp(Harp::default().kind(kind));
                let events = vec![Event::Note(note(0)), Event::Note(note(1))];
                let track = Track::new(harp, Style::Melody, events).note_end(NoteEnd::Release);
                let plan = session.plan(&track).unwrap();
                assert_eq!(plan.held(), 48 * 2 * ms as u64);
                let mut renderer = session.renderer();
                let mut out = vec![0.0; plan.samples() as usize];
                for p in plan.placements() {
                    let clip = renderer.render_clip(&plan.clips()[p.clip]).unwrap().samples;
                    for (out, &x) in out[p.at as usize..].iter_mut().zip(&clip[..p.count]) {
                        *out += f64::from(x) * p.gain;
                    }
                }
                let power = |from: i64| {
                    let from = (48 * from) as usize;
                    let part = &out[from..from + 48 * 5];
                    part.iter().map(|x| x * x).sum::<f64>()
                };
                let dip = 10.0 * (power(ms + 8) / power(ms - 20)).log10();
                assert!((-7.0..-1.0).contains(&dip), "{kind:?} {ms} {dip}");
            }
        }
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
