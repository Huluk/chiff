//! Attack points against what is rendered: where the sound first comes within
//! 10 dB of the level it builds up to; in runs and tracks, that the pitch of a
//! note does so, or takes over from the one before, when it is written.

use chiff::{
    Cello, Clarinet, Event, Flute, FluteKind, FluteSound, Guitar, GuitarAttack, Harp, Harpsichord,
    Instrument, Lead, Micros, Note, Onset, Organ, OrganStop, OrganTouch, Part, Piano, PianoKind,
    Pitch, PlainTone, Registration, Renderer, Run, Session, Singer, Sound, Step, Style, Timeline,
    Track, TrackNote, Voice,
};

const RATE: u32 = 48_000;

/// Whether a sound keeps its level or dies away, which says what it builds up
/// to: its level from 0.3 to 0.8 s, or its loudest.
#[derive(Clone, Copy, PartialEq)]
enum Lasts {
    On,
    DyingAway,
}

/// In ms, by the power over a period around each sample.
fn rendered(samples: &[f32], hz: f64, lasts: Lasts) -> f64 {
    let around = ((f64::from(RATE) / hz) as usize).max(96) / 2;
    let mut sums = vec![0.0];
    for &sample in &samples[..RATE as usize] {
        sums.push(sums[sums.len() - 1] + f64::from(sample).powi(2));
    }
    let count = samples.len().min(RATE as usize);
    let power = |from: usize, to: usize| (sums[to] - sums[from]) / (to - from) as f64;
    let at = |i: usize| {
        let (from, to) = (i.saturating_sub(around), (i + around).min(count));
        (sums[to] - sums[from]) / (2 * around) as f64
    };
    let full = match lasts {
        Lasts::On => power(14_400, 38_400),
        Lasts::DyingAway => (0..count).map(at).fold(0.0, f64::max),
    };
    let start = (0..count).find(|&i| at(i) >= full / 10.0).unwrap();
    start as f64 * 1000.0 / f64::from(RATE)
}

/// How much later, in ms, the notes of `instrument` at `keys` start than
/// computed: the median, and the furthest from 0.
fn late(instrument: Instrument, keys: &[i32], lasts: Lasts, onset: Onset) -> (f64, f64) {
    let mut renderer = Renderer::new(RATE).unwrap().with_data(chiff_organ::data());
    let mut late = Vec::new();
    for &key in keys {
        for seed in 0..3 {
            let hz = 440.0 * 2f64.powf(f64::from(key - 69) / 12.0);
            let note = Note::new(instrument.clone(), hz, Micros(1_100_000));
            let note = note.seed(seed).onset(onset);
            let computed = renderer.attack_point(&note).unwrap().0 as f64 / 1000.0;
            let sound = renderer.render(&Sound::Note(note)).unwrap();
            late.push(rendered(&sound.samples, hz, lasts) - computed);
        }
    }
    late.sort_by(f64::total_cmp);
    let furthest = late.iter().fold(0.0, |a: f64, b| a.max(b.abs()));
    (late[late.len() / 2], furthest)
}

fn check(name: &str, late: (f64, f64), median: f64, furthest: f64) {
    assert!(
        late.0.abs() <= median && late.1 <= furthest,
        "{name}: median {:.1} ms late, furthest {:.1} ms",
        late.0,
        late.1
    );
}

/// A few ms: the strings' beats and the body's ringing are not computed.
#[test]
fn struck_and_plucked_notes_start_where_computed() {
    let piano = |kind| Instrument::Piano(Piano::default().kind(kind));
    let guitar = |attack| Instrument::Guitar(Guitar::default().attack(attack));
    let harpsichord = Instrument::Harpsichord(Harpsichord::default());
    for (name, instrument, keys) in [
        ("grand", piano(PianoKind::Grand), [36, 60, 84]),
        ("upright", piano(PianoKind::Upright), [36, 60, 84]),
        ("harp", Instrument::Harp(Harp::default()), [40, 60, 80]),
        ("harpsichord", harpsichord, [36, 60, 84]),
        ("finger", guitar(GuitarAttack::Finger), [40, 55, 70]),
        ("pick", guitar(GuitarAttack::Pick), [40, 55, 70]),
    ] {
        let late = late(instrument, &keys, Lasts::DyingAway, Onset::Natural);
        check(name, late, 5.0, 10.0);
    }
}

/// The level of a blown, bowed or sung note wavers as it goes on, so that
/// single ones lie further off; a bow's bite is each time another.
#[test]
fn held_notes_start_where_computed() {
    let organ = |stops| Instrument::Organ(Organ::default().registration(stops));
    let voice = |singer| Instrument::Voice(Voice::new(singer));
    let flute = |sound| Instrument::Flute(Flute::default().sound(sound));
    let clarinet = || Instrument::Clarinet(Clarinet::default());
    let own = Onset::Natural;
    let tongued = Onset::Tongued {
        attack_fraction: 0.4,
    };
    let bass = FluteSound::Only(FluteKind::Bass);
    for (name, instrument, keys, onset, furthest) in [
        (
            "plain",
            Instrument::PlainTone(PlainTone::default()),
            [40, 60, 80],
            own,
            5.0,
        ),
        ("flute", flute(FluteSound::Blend), [60, 72, 84], own, 20.0),
        ("bass flute", flute(bass), [48, 55, 60], own, 20.0),
        (
            "tongued flute",
            flute(FluteSound::Blend),
            [60, 72, 84],
            tongued,
            20.0,
        ),
        ("clarinet", clarinet(), [40, 60, 80], own, 6.0),
        ("tongued clarinet", clarinet(), [40, 60, 80], tongued, 6.0),
        (
            "cello",
            Instrument::Cello(Cello::default()),
            [38, 50, 62],
            own,
            20.0,
        ),
        (
            "light organ",
            organ(Registration::LIGHT),
            [36, 60, 84],
            own,
            8.0,
        ),
        (
            "bright organ",
            organ(Registration::BRIGHT),
            [36, 60, 84],
            own,
            8.0,
        ),
        ("man", voice(Singer::male()), [43, 52, 62], own, 10.0),
        ("woman", voice(Singer::female()), [57, 67, 77], own, 10.0),
    ] {
        check(
            name,
            late(instrument, &keys, Lasts::On, onset),
            8.0,
            furthest,
        );
    }
}

fn hz_of(key: u8) -> f64 {
    440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0)
}

/// How strong the first partial at `hz` is around each ms of `samples`, over
/// six of its periods.
fn strength(samples: &[f32], hz: f64) -> Vec<f64> {
    let turn = std::f64::consts::TAU * hz / f64::from(RATE);
    let (mut re, mut im) = (vec![0.0], vec![0.0]);
    for (i, &sample) in samples.iter().enumerate() {
        let (sin, cos) = (turn * i as f64).sin_cos();
        re.push(re[i] + f64::from(sample) * cos);
        im.push(im[i] + f64::from(sample) * sin);
    }
    let half = (3.0 * f64::from(RATE) / hz) as usize;
    (0..samples.len())
        .step_by(RATE as usize / 1000)
        .map(|i| {
            let (from, to) = (i.saturating_sub(half), (i + half).min(samples.len()));
            (re[to] - re[from]).hypot(im[to] - im[from])
        })
        .collect()
}

/// Whether the tone of `samples` around each ms is above `hz`, between two
/// pitches it goes over from and to: by which way its phase turns against it.
fn above(samples: &[f32], hz: f64) -> Vec<bool> {
    let turn = std::f64::consts::TAU * hz / f64::from(RATE);
    let mut wave: Vec<(f64, f64)> = samples
        .iter()
        .enumerate()
        .map(|(i, &sample)| {
            let (sin, cos) = (turn * i as f64).sin_cos();
            (f64::from(sample) * cos, -f64::from(sample) * sin)
        })
        .collect();
    // Three times the mean of 5 ms leaves what is near `hz`.
    let half = RATE as usize / 400;
    for _ in 0..3 {
        let mut sums = vec![(0.0, 0.0)];
        for (i, &(re, im)) in wave.iter().enumerate() {
            sums.push((sums[i].0 + re, sums[i].1 + im));
        }
        for (i, value) in wave.iter_mut().enumerate() {
            let (from, to) = (i.saturating_sub(half), (i + half).min(sums.len() - 1));
            *value = (sums[to].0 - sums[from].0, sums[to].1 - sums[from].1);
        }
    }
    (0..samples.len())
        .step_by(RATE as usize / 1000)
        .map(|i| {
            let (a, b) = (
                wave[i.saturating_sub(24)],
                wave[(i + 24).min(wave.len() - 1)],
            );
            b.1 * a.0 - b.0 * a.1 > 0.0
        })
        .collect()
}

/// `keys` in turn, `length` ms each, one every `apart` ms from 100 ms on.
struct Line {
    keys: Vec<u8>,
    length: i64,
    apart: i64,
}

impl Line {
    fn start(&self, i: usize) -> i64 {
        100 + i as i64 * self.apart
    }

    fn run(&self, instrument: &Instrument) -> Run {
        let ms = Micros::from_millis;
        let mut steps = vec![Step::rest(ms(100))];
        for &key in &self.keys {
            steps.push(Step::note(hz_of(key), ms(self.length)));
            if self.apart > self.length {
                steps.push(Step::rest(ms(self.apart - self.length)));
            }
        }
        Run::new(instrument.clone(), steps)
    }

    fn track(&self, instrument: &Instrument, style: Style) -> Track {
        let ms = Micros::from_millis;
        let note = |(i, &key)| {
            let note = TrackNote::new(Pitch::Key(key), ms(self.start(i)), ms(self.length));
            Event::Note(note)
        };
        let events = self.keys.iter().enumerate().map(note).collect();
        Track::new(instrument.clone(), style, events).seed(1)
    }

    /// How much later than written, in ms, the notes start in `samples`, whose
    /// time starts at `lead_in`: those attacked, and those slurred, as the
    /// instrument slurs what is shorter than `slurs`.
    fn late(&self, samples: &[f32], lead_in: usize, slurs: i64) -> [Vec<f64>; 2] {
        let strengths: Vec<_> = self.keys[..2]
            .iter()
            .map(|&key| strength(samples, hz_of(key)))
            .collect();
        let middle = (hz_of(self.keys[0]) * hz_of(self.keys[1])).sqrt();
        let above = above(samples, middle);
        let lead_in = lead_in as f64 * 1000.0 / f64::from(RATE);
        let length = self.length as usize;
        let slurred = self.apart == self.length && self.length < slurs;
        let mut late = [Vec::new(), Vec::new()];
        for i in 0..self.keys.len() {
            let written = self.start(i) as f64 + lead_in;
            let start = written as usize;
            let own = &strengths[i % 2];
            let attacked = i == 0 || !slurred;
            let found = if attacked {
                let held = &own[start + length / 3..start + length * 3 / 4];
                let full = held.iter().sum::<f64>() / held.len() as f64;
                // Its pitch may ring on from two notes before.
                let below = |&ms: &usize| own[ms] < full * 0.1f64.sqrt();
                (start - 80..start + length / 3).rfind(below)
            } else {
                let up = self.keys[i] > self.keys[i - 1];
                (start - 40..start + length).find(|&ms| above[ms] == up)
            };
            late[usize::from(!attacked)].push(found.unwrap() as f64 - written);
        }
        late
    }
}

fn mixed(session: &Session, track: &Track) -> (Vec<f32>, usize) {
    let mut timeline = Timeline::new(RATE).unwrap();
    timeline.add(Part::track(session, track).unwrap()).unwrap();
    while timeline.render_next(0).unwrap() {}
    let mut samples = vec![0.0; timeline.samples() as usize];
    timeline.mixer().fill(&mut samples);
    (samples, timeline.lead_in() as usize)
}

/// Notes a tritone apart, whose partials keep out of each other's way: held,
/// parted by rests, and short, so that they are slurred where the instrument
/// slurs. Single notes lie further off, by a bow's bite or what the note before
/// leaves sounding at the pitch.
#[test]
fn notes_of_runs_and_tracks_start_when_written() {
    let session = Session::new(RATE).unwrap().with_data(chiff_organ::data());
    let mut renderer = session.renderer();
    let mut slurred = Vec::new();
    // One stop, whose first partial is most of it: that is what is followed.
    let gedackt = Registration::new(&[OrganStop::Gedackt8]);
    let organ = Organ::default()
        .registration(gedackt)
        .touch(OrganTouch::Legato);
    for (name, instrument, key, slurs) in [
        ("flute", Instrument::Flute(Flute::default()), 67, 120),
        (
            "clarinet",
            Instrument::Clarinet(Clarinet::default()),
            60,
            120,
        ),
        ("cello", Instrument::Cello(Cello::default()), 62, 180),
        ("organ", Instrument::Organ(organ), 60, 0),
        (
            "voice",
            Instrument::Voice(Voice::new(Singer::female())),
            62,
            i64::MAX,
        ),
        ("guitar", Instrument::Guitar(Guitar::default()), 55, 0),
        ("piano", Instrument::Piano(Piano::default()), 60, 0),
        ("harp", Instrument::Harp(Harp::default()), 60, 0),
    ] {
        let mut late = [Vec::new(), Vec::new()];
        for (length, apart) in [(450, 450), (400, 800), (120, 120), (90, 90)] {
            // Its pipes speak on for 80 ms into the next note.
            if name == "organ" && length < 200 {
                continue;
            }
            let keys = [key, key + 6].repeat(3);
            let line = Line {
                keys,
                length,
                apart,
            };
            let mut played = Vec::new();
            if let Ok(run) = renderer.render(&Sound::Run(line.run(&instrument))) {
                played.push((run.samples, run.lead_in));
            }
            for style in [Style::Melody, Style::Harmony(Lead::Equal)] {
                let track = line.track(&instrument, style);
                if Part::track(&session, &track).is_ok() {
                    played.push(mixed(&session, &track));
                }
            }
            assert!(played.len() > 1);
            for (samples, lead_in) in played {
                let each = line.late(&samples, lead_in, slurs);
                for (all, more) in late.iter_mut().zip(each) {
                    all.extend(more);
                }
            }
        }
        for (what, mut late) in ["attacked", "slurred"].into_iter().zip(late) {
            late.sort_by(f64::total_cmp);
            let (Some(&median), count) = (late.get(late.len() / 2), late.len()) else {
                continue;
            };
            let near = late.iter().filter(|late| late.abs() <= 16.0).count();
            assert!(
                median.abs() <= 8.0 && near * 4 >= count * 3,
                "{name}, {what}: median {median:.1} ms late, {near} of {count} near; {late:.0?}"
            );
            if what == "slurred" {
                slurred.push(name);
            }
        }
    }
    assert_eq!(slurred, ["flute", "clarinet", "cello", "voice"]);
}
