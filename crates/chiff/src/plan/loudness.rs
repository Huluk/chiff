//! How loud plans are, estimated without rendering them.

use std::collections::BTreeMap;

use crate::instrument::organ::swell::SwellBox;
use crate::instrument::{
    CelloTechnique, GuitarKind, Instrument, PalmMute, PianoPedal, Swell, cello, claves, metronome,
};
use crate::math;
use crate::math::note_of;
use crate::plan::legato::LegatoKind;
use crate::plan::mix::level_at;
use crate::plan::slurred;
use crate::plan::{Clip, ClipId, Placement, Plan, Skip};
use crate::sound::{Sound, Strength};
use crate::synth::hit::HIT_LOUDNESS;
use crate::synth::loudness::{NOTE_LOUDNESS, lufs, mean_square_of, weighted};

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
const PIZZICATO: Decay = [13.0, 16.0, 25.0, 112.0, 215.0];

/// By how much a palm resting on a guitar's strings as usual and firmly makes
/// a note softer over its loudest 400 ms, in dB, and its fall faster, in dB
/// per second, at the same keys: measured on chiff's own notes of the flat-top.
const MUTED: [[(f64, f64); 5]; 2] = [
    [
        (5.0, 28.0),
        (4.9, 18.0),
        (7.0, 55.0),
        (11.4, 272.0),
        (17.9, 410.0),
    ],
    [
        (7.1, 48.0),
        (6.8, 24.0),
        (12.8, 202.0),
        (20.6, 591.0),
        (29.8, 593.0),
    ],
];

/// Where the loudness of an organ note lies, in multiples of its pitch: what its
/// swell box takes there is what it takes of the note, within 3 dB for the flue
/// stops and 4 dB for a low reed (`chiff-organ`'s `tests/swell.rs`).
const HEARD_AT: f64 = 1.5;

/// A hit is over in some 50 ms.
const HIT: f64 = 400.0;

/// How long a held note takes to speak, in seconds, its power rising
/// evenly: the flute, the clarinet, the organ; the voice; the cello.
const RISE: f64 = 0.2;
const VOICE_RISE: f64 = 0.1;
const BOW_RISE: f64 = 0.15;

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
    /// Is bowed for so many seconds, then rings out, falling by a factor of e
    /// in so many.
    Bowed(f64, f64),
}

impl Course {
    /// Of `clip`, a note of the organ in `swell_box` if known, at `rate`.
    fn of(clip: &Clip, swell_box: Option<SwellBox>, rate: u32) -> Course {
        let instrument = match (clip.sound(), clip.as_legato()) {
            (Some(sound), _) => sound.instrument(),
            (_, Some(legato)) => &legato.instrument,
            _ => unreachable!("a clip has a sound or a legato"),
        };
        let note = |hz: f64| {
            let (softer, faster) = muted(clip.palm_mute(), hz);
            let shape = match shape_of(instrument, clip.pedal(), hz) {
                Shape::Falls(decay) => Shape::Falls(decay + faster),
                shape => shape,
            };
            Course {
                loudness: NOTE_LOUDNESS - softer - shut_in(clip, swell_box, hz, rate),
                shape,
            }
        };
        let Some(sound) = clip.sound() else {
            if let Some(LegatoKind::Bowed(passage)) = clip.as_legato().map(|legato| &legato.kind) {
                return Course {
                    loudness: NOTE_LOUDNESS + passage.louder(),
                    shape: Shape::Held(VOICE_RISE),
                };
            }
            return match slurred::first_of(clip) {
                Some(first) => note(first.hz),
                None => Course {
                    loudness: NOTE_LOUDNESS,
                    shape: Shape::Held(VOICE_RISE),
                },
            };
        };
        match sound {
            Sound::Note(
                played @ crate::Note {
                    instrument: Instrument::Cello(cello),
                    ..
                },
            ) if cello.technique == CelloTechnique::Bowed => {
                let bowed = (played.length.0 - cello::RELEASE.0).max(0);
                Course {
                    loudness: NOTE_LOUDNESS,
                    shape: Shape::Bowed(bowed as f64 / 1e6, cello::rings_at(cello, played.hz)),
                }
            }
            Sound::Note(played) | Sound::Release(played) => note(played.hz),
            Sound::Chord(chord) => {
                let hz = clip.hz_of(chord);
                let sum: f64 = hz.iter().map(|&hz| hz.ln()).sum();
                let share = hz.len() as f64 / chord.hz.len() as f64;
                // Some strings of a strum, taken to be as loud as the others.
                let whole = note((sum / hz.len() as f64).exp());
                Course {
                    loudness: whole.loudness + 10.0 * share.log10(),
                    ..whole
                }
            }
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
        let risen = |t: f64, rise: f64| {
            if t < rise {
                t * t / (2.0 * rise)
            } else {
                t - rise / 2.0
            }
        };
        match self.shape {
            Shape::Falls(decay) => {
                let left = |t: f64| (-decay * core::f64::consts::LN_10 / 10.0 * t).exp();
                mean * 0.4 * (left(from) - left(to)) / (1.0 - left(0.4))
            }
            Shape::Held(rise) => mean * (risen(to, rise) - risen(from, rise)),
            Shape::Bowed(bowed, rings) => {
                let strong = math::min(bowed / BOW_RISE, 1.0);
                let since = |t: f64| {
                    let past = math::max(t - bowed, 0.0);
                    let rung = rings / 2.0 * (1.0 - (-2.0 * past / rings).exp());
                    risen(math::min(t, bowed), BOW_RISE) + strong * rung
                };
                mean * (since(to) - since(from))
            }
        }
    }
}

fn shape_of(instrument: &Instrument, pedal: PianoPedal, hz: f64) -> Shape {
    let decay = match instrument {
        Instrument::Piano(_) if pedal.is_down() => PIANO_PEDAL,
        Instrument::Piano(_) => PIANO,
        Instrument::Harpsichord(_) => HARPSICHORD,
        Instrument::Harp(_) => HARP,
        Instrument::Guitar(guitar) => match guitar.kind {
            GuitarKind::ArchTop => ARCH_TOP,
            GuitarKind::FlatTop => FLAT_TOP,
            GuitarKind::Classical => CLASSICAL,
        },
        Instrument::Cello(cello) if cello.technique == CelloTechnique::Pizzicato => PIZZICATO,
        Instrument::PlainTone(_) => return Shape::Held(0.0),
        Instrument::Voice(_) => return Shape::Held(VOICE_RISE),
        _ => return Shape::Held(RISE),
    };
    let (i, t) = among_keys(hz);
    let (a, b) = (decay[i].ln(), decay[i + 1].ln());
    Shape::Falls((a + (b - a) * t).exp())
}

/// Which of the keys of a [`Decay`] `hz` lies above, and how far towards the
/// next.
fn among_keys(hz: f64) -> (usize, f64) {
    let x = ((note_of(hz) - 28.0) / 16.0).clamp(0.0, 4.0);
    let i = (x as usize).min(3);
    (i, x - i as f64)
}

/// How much softer, in dB, a note at `hz` is under `palm` than open, and how much faster
/// it falls, in dB per second.
fn muted(palm: PalmMute, hz: f64) -> (f64, f64) {
    let (i, t) = among_keys(hz);
    let [usual, firm] = MUTED.map(|by_key| {
        let ((a, b), (c, d)) = (by_key[i], by_key[i + 1]);
        (a + (c - a) * t, b + (d - b) * t)
    });
    let half = f64::from(palm.firmness()) / 50.0;
    if half <= 1.0 {
        return (half * usual.0, half * usual.1);
    }
    let firmer = half - 1.0;
    (
        usual.0 + firmer * (firm.0 - usual.0),
        usual.1 + firmer * (firm.1 - usual.1),
    )
}

/// How much softer, in dB, a note at `hz` is for how far the swell box of `clip` is
/// closed: as the box takes at [`HEARD_AT`] times its pitch.
fn shut_in(clip: &Clip, swell_box: Option<SwellBox>, hz: f64, rate: u32) -> f64 {
    match (swell_box, clip.sound().map(Sound::swell)) {
        (Some(shutters), Some(swell)) if swell != Swell::OPEN => {
            shutters.takes(swell, hz * HEARD_AT, rate)
        }
        _ => 0.0,
    }
}

/// How loud plans and finished audio are together: their energies summed in
/// steps of 100 ms, as if no two notes had a partial in common, but for the
/// same sound started twice at once, whose samples add.
pub(crate) struct Estimate<'a> {
    rate: u32,
    samples: u64,
    /// The sounds of plans by what they are and the sample their first is on.
    sounds: BTreeMap<(&'a ClipId, i64), Vec<Sounding<'a>>>,
    /// The energies in the steps that sound: a track may start at any time.
    steps: BTreeMap<u64, f64>,
    /// Audio met, by where its samples lie, weighted.
    weighted: BTreeMap<*const f32, Vec<f64>>,
}

/// A placement of `plan` on the time axis of an estimate.
struct Sounding<'a> {
    plan: &'a Plan,
    placement: &'a Placement,
    /// Where the plan's 0 is, and its gain.
    start: u64,
    gain: f64,
}

impl<'a> Estimate<'a> {
    /// Of something `samples` long at `rate`.
    pub(crate) fn new(rate: u32, samples: u64) -> Estimate<'a> {
        Estimate {
            rate,
            samples,
            sounds: BTreeMap::new(),
            steps: BTreeMap::new(),
            weighted: BTreeMap::new(),
        }
    }

    fn step(&self) -> u64 {
        u64::from(self.rate) / 10
    }

    /// `plan` from sample `start` on, multiplied by `gain`.
    pub(crate) fn add(&mut self, plan: &'a Plan, start: u64, gain: f64) {
        for placement in plan.placements().iter().filter(|p| !p.release) {
            let first = (start + placement.at) as i64 - skipped(placement) as i64;
            let id = plan.clips()[placement.clip].id();
            self.sounds.entry((id, first)).or_default().push(Sounding {
                plan,
                placement,
                start,
                gain,
            });
        }
    }

    /// Finished audio from sample `start` on, multiplied by `gain`.
    pub(crate) fn add_audio(&mut self, samples: &[f32], start: u64, gain: f64) {
        let step = self.step();
        let weighted = self
            .weighted
            .entry(samples.as_ptr())
            .or_insert_with(|| weighted(samples, self.rate));
        for (at, value) in (start..).zip(&weighted[..samples.len()]) {
            *self.steps.entry(at / step).or_default() += value * value * gain * gain;
        }
    }

    /// In LUFS over the loudest 400 ms, negative infinity for silence.
    pub(crate) fn read(mut self) -> f64 {
        let (step, rate) = (self.step(), f64::from(self.rate));
        for alike in self.sounds.values() {
            // The amplitude in each step the first sounds in or later.
            let mut amplitudes: BTreeMap<u64, f64> = BTreeMap::new();
            for sounding in alike {
                sounding.amplitudes(step, rate, &mut amplitudes);
            }
            for (at, amplitude) in amplitudes {
                *self.steps.entry(at).or_default() += amplitude * amplitude * rate;
            }
        }
        let loudest = self
            .steps
            .keys()
            .map(|&last| {
                let window = self.steps.range(last.saturating_sub(3)..=last);
                window.map(|(_, energy)| energy).sum::<f64>()
            })
            .fold(0.0, math::max);
        if loudest > 0.0 {
            lufs(loudest / self.samples.min(4 * step) as f64)
        } else {
            f64::NEG_INFINITY
        }
    }
}

impl Sounding<'_> {
    /// Adds the root of its energy in each step of `step` samples it sounds
    /// in.
    fn amplitudes(&self, step: u64, rate: f64, out: &mut BTreeMap<u64, f64>) {
        let (plan, p) = (self.plan, self.placement);
        let course = Course::of(&plan.clips()[p.clip], plan.swell_box(), rate as u32);
        let at = self.start + p.at;
        let end = at + p.count as u64;
        let mut from = at;
        while from < end {
            let to = ((from / step + 1) * step).min(end);
            let middle = (from + to) / 2;
            let faded = plan.fade_out().map_or(1.0, |fade| {
                let gone = middle.saturating_sub(self.start + fade.from) as f64;
                (1.0 - gone / fade.over.max(1) as f64).max(0.0)
            });
            let level = self.gain * p.gain * level_at(p, (middle - at) as usize) * faded;
            let seconds = |time: u64| (time - at + skipped(p)) as f64 / rate;
            let energy = course.energy(seconds(from), seconds(to));
            *out.entry(from / step).or_default() += level * energy.sqrt();
            from = to;
        }
    }
}

/// Samples of its clip `p` leaves out at its start, as far as known.
fn skipped(p: &Placement) -> u64 {
    match p.skip {
        Skip::At(at) | Skip::RisingFrom { from: at, .. } => at as u64,
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Cello, CelloTechnique, Clarinet, Claves, Event, Flute, Guitar, Harp, Harpsichord,
        Instrument, InstrumentKind, Lead, Metronome, Micros, PalmMute, Part, Piano, Pitch,
        PlainTone, Session, Strength, Style, Timeline, Track, TrackHit, TrackNote,
    };

    fn estimated(session: &Session, track: &Track) -> f64 {
        let mut timeline = Timeline::new(session.sample_rate()).unwrap();
        timeline.add(Part::track(session, track).unwrap()).unwrap();
        timeline.estimate()
    }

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
        let open = [
            Instrument::Piano(Piano::default()),
            Instrument::Harpsichord(Harpsichord::default()),
            Instrument::Harp(Harp::default()),
            Instrument::Guitar(Guitar::default()),
            Instrument::Flute(Flute::default()),
            Instrument::Clarinet(Clarinet::default()),
            Instrument::PlainTone(PlainTone::default()),
            Instrument::Cello(Cello::default()),
            Instrument::Cello(Cello::default().technique(CelloTechnique::Pizzicato)),
        ]
        .map(|instrument| (instrument, PalmMute::OFF));
        let muted = [PalmMute::USUAL, PalmMute::FIRM]
            .map(|palm| (Instrument::Guitar(Guitar::default()), palm));
        for (instrument, palm) in open.into_iter().chain(muted) {
            let kind = instrument.kind();
            for (style, events, within) in [
                (Style::Melody, &line, 1.5),
                (Style::Harmony(Lead::Highest), &chords, 2.0),
            ] {
                if kind == InstrumentKind::Cello && style != Style::Melody {
                    continue;
                }
                let mut events = events.clone();
                for event in &mut events {
                    if let Event::Note(note) = event {
                        note.palm_mute = palm;
                    }
                }
                let track = Track::new(instrument.clone(), style, events);
                let (got, want) = (estimated(&session, &track), measured(&session, &track));
                assert!((got - want).abs() < within, "{kind:?}: {got} for {want}");
                let louder = estimated(&session, &track.gain_db(-7.0));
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
                let got = estimated(&session, &track);
                assert!((got - measured(&session, &track)).abs() < 1.0);
            }
        }
    }

    /// Over keys, as no two bows are alike; also of notes too short to fill the
    /// loudest 400 ms.
    #[test]
    fn comes_near_the_notes_of_the_cello() {
        let session = Session::new(24_000).unwrap();
        for length in [60, 100, 200, 500, 1500] {
            let off = (38..=74).step_by(2).map(|key| {
                let note = TrackNote::new(Pitch::Key(key), Micros(0), Micros::from_millis(length));
                let cello = Instrument::Cello(crate::Cello::default());
                let track = Track::new(cello, Style::Single, vec![Event::Note(note)]);
                estimated(&session, &track) - measured(&session, &track)
            });
            let mean = off.sum::<f64>() / 19.0;
            assert!(mean.abs() < 2.0, "{length} ms: {mean}");
        }
    }

    #[test]
    fn is_the_same_wherever_the_track_starts() {
        let session = Session::new(48_000).unwrap().__heard_at_once();
        let loudness = |start: i64| {
            let note = |key, at| {
                let start = Micros(start + at);
                Event::Note(TrackNote::new(Pitch::Key(key), start, Micros(400_000)))
            };
            let notes = vec![note(60, 0), note(64, 400_000), note(60, 2_000_000)];
            let track = Track::new(Instrument::Harp(Harp::default()), Style::Melody, notes);
            estimated(&session, &track)
        };
        // Microseconds since 1970: no memory is taken for the time before.
        assert_eq!(loudness(1_766_000_000_000_000), loudness(0));
    }

    #[test]
    fn estimates_a_timeline_as_it_is_mixed() {
        let session = Session::new(24_000).unwrap();
        let (at, length) = (Micros::from_millis(250), Micros::from_millis(500));
        let track = |key| {
            let note = TrackNote::new(Pitch::Key(key), at, length);
            let harp = Instrument::Harp(Harp::default());
            Track::new(harp, Style::Melody, vec![Event::Note(note)])
        };
        let empty = Timeline::new(24_000).unwrap().unlimited();
        assert_eq!(empty.estimate(), f64::NEG_INFINITY);
        let near = |parts: Vec<Part>, within: f64| {
            let mut timeline = empty.clone();
            for part in parts {
                timeline.add(part).unwrap();
            }
            let got = timeline.estimate();
            while timeline.render_next(0).unwrap() {}
            let want = timeline.measure().unwrap().loudest;
            assert!((got - want).abs() < within, "{got} for {want}");
            got
        };
        let part = |key| Part::track(&session, &track(key)).unwrap();
        let one = near(vec![part(60)], 1.0);
        let twice = near(vec![part(60), part(60)], 1.0);
        assert!((twice - one - 20.0 * 2f64.log10()).abs() < 1e-9);
        let apart = near(vec![part(60), part(60).at(Micros(3_000_000))], 1.0);
        assert!((apart - one).abs() < 0.5);
        let softer = near(vec![part(60), part(67).gain_db(-60.0)], 1.0);
        assert!((softer - one).abs() < 0.01);

        let sine: Vec<f32> = (0..24_000)
            .map(|i| (0.25 * (f64::from(i) * 0.13).sin()) as f32)
            .collect();
        let sine = Part::audio(sine, 24_000).unwrap();
        near(vec![sine.clone()], 0.01);
        near(
            vec![sine.clone(), sine.at(Micros(1_050_000)).gain_db(-3.0)],
            0.1,
        );
    }

    #[test]
    fn is_infinitely_low_where_nothing_sounds() {
        let session = Session::new(48_000).unwrap().__heard_at_once();
        let track = Track::new(Instrument::Harp(Harp::default()), Style::Melody, vec![]);
        assert_eq!(estimated(&session, &track), f64::NEG_INFINITY);
    }
}
