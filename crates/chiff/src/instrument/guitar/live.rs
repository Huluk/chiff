//! A string slurred on while nobody knows yet how long its notes last: rendered
//! on from the state it is in, not from its pluck.

use crate::instrument::{Guitar, GuitarAttack};
use crate::math::{max, note_of};
use crate::synth::let_go::{Level, Ringing};
use crate::synth::{TAPS, double_rate, render_rate};
use crate::time::{Micros, samples_for};

use super::body::Body;
use super::kinds::kind;
use super::palm::PalmMute;
use super::run::{finger_for, loudness};
use super::strings::{Plucked, Slur, Stroke, slurs_over};
use super::{RELEASE, RELEASE_FADE, key_on, strings_at};

/// A note of a string slurred on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Fingered {
    pub(crate) hz: f64,
    pub(crate) emphasis: f64,
}

/// A string plucked and slurred on, as it sounds now. Its samples are counted from
/// those of its first note's.
pub(crate) struct OnString {
    guitar: Guitar,
    string: usize,
    sample_rate: u32,
    /// The rate it is rendered at.
    rate: u32,
    body: Body,
    /// Of its first note, which all have.
    level: Level,
    note: Fingered,
    /// The gain that makes its note as loud as the first.
    gain: f64,
    sounding: Plucked,
    /// The sample at `rate` its note starts at, and the one from which on it
    /// rings freely.
    from: usize,
    settled: usize,
    /// What the body's resonators last put out before `settled`.
    states: Vec<(f64, f64)>,
}

impl OnString {
    /// The string of `first`, plucked at sample 0; `level` is that note's.
    pub(crate) fn plucked(
        guitar: &Guitar,
        first: Fingered,
        level: Level,
        sample_rate: u32,
    ) -> OnString {
        let rate = render_rate(sample_rate);
        let body = Body::new(kind(guitar.kind).modes, rate);
        let string = strings_at(guitar, &[first.hz])[0];
        let stroke = stroke(guitar, string, first, 1.0);
        let sounding = Plucked::new(kind(guitar.kind), &body, &stroke, 0, rate);
        let settled = sounding.settles();
        let mut force = vec![0.0; settled];
        sounding.pull(&mut force, usize::MAX, rate);
        let states = body.board.drive(&force, &mut vec![0.0; settled]);
        OnString {
            guitar: guitar.clone(),
            string,
            sample_rate,
            rate,
            body,
            level,
            note: first,
            gain: 1.0,
            sounding,
            from: 0,
            settled,
            states,
        }
    }

    /// Slurs to `next` at sample `at`, or as soon after it as the note before has
    /// settled: gives the sample and `count` samples from there on.
    pub(crate) fn slur(&mut self, next: Fingered, at: usize, count: usize) -> (usize, Vec<f32>) {
        let at = self.soonest(at);
        let start = at / self.times() - TAPS;
        // Where the interpolation to the full rate no longer reaches back before `at`.
        let from = at.div_ceil(self.times()) + TAPS;
        let (before, damping) = self.ringing(start);
        let states = self.states_at(start);

        let gain = 1.0 / self.loudness(next) * self.loudness(self.note) * self.gain;
        let semitones = note_of(next.hz) - note_of(self.note.hz);
        let rung = from - self.from - self.sounding.starts();
        let slur = Slur {
            finger: finger_for(semitones),
            held: self.sounding.held(),
            after: rung as f64 / f64::from(self.rate),
            semitones: semitones.abs(),
            gain: gain / self.gain,
        };
        let kind = kind(self.guitar.kind);
        let stroke = stroke(&self.guitar, self.string, next, gain);
        let sounding = Plucked::slurred(kind, &self.body, &stroke, &slur, 0, self.rate);

        let over = slurs_over(self.rate);
        let mut force = before.force(0, from + over - start, usize::MAX, damping);
        Plucked::pass(&mut force[from - start..], over);
        sounding.pull(&mut force[from - start..], usize::MAX, self.rate);
        let mut sound = force.clone();
        self.states = self.body.board.drive_on(&states, &force, &mut sound);
        (self.note, self.gain, self.sounding) = (next, gain, sounding);
        (self.from, self.settled) = (from, from + over);

        let until = (at + count).div_ceil(self.times()) + TAPS;
        let until = until.max(self.settled);
        sound.extend(self.free(self.settled, until, until));
        (at, self.finished(sound, start, at, count, 0))
    }

    /// Its note held on: the sample from which on it can be rendered, and `count`
    /// samples from there on.
    pub(crate) fn hold(&self, count: usize) -> (usize, Vec<f32>) {
        let at = self.soonest(0);
        let start = at / self.times() - TAPS;
        let until = (at + count).div_ceil(self.times()) + TAPS;
        let sound = self.free(start, until, until);
        (at, self.finished(sound, start, at, count, 0))
    }

    /// What sounds of it from sample `at` on, or as soon after it as its note has
    /// settled, damped there as in a track; gives that sample too.
    pub(crate) fn let_go(&self, at: usize) -> (usize, Vec<f32>) {
        let at = self.soonest(at);
        let count = samples_for(RELEASE, self.sample_rate) as usize;
        let start = at / self.times() - TAPS;
        let damped = at.div_ceil(self.times()) + TAPS;
        let until = (at + count).div_ceil(self.times()) + TAPS;
        let sound = self.free(start, until, damped);
        let fade = samples_for(RELEASE_FADE, self.sample_rate) as usize;
        (at, self.finished(sound, start, at, count, fade))
    }

    fn times(&self) -> usize {
        (self.sample_rate / self.rate) as usize
    }

    /// The first sample from `at` on that can be changed.
    fn soonest(&self, at: usize) -> usize {
        at.max(self.times() * (self.settled + TAPS))
    }

    /// The string from sample `start` at its rate on, and how it is damped.
    fn ringing(&self, start: usize) -> (Ringing, f64) {
        self.sounding.ringing(start - self.from, self.rate)
    }

    /// What the body's resonators last put out before sample `start` at its rate.
    fn states_at(&self, start: usize) -> Vec<(f64, f64)> {
        let (strings, _) = self.ringing(self.settled);
        strings.states(&self.body.board, &self.states, start - self.settled)
    }

    /// The samples at its rate from `start` to `until`, the string damped from `damped` on.
    fn free(&self, start: usize, until: usize, damped: usize) -> Vec<f64> {
        let span = start - self.settled..until - self.settled;
        let strings = [self.ringing(self.settled)];
        let damped = damped - self.settled;
        self.body
            .board
            .radiate_from(&self.states, &strings, span, damped)
    }

    /// The `count` samples from `at` on of `sound`, which starts at sample `start` of
    /// its rate, at the note's level, the last `fade` faded out.
    fn finished(
        &self,
        sound: Vec<f64>,
        start: usize,
        at: usize,
        count: usize,
        fade: usize,
    ) -> Vec<f32> {
        let times = self.times();
        let sound = if times == 2 {
            double_rate(&sound)
        } else {
            sound
        };
        let mut out = Vec::with_capacity(count);
        let sound = &sound[at - times * start..][..count];
        self.level.finish(sound, fade, &mut out);
        out
    }

    fn loudness(&self, note: Fingered) -> f64 {
        let kind = kind(self.guitar.kind);
        let stroke = stroke(&self.guitar, self.string, note, 1.0);
        let plucked = Plucked::new(kind, &self.body, &stroke, 0, self.rate);
        loudness(plucked.held(), &self.body, self.rate)
    }
}

/// `note` on `string` of `guitar`, seed 0.
fn stroke(guitar: &Guitar, string: usize, note: Fingered, gain: f64) -> Stroke {
    Stroke {
        string,
        hz: note.hz,
        key: key_on(guitar, note.hz),
        start: Micros(0),
        attack: guitar.attack.unwrap_or(GuitarAttack::Finger),
        strummed: false,
        palm: PalmMute::OFF,
        emphasis: note.emphasis,
        gain,
        place: 1.0,
    }
}

/// How many semitones above the open string it is plucked on `hz` lies.
pub(crate) fn fret_of(guitar: &Guitar, hz: f64) -> f64 {
    let string = strings_at(guitar, &[hz])[0];
    max(
        0.0,
        key_on(guitar, hz) - kind(guitar.kind).strings[string].open,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instrument::GuitarKind;
    use crate::instrument::guitar::Alone;
    use crate::pitch::hz_of;
    use crate::plan::legato::{Step, StepNote};
    use crate::renderer::Scratch;
    use crate::sound::Join;

    const KINDS: [GuitarKind; 3] = [
        GuitarKind::ArchTop,
        GuitarKind::FlatTop,
        GuitarKind::Classical,
    ];

    fn level_of(guitar: &Guitar, first: Fingered, rate: u32) -> Level {
        let alone = Alone {
            guitar,
            hz: first.hz,
            emphasis: first.emphasis,
            palm: PalmMute::OFF,
            seed: 0,
        };
        alone.level(rate, &mut Scratch::default())
    }

    /// The farthest `a` and `b` are apart, against the peak of `b`.
    fn apart(a: &[f32], b: &[f32]) -> f32 {
        let peak = b.iter().fold(0.0f32, |peak, x| peak.max(x.abs()));
        let apart = a.iter().zip(b).map(|(a, b)| (a - b).abs());
        apart.fold(0.0, f32::max) / peak
    }

    /// Slurred on from the state it is in, a string sounds as in a track, where all
    /// of it is rendered from the pluck: also at the end of a long trill, held on
    /// and let go.
    #[test]
    fn is_the_string_of_a_track() {
        let trill: Vec<(f64, f64, i64)> = (0..41)
            .map(|i| (64.0 + 2.0 * f64::from(i % 2), 0.0, 90))
            .collect();
        let lines = [
            trill,
            vec![(52.0, 0.5, 700), (54.0, -0.5, 40), (55.0, 0.0, 900)],
            vec![(69.0, 0.0, 300), (65.0, 1.0, 300), (67.0, -1.0, 2_000)],
        ];
        for (kind, rate) in KINDS.into_iter().zip([48_000, 44_100, 24_000]) {
            let guitar = Guitar::default().kind(kind);
            for line in &lines {
                let fingered = |&(key, emphasis, _): &(f64, f64, i64)| Fingered {
                    hz: hz_of(key),
                    emphasis,
                };
                let steps: Vec<Step> = (0..)
                    .zip(line)
                    .map(|(i, note)| {
                        Step::Note(StepNote {
                            hz: hz_of(note.0),
                            length: Micros::from_millis(note.2),
                            join: if i == 0 { Join::Auto } else { Join::Slur },
                            phone: None,
                        })
                    })
                    .collect();
                let emphases: Vec<f64> = line.iter().map(|note| note.1).collect();
                let mut track = Vec::new();
                let scratch = &mut Scratch::default();
                let palm = PalmMute::OFF;
                let out = &mut track;
                crate::instrument::guitar::render_slurred(
                    &guitar, &steps, &emphases, palm, 0, rate, scratch, out,
                );

                let first = fingered(&line[0]);
                let level = level_of(&guitar, first, rate);
                let mut string = OnString::plucked(&guitar, first, level, rate);
                let times = string.times();
                let late = string.sounding.starts();
                let (mut now, mut live) = (0, Vec::new());
                let (mut from, mut next) = string.hold(rate as usize);
                live.resize(from, 0.0);
                for (i, note) in line.iter().enumerate() {
                    now += note.2;
                    let end = samples_for(Micros::from_millis(now), string.rate) as usize;
                    let last = i + 1 == line.len();
                    // As in the track, where it is let go without that delay.
                    let at = times * (end + if last { 0 } else { late } - TAPS);
                    live.truncate(from);
                    live.extend(&next);
                    if last {
                        (from, next) = string.hold(3 * rate as usize);
                        live.truncate(from);
                        live.extend(&next);
                        let (let_go, release) = string.let_go(at);
                        assert_eq!(let_go, at);
                        live.truncate(at);
                        live.extend(release);
                    } else {
                        let count = rate as usize;
                        (from, next) = string.slur(fingered(&line[i + 1]), at, count);
                        assert_eq!(from, at);
                    }
                }
                // Before the first slur the noise of the finger: `hold` leaves it out.
                let after = times * (string_start(&guitar, first, rate) + TAPS);
                let until = live.len().min(track.len()) - samples_for(RELEASE_FADE, rate) as usize;
                let apart = apart(&live[after..until], &track[after..until]);
                assert!(apart < 1e-5, "{kind:?} {} notes: {apart}", line.len());
            }
        }
    }

    fn string_start(guitar: &Guitar, first: Fingered, rate: u32) -> usize {
        OnString::plucked(guitar, first, level_of(guitar, first, rate), rate).settled
    }
}
