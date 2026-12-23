use super::*;
use crate::instrument::{Harpsichord, Piano};
use crate::sound::{Accent, Direction, Spread};
use crate::synth::loudness::{MAX_PEAK, loudest_of};
use crate::{Event, NoteEnd, Pitch, Session, Style, Track, TrackChord};

const RATE: u32 = 48_000;
const C_MAJOR: [f64; 4] = [261.63, 329.63, 392.0, 523.25];

fn keyboards() -> [Instrument; 2] {
    [
        Instrument::Piano(Piano::default()),
        Instrument::Harpsichord(Harpsichord::default()),
    ]
}

fn ms(ms: i64) -> Micros {
    Micros::from_millis(ms)
}

fn render(sound: &Sound) -> Vec<f32> {
    Renderer::new(RATE).unwrap().render(sound).unwrap().samples
}

fn chord(instrument: &Instrument, hz: &[f64], length: i64) -> Chord {
    Chord::new(instrument.clone(), hz.to_vec(), ms(length))
}

/// How loud `samples` are below note loudness, or their peak below its
/// limit, whichever is less.
fn below(samples: &[f32]) -> f64 {
    let peak = crate::signal::peak_of(samples);
    let loudest = loudest_of(samples, RATE, &mut Vec::new());
    f64::min(-16.0 - loudest, 20.0 * (MAX_PEAK / peak).log10())
}

#[test]
fn sounds_as_loud_as_one_note() {
    for instrument in keyboards() {
        for hz in [&C_MAJOR[..1], &C_MAJOR[..2], &C_MAJOR[..]] {
            for spread in [
                Spread::Natural,
                Spread::Offsets((0..hz.len() as i64).map(|i| ms(300 * i)).collect()),
            ] {
                let sound = Sound::Chord(chord(&instrument, hz, 1500).spread(spread));
                let off = below(&render(&sound));
                assert!(off.abs() < 1e-3, "{instrument:?} {}: {off} dB", hz.len());
            }
        }
    }
}

#[test]
fn plays_one_key_as_its_note() {
    for instrument in keyboards() {
        let note = Note::new(instrument.clone(), 220.0, ms(700)).seed(4);
        let alone = render(&Sound::Note(note));
        let one = render(&Sound::Chord(chord(&instrument, &[220.0], 700).seed(4)));
        assert_eq!(one.len(), alone.len());
        for (a, b) in one.iter().zip(&alone) {
            assert!((a - b).abs() < 1e-6);
        }
    }
}

/// The pitches in any order, their accent and offsets with them, in either
/// direction; an accent brings its note out.
#[test]
fn takes_its_notes_in_any_order() {
    for instrument in keyboards() {
        let starts = |ms: &[i64]| Spread::Offsets(ms.iter().map(|&m| Micros(m * 1000)).collect());
        let up = chord(&instrument, &C_MAJOR[..3], 900)
            .accent(Accent::new(0, 9.0))
            .spread(starts(&[0, 30, 700]));
        let mixed = [C_MAJOR[2], C_MAJOR[0], C_MAJOR[1]];
        let any = chord(&instrument, &mixed, 900)
            .accent(Accent::new(1, 9.0))
            .direction(Direction::Falling)
            .spread(starts(&[700, 0, 30]));
        assert_eq!(render(&Sound::Chord(up)), render(&Sound::Chord(any)));

        let triad = chord(&instrument, &C_MAJOR[..3], 900);
        let quiet = triad.clone().accent(Accent::new(1, -200.0));
        let fifth = chord(&instrument, &[C_MAJOR[0], C_MAJOR[2]], 900);
        let (quiet, fifth) = (render(&Sound::Chord(quiet)), render(&Sound::Chord(fifth)));
        assert!(quiet.iter().zip(&fifth).all(|(a, b)| (a - b).abs() < 1e-6));
        assert_ne!(quiet, render(&Sound::Chord(triad)));
    }
}

#[test]
fn is_silent_without_keys() {
    for instrument in keyboards() {
        let silence = render(&Sound::Chord(chord(&instrument, &[], 100)));
        assert_eq!(silence, vec![0.0; 4_800]);
    }
}

/// A chord let go goes on from the very sample it is held to, at its
/// level, also where one of its notes came late: as the chord held on, up
/// to where the dampers act.
#[test]
fn lets_its_keys_go_without_a_step() {
    let session = Session::new(RATE).unwrap();
    for instrument in keyboards() {
        for offsets in [[0, 0, 0], [0, 200, 350]] {
            let keys = [48, 52, 55].map(Pitch::Key).to_vec();
            let spread = Spread::Offsets(offsets.map(ms).to_vec());
            let event = TrackChord::new(keys, Micros(0), ms(500))
                .accent(Accent::new(2, 6.0))
                .spread(spread);
            let track = Track::new(instrument.clone(), Style::Single, vec![Event::Chord(event)])
                .note_end(NoteEnd::Release);
            let plan = session.plan(&track).unwrap();
            let [held, release] = plan.clips() else {
                panic!("a chord and its release")
            };
            let placed: Vec<_> = plan
                .placements()
                .iter()
                .map(|p| (p.at, p.release))
                .collect();
            assert_eq!(placed, [(0, false), (24_000, true)]);
            assert!(!release.keep());
            let mut renderer = session.renderer();
            let held = renderer.render_clip(held).unwrap().samples;
            let after = renderer.render_clip(release).unwrap().samples;
            assert_eq!(after.len(), release.samples());
            let loud = crate::signal::peak_of(&held);
            for (i, (a, b)) in after.iter().zip(&held[24_000..]).take(24).enumerate() {
                let off = f64::from((a - b).abs()) / loud;
                assert!(off < 0.02, "{instrument:?} {offsets:?} sample {i}: {off}");
            }
            assert!(f64::from((after[0] - held[24_000]).abs()) / loud < 2e-3);
        }
    }
}
