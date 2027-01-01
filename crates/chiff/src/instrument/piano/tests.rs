use super::strings::{has_damper, region_of, release_length};
use crate::pitch::hz_of;
use crate::signal::peak_of;
use crate::{
    Capability, Chord, Error, Event, Instrument, InstrumentKind, MAX_RELEASE, Micros, Note, Piano,
    PianoKind, PianoPedal, Pitch, Renderer, Session, Sound, Style, Track, TrackNote,
};

const RATE: u32 = 48_000;
const PEDALS: [(&str, PianoPedal); 3] = [
    ("up", PianoPedal::UP),
    ("halfway", PianoPedal::percent(50)),
    ("down", PianoPedal::DOWN),
];

fn note(pedal: PianoPedal, key: f64, ms: i64) -> Note {
    let piano = Instrument::Piano(Piano::default());
    Note::new(piano, hz_of(key), Micros::from_millis(ms)).pedal(pedal)
}

fn render_at(rate: u32, sound: Sound) -> Vec<f32> {
    let mut renderer = Renderer::new(rate).unwrap();
    renderer.render(&sound).unwrap().samples
}

fn render(sound: Sound) -> Vec<f32> {
    render_at(RATE, sound)
}

/// The release goes on from the very sample the note is held to: at every
/// pitch, rate and time, from under the hammer on.
#[test]
fn lets_go_without_a_step() {
    for (rate, key, seed) in [(48_000, 21.0, 0), (44_100, 60.0, 3), (22_050, 100.0, 1)] {
        for (name, pedal) in PEDALS {
            let long = render_at(rate, Sound::Note(note(pedal, key, 2_700).seed(seed)));
            let loud = peak_of(&long);
            for held in [1, 45, 160, 300, 2_000] {
                let release = Sound::Release(note(pedal, key, held).seed(seed));
                let release = render_at(rate, release);
                let at = (held * i64::from(rate) / 1000) as usize;
                for (i, (a, b)) in release.iter().zip(&long[at..]).take(8).enumerate() {
                    let off = f64::from((a - b).abs()) / loud;
                    assert!(off < 2e-3, "{name} {key} at {rate}, {held} ms, {i}: {off}");
                }
            }
        }
    }
}

/// Damped strings and undamped ones die away within the limit; those
/// above the last damper ring longer.
#[test]
fn dies_away_within_the_limit() {
    for key in [21.0, 36.0, 60.0, 87.0, 88.0, 108.0] {
        let hz = hz_of(key);
        assert_eq!(has_damper(hz), key < 88.0);
        assert_eq!(
            release_length(hz, PianoPedal::UP) > Micros(500_000),
            key > 87.0,
            "{key}"
        );
        assert!(release_length(hz, PianoPedal::UP) <= MAX_RELEASE, "{key}");
        for (name, pedal) in PEDALS {
            let release = render(Sound::Release(note(pedal, key, 100)));
            assert_eq!(release.last(), Some(&0.0));
            let end = &release[release.len() - 2_400..];
            assert!(peak_of(end) < 0.02 * peak_of(&release), "{name} {key}");
        }
    }
}

/// Emphasis brightens, a gentle note is duller, a chord's notes each by
/// their own.
#[test]
fn emphasis_brightens() {
    let bright = |samples: &[f32]| {
        let steps: f64 = samples
            .windows(2)
            .map(|w| f64::from(w[1] - w[0]).powi(2))
            .sum();
        steps / samples.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>()
    };
    for key in [33.0, 48.0, 60.0, 72.0] {
        assert!(
            note(PianoPedal::UP, key, 1)
                .instrument
                .supports(Capability::Emphasis)
        );
        let [gentle, plain, strong] = [-1.0, 0.0, 1.0].map(|e| {
            let note = note(PianoPedal::UP, key, 1_000).emphasis(e);
            bright(&render(Sound::Note(note)))
        });
        assert!(gentle < plain && plain < strong, "{key}");
    }
    let chord = |emphasis: Vec<f64>| {
        let piano = Instrument::Piano(Piano::default());
        let hz = vec![hz_of(48.0), hz_of(64.0)];
        render(Sound::Chord(
            Chord::new(piano, hz, Micros(800_000)).emphasis(emphasis),
        ))
    };
    assert_eq!(chord(vec![]), chord(vec![0.0, 0.0]));
    assert_ne!(chord(vec![1.0, 0.0]), chord(vec![0.0, 1.0]));
}

/// With the pedal down more sounds late in the note, at the pitches of
/// other strings too.
#[test]
fn the_pedal_lets_the_others_ring() {
    for key in [40.0, 60.0, 76.0] {
        let late = |pedal| {
            let long = render(Sound::Note(note(pedal, key, 4_000)));
            crate::signal::rms_of(
                &long[120_000..144_000]
                    .iter()
                    .map(|&s| f64::from(s))
                    .collect::<Vec<_>>(),
                24_000,
            )
        };
        assert!(late(PianoPedal::DOWN) > 1.2 * late(PianoPedal::UP), "{key}");
    }
}

/// The further down the pedal, the longer a note goes on once its key is up; up to a
/// quarter and from three quarters on nothing changes.
#[test]
fn a_half_pedal_lets_a_note_ring_on() {
    let release = |key, depth| render(Sound::Release(note(PianoPedal::percent(depth), key, 900)));
    for key in [30.0, 45.0, 60.0, 75.0, 87.0] {
        let late = |depth| {
            let after: Vec<f64> = release(key, depth)[7_200..14_400]
                .iter()
                .map(|&s| f64::from(s))
                .collect();
            crate::signal::rms_of(&after, 7_200)
        };
        let rising = [0, 40, 50, 60, 70].map(late);
        assert!(rising.is_sorted_by(|a, b| a < b), "{key}: {rising:?}");
        assert_eq!(release(key, 25), release(key, 0));
        assert_eq!(release(key, 75), release(key, 100));
    }
}

/// A chord's keys ring as its pedal has them; what has no pedal refuses it, but
/// takes a track's.
#[test]
fn a_chord_has_the_pedal_and_other_instruments_refuse_it() {
    let held = Micros::from_millis(900);
    let chord =
        |instrument, pedal| Sound::Chord(Chord::new(instrument, vec![262.0], held).pedal(pedal));
    let piano = || Instrument::Piano(Piano::default());
    assert_ne!(
        render(chord(piano(), PianoPedal::DOWN)),
        render(chord(piano(), PianoPedal::UP))
    );
    let harp = || Instrument::Harp(crate::Harp::default());
    let note = Note::new(harp(), 262.0, held).pedal(PianoPedal::DOWN);
    for sound in [
        Sound::Note(note.clone()),
        Sound::Release(note),
        chord(harp(), PianoPedal::DOWN),
    ] {
        assert_eq!(
            Renderer::new(RATE).unwrap().render(&sound).unwrap_err(),
            Error::Unsupported {
                instrument: InstrumentKind::Harp,
                what: Capability::Pedal
            }
        );
    }
    let played = |pedal| {
        let event = Event::Note(TrackNote::new(Pitch::Key(60), Micros(0), held));
        let track = Track::new(harp(), Style::Single, vec![event]).pedal(pedal);
        Session::new(RATE).unwrap().render(&track).unwrap().samples
    };
    assert_eq!(played(vec![(Micros(0), PianoPedal::DOWN)]), played(vec![]));
}

#[test]
fn renders_the_shortest_notes() {
    for rate in [22_050, 96_000] {
        for (_, pedal) in PEDALS {
            for key in [21.0, 100.0] {
                for length in [1, 30, 1_000] {
                    let mut note = note(pedal, key, 1);
                    note.length = Micros(length);
                    for sound in [Sound::Note(note.clone()), Sound::Release(note.clone())] {
                        let samples = render_at(rate, sound);
                        assert!(samples.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
                    }
                }
            }
        }
    }
}

#[test]
fn seeds_vary_the_knock() {
    let of = |seed| render(Sound::Note(note(PianoPedal::UP, 60.0, 600).seed(seed)));
    assert_eq!(of(7), of(7));
    for seed in [1, 7, 1 << 63] {
        let (seeded, plain) = (of(seed), of(0));
        assert_ne!(seeded, plain, "{seed}");
        assert!((peak_of(&seeded) - peak_of(&plain)).abs() <= 0.05 * peak_of(&plain));
    }
}

#[test]
fn refuses_or_renders_every_pitch_around_its_limit() {
    for (rate, limit) in [(8_000, 3600.0), (44_100, 9922.5), (48_000, 10_800.0)] {
        assert_eq!(super::pitch_limit(rate), limit);
    }
    let rates = (8_000..=192_000).step_by(1_009).chain([
        8_000, 22_050, 31_998, 32_000, 44_100, 44_101, 48_000, 192_000,
    ]);
    for rate in rates {
        let mut renderer = Renderer::new(rate).unwrap();
        let limit = super::pitch_limit(rate);
        let mut render = |hz| {
            let mut played = note(PianoPedal::UP, 60.0, 20);
            played.hz = hz;
            renderer.render(&Sound::Note(played))
        };
        assert!(render(f64::next_down(limit)).is_ok(), "{rate}");
        for hz in [limit, f64::next_up(limit)] {
            assert_eq!(
                render(hz),
                Err(Error::InvalidPitch { hz, at: None }),
                "{rate}"
            );
        }
    }
}

#[test]
fn is_let_go_at_its_length() {
    let whole = render(Sound::Note(note(PianoPedal::UP, 69.0, 500)));
    assert_eq!((whole.len(), whole.last()), (38_400, Some(&0.0)));
    let release = render(Sound::Release(note(PianoPedal::UP, 69.0, 500)));
    assert!(whole[24_000..] == release);
    let short = render_at(44_100, Sound::Note(note(PianoPedal::UP, 69.0, 10)));
    assert_eq!(short.len(), 441 + 13_230);
}

#[test]
fn every_string_ringing_along_has_its_own_damper_or_none() {
    for key in 21..=108 {
        let region = region_of(f64::from(key));
        assert_eq!(has_damper(hz_of(region)), key <= 87, "{key}");
    }
}

/// The upright is another sound, as loud, held and let go without a step.
#[test]
fn the_upright_is_another_piano() {
    let of = |kind, key, pedal, ms| {
        let piano = Instrument::Piano(Piano::default().kind(kind));
        Note::new(piano, hz_of(key), Micros::from_millis(ms)).pedal(pedal)
    };
    for key in [28.0, 48.0, 60.0, 76.0, 96.0] {
        for (name, pedal) in PEDALS {
            let grand = render(Sound::Note(of(PianoKind::Grand, key, pedal, 900)));
            let upright = render(Sound::Note(of(PianoKind::Upright, key, pedal, 900)));
            assert_eq!(grand.len(), upright.len());
            assert_ne!(grand, upright, "{name} {key}");
            let long = render(Sound::Note(of(PianoKind::Upright, key, pedal, 1_500)));
            let release = render(Sound::Release(of(PianoKind::Upright, key, pedal, 700)));
            for (i, (a, b)) in long[33_600..].iter().zip(&release).take(8).enumerate() {
                assert!((a - b).abs() < 2e-3, "{name} {key} {i}: {a} {b}");
            }
        }
    }
}
