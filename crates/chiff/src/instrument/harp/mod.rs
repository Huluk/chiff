//! The harp, a concert harp or a folk harp, each with its own strings, close to
//! those recorded: one plucked by a fingertip, alone or several rolled in a
//! chord, at note loudness.

pub(crate) mod roll;
mod strings;
#[cfg(feature = "tuning")]
pub(crate) mod tuning;

pub(crate) use self::roll::natural_offsets;
use crate::instrument::{Harp, HarpKind};
use crate::plan::MIN_CLIP;
use crate::renderer::Scratch;
use crate::signal::from_db;
use crate::sound::{Chord, Note, pitch_order};
use crate::synth::let_go::Level;
use crate::synth::loudness::with_dying_loudness;
use crate::synth::modal_string::HIGHEST_PARTIAL;
pub(crate) use crate::synth::plucked::attack_point;
use crate::synth::plucked::{
    PluckedNote, Pressed, Strings, plucked_let_go, plucked_level, synthesize_plucked,
};
use crate::synth::render_rate;
use crate::time::{Micros, samples_for};

/// The strings of `kind`.
fn strings_of(kind: HarpKind) -> Strings<'static> {
    Strings {
        recorded: match kind {
            HarpKind::Concert => strings::CONCERT,
            HarpKind::Folk => strings::FOLK,
        },
        varies: strings::VARIES,
        fades: strings::FADES,
        emphasis: Pressed {
            brighter: strings::BRIGHTER,
            sooner: strings::SOONER,
        },
    }
}

/// The lowest pitch the harp cannot render at `rate`: its string keeps no
/// partial at or above [`HIGHEST_PARTIAL`] of the rate it renders at
/// ([`render_rate`]).
pub(crate) fn pitch_limit(rate: u32) -> f64 {
    HIGHEST_PARTIAL * f64::from(render_rate(rate))
}

/// Whether the harp renders `hz` at `rate`: below [`pitch_limit`].
pub(crate) fn renders(hz: f64, rate: u32) -> bool {
    (1.0..pitch_limit(rate)).contains(&hz)
}

/// Appends the string of `note`, a harp's, to `out` at `rate`; returns how many
/// samples it appended.
pub(crate) fn render_note(
    harp: &Harp,
    note: &Note,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let harp = strings_of(harp.kind);
    let string = string(note.hz, Micros(0), 1.0, note.emphasis, note.seed);
    render(&harp, &[string], note.length, rate, scratch, out)
}

/// Appends what sounds of [`render_note`]'s string from the end of `note` on, a
/// finger stopping it there; returns how many samples it appended.
pub(crate) fn let_go(
    harp: &Harp,
    note: &Note,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let harp = strings_of(harp.kind);
    let string = string(note.hz, Micros(0), 1.0, note.emphasis, note.seed);
    let held = samples_for(note.length, rate) as usize;
    stop(&harp, &[string], MIN_CLIP, held, rate, scratch, out)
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
    let harp = strings_of(harp.kind);
    let strings = rolled(chord, starts);
    render(&harp, &strings, chord.length, rate, scratch, out)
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
    let harp = strings_of(harp.kind);
    let strings = rolled(chord, starts);
    stop(&harp, &strings, chord.length, held, rate, scratch, out)
}

/// The strings of `chord`, from the lowest up, each starting at its offset in
/// `starts`, a little stronger or weaker as the seed draws it.
fn rolled(chord: &Chord, starts: &[Micros]) -> Vec<PluckedNote> {
    let hz = &chord.hz;
    pitch_order(hz)
        .into_iter()
        .enumerate()
        .map(|(place, i)| {
            let accent = match &chord.accent {
                Some(accent) if hz[i] == hz[accent.index] => from_db(accent.boost_db),
                _ => 1.0,
            };
            let gain = accent * from_db(roll::level_db(place, hz.len(), chord.seed));
            let emphasis = chord.emphasis.get(i).copied().unwrap_or(0.0);
            string(hz[i], starts[i], gain, emphasis, chord.seed)
        })
        .collect()
}

fn render(
    harp: &Strings,
    strings: &[PluckedNote],
    length: Micros,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let start = out.len();
    synthesize_plucked(strings, rate, harp, length, out);
    let last = strings.iter().map(|s| s.start).max().unwrap_or(Micros(0));
    with_dying_loudness(&mut out[start..], last, rate, &mut scratch.values);
    out.len() - start
}

/// What [`render`] gives `strings` from sample `held` on, all stopped there,
/// at the level it gives them over `length`.
fn stop(
    harp: &Strings,
    strings: &[PluckedNote],
    length: Micros,
    held: usize,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let level = Level::held(scratch, |scratch| {
        plucked_level(strings, rate, harp, length, scratch)
    });
    let count = samples_for(RELEASE, rate) as usize;
    let sound = plucked_let_go(strings, rate, harp, held, count, STOPPED);
    level.finish(&sound, samples_for(RELEASE_FADE, rate) as usize, out);
    count
}

/// The string at `hz` touched at `start` and plucked with `gain` and `emphasis`,
/// as `seed` has it.
fn string(hz: f64, start: Micros, gain: f64, emphasis: f64, seed: u64) -> PluckedNote {
    PluckedNote {
        frequency: hz,
        start,
        gain,
        emphasis,
        seed,
    }
}

/// How long a string stopped by the hand takes to fall to 1/e, in s: the
/// median of 657 partials stopped quickly in the recordings of HARPSET, which
/// differ little by pitch and by partial (`tuning/harp`).
const STOPPED: f64 = 0.028;

/// How long a release sounds, and the fade at its end.
pub(crate) const RELEASE: Micros = Micros(300_000);
const RELEASE_FADE: Micros = Micros(100_000);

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

    /// Of each harp the strings lie from the lowest up, in its range, and every
    /// partial it keeps is one of the string's.
    #[test]
    fn has_its_strings_in_order() {
        for (strings, low, high) in [
            (super::strings::CONCERT, 28, 101),
            (super::strings::FOLK, 36, 93),
        ] {
            assert!(strings.is_sorted_by_key(|s| s.0));
            assert_eq!((strings[0].0, strings[strings.len() - 1].0), (low, high));
            for (key, swings) in strings {
                assert!(
                    swings.iter().any(|s| (95_000..105_000).contains(&s.0)),
                    "{key}"
                );
                assert!(swings.iter().all(|s| s.1 > 0 && s.3 < 1000), "{key}");
            }
        }
    }

    /// The seed plucks the string anew: another timbre, as loud, and the same one
    /// for the same seed.
    #[test]
    fn plucks_a_string_differently_by_seed() {
        let mut renderer = Renderer::new(48_000).unwrap();
        for kind in [HarpKind::Concert, HarpKind::Folk] {
            for key in [40, 60, 80] {
                let mut render = |seed| {
                    let harp = Instrument::Harp(Harp::default().kind(kind));
                    let hz = 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0);
                    let note = Note::new(harp, hz, Micros(400_000)).seed(seed);
                    renderer.render(&Sound::Note(note)).unwrap().samples
                };
                let power = |s: &[f32]| s.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>();
                let first = render(1);
                assert_eq!(first, render(1));
                let mut apart = 0.0;
                for seed in 2..10 {
                    let other = render(seed);
                    let louder = 10.0 * (power(&other) / power(&first)).log10();
                    assert!(louder.abs() < 2.0, "{kind:?} {key} {seed} {louder}");
                    let between: Vec<f32> = first.iter().zip(&other).map(|(a, b)| a - b).collect();
                    apart += power(&between) / power(&first) / 8.0;
                }
                assert!((0.002..0.6).contains(&apart), "{kind:?} {key} {apart}");
            }
        }
    }

    /// A note and a chord let go go on from the very sample they are held to,
    /// without a click, and fall as a stopped string does.
    #[test]
    fn lets_its_strings_go() {
        let session = Session::new(48_000).unwrap().__heard_at_once();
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
                    Track::new(harp, Style::Single, vec![event]).seed(7)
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

    /// A seed other than 0 rolls a chord its own way: no slower than seed 0 and at
    /// most twice as quick, string after string, some strings stronger.
    #[test]
    fn rolls_a_chord_differently_by_seed() {
        let harp = || Instrument::Harp(Harp::default());
        for count in 2..=12 {
            let hz: Vec<f64> = (1..=count).map(|n| 110.0 * f64::from(n)).collect();
            let offsets = |seed, direction| {
                Chord::natural_offsets(&harp(), &hz, direction, &[], seed).unwrap()
            };
            let plain = offsets(0, Direction::Rising);
            let longest = plain[plain.len() - 1].0 as f64;
            for seed in 1..200 {
                let rising = offsets(seed, Direction::Rising);
                assert_eq!(rising, offsets(seed, Direction::Rising));
                assert_ne!(rising, offsets(seed + 1, Direction::Rising));
                assert_eq!(rising[0], Micros(0));
                assert!(rising.windows(2).all(|w| w[0].0 + 3_000 < w[1].0), "{seed}");
                let share = rising[rising.len() - 1].0 as f64 / longest;
                assert!((0.49..=1.0).contains(&share), "{count} {seed} {share}");
                let mut falling = offsets(seed, Direction::Falling);
                falling.reverse();
                assert_eq!(rising, falling);
            }
        }
        let levels = |seed| [0, 1, 2, 3].map(|place| super::roll::level_db(place, 4, seed));
        assert_eq!(levels(0), [0.0; 4]);
        assert_ne!(levels(1), levels(2));
        assert_eq!(super::roll::level_db(0, 1, 7), 0.0);
        // Seen in the sound, where the strings start together.
        let mut render = {
            let mut renderer = Renderer::new(48_000).unwrap();
            move |seed| {
                let chord = Chord::new(harp(), vec![220.0, 330.0], Micros(200_000));
                let chord = chord.spread(Spread::Offsets(vec![Micros(0); 2])).seed(seed);
                renderer.render(&Sound::Chord(chord)).unwrap().samples
            }
        };
        assert_eq!(render(3), render(3));
        assert_ne!(render(3), render(4));
    }

    /// What is left of a string's swing goes on under its new pluck: no gap
    /// before it, but for the fall that its finger brings.
    #[test]
    fn plucks_a_ringing_string_again() {
        let session = Session::new(48_000).unwrap().__heard_at_once();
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

    /// Played strongly a note is brighter and dies away sooner, gently the
    /// other way round; each string of a chord by its own emphasis.
    #[test]
    fn emphasis_brightens_and_shortens() {
        let harp = |kind| Instrument::Harp(Harp::default().kind(kind));
        let mut renderer = Renderer::new(48_000).unwrap();
        let mut render = |sound: Sound| renderer.render(&sound).unwrap().samples;
        let power = |s: &[f32]| s.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>();
        let bright = |s: &[f32]| {
            let steps: Vec<f32> = s.windows(2).map(|w| w[1] - w[0]).collect();
            power(&steps) / power(s)
        };
        for kind in [HarpKind::Concert, HarpKind::Folk] {
            for key in [36, 48, 60, 72, 84] {
                let hz = 440.0 * 2f64.powf(f64::from(key - 69) / 12.0);
                let [gentle, plain, strong] = [-1.0, 0.0, 1.0].map(|emphasis| {
                    let note = Note::new(harp(kind), hz, Micros(1_500_000));
                    let s = render(Sound::Note(note.emphasis(emphasis)));
                    let start = &s[..14_400];
                    // Long enough for beats to even out.
                    let left = power(&s[24_000..67_200]) / power(start);
                    (bright(start), left)
                });
                assert!(gentle.0 < plain.0 && plain.0 < strong.0, "{kind:?} {key}");
                // On the folk harp's C4 the two swings of the fundamental all but cancel
                // at first, and what is left hides how fast each falls.
                if (kind, key) != (HarpKind::Folk, 60) {
                    assert!(gentle.1 > plain.1 && plain.1 > strong.1, "{kind:?} {key}");
                }
            }
            let hz = [220.0, 330.0, 440.0];
            let mut chord = |order: [usize; 3]| {
                let emphasis = order.map(|i| [1.0, 0.0, -1.0][i]).to_vec();
                let hz = order.map(|i| hz[i]).to_vec();
                let chord = Chord::new(harp(kind), hz, Micros(500_000));
                render(Sound::Chord(chord.emphasis(emphasis)))
            };
            assert_eq!(chord([0, 1, 2]), chord([2, 0, 1]));
        }
    }

    /// A release goes on from the very sample a note of any emphasis is held to.
    #[test]
    fn lets_go_of_an_emphasised_note_without_a_step() {
        let mut renderer = Renderer::new(48_000).unwrap();
        for emphasis in [-1.0, 1.0] {
            let note = |ms: i64| {
                let harp = Instrument::Harp(Harp::default());
                Note::new(harp, 262.0, Micros(ms * 1000)).emphasis(emphasis)
            };
            let long = renderer.render(&Sound::Note(note(1_000))).unwrap().samples;
            let release = renderer.render(&Sound::Release(note(500))).unwrap().samples;
            for (a, b) in release.iter().zip(&long[24_000..]).take(12) {
                assert!((a - b).abs() < 0.01, "{emphasis}");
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
