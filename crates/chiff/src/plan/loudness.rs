//! How loud a plan is, estimated without rendering it.

use std::collections::BTreeMap;

use crate::instrument::{GuitarKind, Instrument, PianoPedal, claves, metronome};
use crate::math;
use crate::math::note_of;
use crate::plan::mix::level_at;
use crate::plan::{Plan, Skip};
use crate::sound::{Sound, Strength};
use crate::synth::hit::HIT_LOUDNESS;
use crate::synth::loudness::{NOTE_LOUDNESS, lufs, mean_square_of};

/// How fast a note's loudness falls in its first second, in dB per second,
/// at keys 28, 44, 60, 76 and 92: fitted to chiff's own notes.
type Decay = [f64; 5];

const PIANO: Decay = [6.0, 13.0, 18.0, 33.0, 48.0];
const PIANO_PEDAL: Decay = [4.0, 11.0, 12.0, 23.0, 38.0];
const HARPSICHORD: Decay = [11.0, 13.0, 20.0, 29.0, 42.0];
const HARP: Decay = [3.0, 4.0, 11.0, 28.0, 45.0];
const ARCH_TOP: Decay = [10.0, 12.0, 7.0, 20.0, 44.0];
const FLAT_TOP: Decay = [8.0, 9.0, 6.0, 20.0, 41.0];
const CLASSICAL: Decay = [13.0, 12.0, 13.0, 32.0, 73.0];

/// A hit is over in some 50 ms.
const HIT: f64 = 400.0;

/// How long a held note takes to speak, in seconds, its power rising
/// evenly: the flute, the clarinet, the organ; the voice.
const RISE: f64 = 0.2;
const VOICE_RISE: f64 = 0.1;

/// A sound by itself: its loudness over its loudest 400 ms and what it does
/// before and after.
struct Course {
    loudness: f64,
    shape: Shape,
}

enum Shape {
    /// Falls by so many dB per second.
    Falls(f64),
    /// Is held once it has risen, for so many seconds.
    Held(f64),
}

impl Course {
    fn of(sound: &Sound) -> Course {
        let note = |hz: f64| Course {
            loudness: NOTE_LOUDNESS,
            shape: shape_of(sound.instrument(), hz),
        };
        match sound {
            Sound::Note(played) | Sound::Release(played) => note(played.hz),
            Sound::Chord(chord) => {
                let sum: f64 = chord.hz.iter().map(|&hz| math::ln(hz)).sum();
                note(math::exp(sum / chord.hz.len() as f64))
            }
            Sound::Run(_) => Course {
                loudness: NOTE_LOUDNESS,
                shape: Shape::Held(VOICE_RISE),
            },
            Sound::Hit(hit) => {
                let accent = match hit.instrument {
                    Instrument::Claves(_) => claves::CLAVES.accent_db,
                    _ => metronome::METRONOME.accent_db,
                };
                Course {
                    loudness: match hit.strength {
                        Strength::Plain => HIT_LOUDNESS,
                        Strength::Accented => HIT_LOUDNESS + accent,
                    },
                    shape: Shape::Falls(HIT),
                }
            }
        }
    }

    /// Its energy from second `from` to second `to`, a mean square times
    /// seconds.
    fn energy(&self, from: f64, to: f64) -> f64 {
        let mean = mean_square_of(self.loudness);
        match self.shape {
            Shape::Falls(decay) => {
                let left = |t: f64| math::exp(-decay * core::f64::consts::LN_10 / 10.0 * t);
                mean * 0.4 * (left(from) - left(to)) / (1.0 - left(0.4))
            }
            Shape::Held(rise) => {
                let since = |t: f64| {
                    if t < rise {
                        t * t / (2.0 * rise)
                    } else {
                        t - rise / 2.0
                    }
                };
                mean * (since(to) - since(from))
            }
        }
    }
}

fn shape_of(instrument: &Instrument, hz: f64) -> Shape {
    let decay = match instrument {
        Instrument::Piano(piano) => match piano.pedal {
            PianoPedal::Up => PIANO,
            PianoPedal::Down => PIANO_PEDAL,
        },
        Instrument::Harpsichord(_) => HARPSICHORD,
        Instrument::Harp(_) => HARP,
        Instrument::Guitar(guitar) => match guitar.kind {
            GuitarKind::ArchTop => ARCH_TOP,
            GuitarKind::FlatTop => FLAT_TOP,
            GuitarKind::Classical => CLASSICAL,
        },
        Instrument::PlainTone(_) => return Shape::Held(0.0),
        Instrument::Voice(_) => return Shape::Held(VOICE_RISE),
        _ => return Shape::Held(RISE),
    };
    let x = ((note_of(hz) - 28.0) / 16.0).clamp(0.0, 4.0);
    let i = (x as usize).min(3);
    let (a, b) = (math::ln(decay[i]), math::ln(decay[i + 1]));
    Shape::Falls(math::exp(a + (b - a) * (x - i as f64)))
}

/// See [`Plan::loudness`]: the notes' energies summed in steps of 100 ms,
/// as if no two of them had a partial in common.
pub(super) fn of(plan: &Plan) -> f64 {
    let rate = f64::from(plan.sample_rate());
    let step = u64::from(plan.sample_rate()) / 10;
    let courses: Vec<Course> = plan.clips().iter().map(|c| Course::of(c.sound())).collect();
    // Only the steps that sound: a plan may start at any time.
    let mut steps: BTreeMap<u64, f64> = BTreeMap::new();
    for p in plan.placements().iter().filter(|p| !p.release) {
        let skip = match p.skip {
            Skip::At(at) | Skip::RisingFrom { from: at, .. } => at as u64,
        };
        let end = p.at + p.count as u64;
        let mut from = p.at;
        while from < end {
            let to = ((from / step + 1) * step).min(end);
            let middle = (from + to) / 2;
            let faded = plan.fade_out().map_or(1.0, |fade| {
                let gone = middle.saturating_sub(fade.from) as f64;
                (1.0 - gone / fade.over.max(1) as f64).max(0.0)
            });
            let level = p.gain * level_at(p, (middle - p.at) as usize) * faded;
            let seconds = |at: u64| (at - p.at + skip) as f64 / rate;
            *steps.entry(from / step).or_default() +=
                courses[p.clip].energy(seconds(from), seconds(to)) * level * level;
            from = to;
        }
    }
    let sounding = plan.samples().min(4 * step) as f64 / rate;
    let loudest = steps
        .keys()
        .map(|&last| {
            let window = steps.range(last.saturating_sub(3)..=last);
            window.map(|(_, energy)| energy).sum::<f64>()
        })
        .fold(0.0, math::max);
    if loudest > 0.0 {
        lufs(loudest / sounding)
    } else {
        f64::NEG_INFINITY
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Clarinet, Claves, Event, Flute, Guitar, Harp, Harpsichord, Instrument, Lead, Metronome,
        Micros, Part, Piano, Pitch, PlainTone, Session, Strength, Style, Timeline, Track, TrackHit,
        TrackNote,
    };

    fn measured(session: &Session, track: &Track) -> f64 {
        let mut timeline = Timeline::new(session.sample_rate()).unwrap().unlimited();
        timeline.add(Part::track(session, track).unwrap()).unwrap();
        while timeline.render_next(0).unwrap() {}
        timeline.measure().unwrap().loudest
    }

    #[test]
    fn comes_near_what_is_rendered() {
        let session = Session::new(24_000).unwrap();
        let note = |key, start, length| {
            let (start, length) = (Micros::from_millis(start), Micros::from_millis(length));
            Event::Note(TrackNote::new(Pitch::Key(key), start, length))
        };
        let line = vec![
            note(60, 0, 300),
            note(64, 300, 300),
            note(67, 600, 150),
            note(65, 750, 150),
            note(62, 900, 900),
        ];
        let mut chords = line.clone();
        chords.extend([note(48, 0, 900), note(52, 0, 900), note(43, 900, 900)]);
        for instrument in [
            Instrument::Piano(Piano::default()),
            Instrument::Harpsichord(Harpsichord::default()),
            Instrument::Harp(Harp::default()),
            Instrument::Guitar(Guitar::default()),
            Instrument::Flute(Flute::default()),
            Instrument::Clarinet(Clarinet::default()),
            Instrument::PlainTone(PlainTone::default()),
        ] {
            let kind = instrument.kind();
            for (style, events, within) in [
                (Style::Melody, &line, 1.5),
                (Style::Harmony(Lead::Highest), &chords, 2.0),
            ] {
                let track = Track::new(instrument.clone(), style, events.clone());
                let (got, want) = (
                    session.plan(&track).unwrap().loudness(),
                    measured(&session, &track),
                );
                assert!((got - want).abs() < within, "{kind:?}: {got} for {want}");
                let louder = session.plan(&track.gain_db(-7.0)).unwrap().loudness();
                assert!((louder - got + 7.0).abs() < 1e-9);
            }
        }
        for instrument in [
            Instrument::Claves(Claves::default()),
            Instrument::Metronome(Metronome::default()),
        ] {
            for strength in [Strength::Plain, Strength::Accented] {
                let hit = TrackHit::new(Micros(0)).strength(strength);
                let track = Track::new(instrument.clone(), Style::Hits, vec![Event::Hit(hit)]);
                let got = session.plan(&track).unwrap().loudness();
                assert!((got - measured(&session, &track)).abs() < 1.0);
            }
        }
    }

    #[test]
    fn is_the_same_wherever_the_track_starts() {
        let session = Session::new(48_000).unwrap();
        let loudness = |start: i64| {
            let note = |key, at| {
                let start = Micros(start + at);
                Event::Note(TrackNote::new(Pitch::Key(key), start, Micros(400_000)))
            };
            let notes = vec![note(60, 0), note(64, 400_000), note(60, 2_000_000)];
            let track = Track::new(Instrument::Harp(Harp::default()), Style::Melody, notes);
            session.plan(&track).unwrap().loudness()
        };
        // Microseconds since 1970: no memory is taken for the time before.
        assert_eq!(loudness(1_766_000_000_000_000), loudness(0));
    }

    #[test]
    fn is_infinitely_low_where_nothing_sounds() {
        let session = Session::new(48_000).unwrap();
        let track = Track::new(Instrument::Harp(Harp::default()), Style::Melody, vec![]);
        assert_eq!(session.plan(&track).unwrap().loudness(), f64::NEG_INFINITY);
    }
}
