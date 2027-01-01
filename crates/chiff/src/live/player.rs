//! The half of a live instrument that plays, on the audio thread.

use core::fmt;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use crate::instrument::InstrumentKind;
use crate::live::event::{LiveEvent, LiveNote};
use crate::live::limiter::Limiter;
use crate::live::slurs::{Crossing, Held, SPEAKS};
use crate::live::sounds::{Inbox, Request, Sounds, Struck, VOICES};
use crate::live::voice::{LATEST_MS, Shared, Voice};
use crate::plan::TOUCHING;
use crate::signal::from_db;
use crate::time::{Micros, samples_for};

/// How long a note fades out under a new stroke on its key: a string the
/// new stroke takes over, as the planner has a piano's, and a pipe or a breath.
const TAKEN_OVER_MS: usize = 80;
const RESTRUCK_MS: usize = 10;

/// How long a gain takes to change.
const GLIDE_MS: usize = 20;

/// Where the clock starts: late enough that a note whose first samples are left
/// out began after 0.
const SINCE: u64 = 1 << 32;

/// The highest gain, as a track's.
const MAX_GAIN_DB: f64 = 48.0;

/// Plays the keys of a [`crate::Live`], block by block, in mono.
///
/// Neither [`LivePlayer::play`] nor [`LivePlayer::fill`] allocates, locks,
/// waits or fails. Dropping it frees its buffers: do so off the audio
/// thread.
///
/// Keys often come in on another thread than the audio callback's. Send them
/// over as [`LiveEvent`]s, by a [`std::sync::mpsc::sync_channel`] say, and play
/// them at the start of the callback.
pub struct LivePlayer {
    sounds: Arc<Sounds>,
    inbox: Inbox,
    pub(super) voices: Vec<Option<Voice>>,
    /// Of the note struck last.
    token: u64,
    clock: u64,
    pedal: bool,
    /// Whether keys are slurred, one note sounding at a time.
    slurs: bool,
    /// The keys down where they are.
    held: Held,
    /// When the note struck last was let go, by the clock.
    let_go_at: u64,
    gain: Glide,
    lead: usize,
    limiter: Limiter,
    /// The cell being given, and how much of it is.
    cell: Vec<f32>,
    given: usize,
}

struct Glide {
    now: f32,
    to: f32,
    step: f32,
}

impl fmt::Debug for LivePlayer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LivePlayer")
            .field("sounds", &self.sounds)
            .finish_non_exhaustive()
    }
}

fn gain_of(db: f64) -> f32 {
    if db.is_nan() {
        return 1.0;
    }
    from_db(db.min(MAX_GAIN_DB)) as f32
}

impl LivePlayer {
    pub(super) fn new(sounds: Arc<Sounds>, inbox: Inbox) -> LivePlayer {
        let cell = (sounds.sample_rate as usize).div_ceil(1000);
        LivePlayer {
            inbox,
            voices: (0..VOICES).map(|_| None).collect(),
            token: 0,
            clock: SINCE,
            pedal: false,
            slurs: sounds.slurs().is_some(),
            held: Held::new(),
            let_go_at: 0,
            gain: Glide {
                now: 1.0,
                to: 1.0,
                step: 0.0,
            },
            lead: 10 * cell,
            limiter: Limiter::new(cell),
            cell: vec![0.0; cell],
            given: cell,
            sounds,
        }
    }

    /// The session's rate.
    pub fn sample_rate(&self) -> u32 {
        self.sounds.sample_rate
    }

    /// Does `event` now, within a millisecond of the next sample
    /// [`LivePlayer::fill`] gives. For events within a block, fill it in
    /// pieces.
    ///
    /// Nothing is refused: a key the instrument has not is silent, the end of a note
    /// that does not sound does nothing, and a gain that is not a number is 0 dB.
    pub fn play(&mut self, event: LiveEvent) {
        match event {
            LiveEvent::On(note) if self.slurs => self.slur(note),
            LiveEvent::On(note) => self.strike(note),
            LiveEvent::Off(key) if self.slurs => self.slur_back(key),
            LiveEvent::Off(key) => {
                let pedal = self.pedal;
                self.each(|voice| {
                    if voice.struck.key == key && voice.is_held() {
                        voice.down = false;
                        if !pedal {
                            voice.let_go();
                        }
                    }
                });
            }
            LiveEvent::Pedal(pedal) => {
                self.pedal =
                    pedal.depth() >= 50 && self.sounds.instrument().kind() == InstrumentKind::Piano;
                if !self.pedal {
                    self.each(|voice| {
                        if !voice.down {
                            voice.let_go();
                        }
                    });
                }
            }
            LiveEvent::Slurs(slurs) => {
                let slurs = slurs && self.sounds.slurs().is_some();
                if slurs != self.slurs {
                    self.play(LiveEvent::AllOff);
                    self.slurs = slurs;
                }
            }
            LiveEvent::Gain(db) => {
                self.gain.to = gain_of(db);
                self.gain.step = (self.gain.to - self.gain.now) / GLIDE_MS as f32;
            }
            LiveEvent::AllOff => {
                self.held.clear();
                let pedal = self.pedal;
                self.each(|voice| {
                    voice.down = false;
                    if !pedal {
                        voice.let_go();
                    }
                });
            }
            LiveEvent::Silence => {
                self.held.clear();
                self.pedal = false;
                let over = self.cell.len() * RESTRUCK_MS;
                self.each(|voice| voice.fade_out(over));
            }
        }
    }

    /// Fills `out` with the next samples: silence where nothing sounds.
    pub fn fill(&mut self, out: &mut [f32]) {
        // A release can start in the next block at the earliest.
        let least = out.len() + 10 * self.cell.len();
        self.lead = self.lead.max(least.min(LATEST_MS * self.cell.len()));
        let mut out = out;
        while !out.is_empty() {
            if self.given == self.cell.len() {
                self.mix();
                self.given = 0;
            }
            let count = out.len().min(self.cell.len() - self.given);
            let (now, rest) = out.split_at_mut(count);
            now.copy_from_slice(&self.cell[self.given..][..count]);
            self.given += count;
            out = rest;
        }
    }

    /// Whether nothing sounds.
    pub fn is_silent(&self) -> bool {
        self.voices.iter().flatten().all(|voice| voice.token == 0)
    }

    fn each(&mut self, act: impl FnMut(&mut Voice)) {
        self.voices.iter_mut().flatten().for_each(act);
    }

    fn strike(&mut self, note: LiveNote) {
        let Some(struck) = self.sounds.strike(note.key, note.emphasis) else {
            return;
        };
        let strings = self.sounds.closing().fades().is_none();
        let over = if strings { TAKEN_OVER_MS } else { RESTRUCK_MS } * self.cell.len();
        self.each(|voice| {
            if voice.struck.key == note.key {
                voice.fade_out(over);
            }
        });
        self.start(struck, note.gain_db, |voice| voice);
    }

    /// Strikes a key where one note sounds at a time: slurred to from the one
    /// that sounds, if any.
    fn slur(&mut self, note: LiveNote) {
        let Some(struck) = self.sounds.strike(note.key, note.emphasis) else {
            return;
        };
        self.held.strike(note);
        let restruck = RESTRUCK_MS * self.cell.len();
        let rate = self.sounds.sample_rate;
        let count = |time: Micros| samples_for(time, rate) as usize;
        let (clock, let_go_at, token) = (self.clock, self.let_go_at, self.token);
        let before = self.voices.iter_mut().flatten();
        let before = before
            .filter(|voice| voice.token != 0)
            .find(|voice| voice.token == token);
        let Some(before) = before else {
            return self.start(struck, note.gain_db, |voice| voice);
        };
        let joined = before.is_held() || clock - let_go_at <= count(TOUCHING) as u64;
        if !joined || before.struck.key == note.key {
            before.fade_out(restruck);
            return self.start(struck, note.gain_db, |voice| voice);
        }
        if !before.has_begun()
            || (before.slurs_over().is_none() && before.sounded() < count(SPEAKS))
        {
            // It takes the place of the one before, slurred to if that was.
            let (waits, over) = (before.waits, before.slurs_over());
            before.fade_out(restruck);
            return self.start(struck, note.gain_db, |voice| match over {
                Some(over) => voice.slurred(waits, over),
                None => voice,
            });
        }
        let sounded = before.sounded() as i64 * 1_000_000 / i64::from(rate);
        let slurs = self.sounds.slurs().expect("slurred only where it slurs");
        let Crossing {
            out_from,
            out_over,
            in_from,
            in_over,
        } = slurs.crossing(self.sounds.hz(struck), Micros(sounded), rate);
        before.fade_out_after(out_from, out_over);
        self.start(struck, note.gain_db, |voice| {
            voice.slurred(in_from, in_over)
        });
    }

    /// Lets `key` go where one note sounds at a time.
    fn slur_back(&mut self, key: u8) {
        self.held.let_go(key);
        let (token, clock) = (self.token, self.clock);
        let sounding = self
            .voices
            .iter_mut()
            .flatten()
            .find(|voice| voice.token == token && voice.struck.key == key && voice.is_held());
        let Some(voice) = sounding else { return };
        if let Some(before) = self.held.last() {
            return self.slur(before);
        }
        voice.down = false;
        voice.let_go();
        self.let_go_at = clock;
    }

    /// Starts a note, as `joined` has it.
    fn start(&mut self, struck: Struck, gain_db: f64, joined: impl FnOnce(Voice) -> Voice) {
        // Each key has one note that does not give way, and there are more
        // voices than keys: without a free one a key is struck again and again
        // within 80 ms, and may be left out.
        let Some(free) = self.voices.iter().position(Option::is_none) else {
            return;
        };
        self.token += 1;
        self.voices[free] = Some(joined(Voice::new(struck, self.token, gain_of(gain_db))));
        self.sounds.playing[free].store(self.token, Ordering::Release);
    }

    /// Mixes the next cell.
    fn mix(&mut self) {
        let LivePlayer {
            sounds,
            inbox,
            voices,
            lead,
            cell,
            ..
        } = self;
        let mut spend = |samples| {
            inbox.spent.try_send(samples).err().map(|full| match full {
                std::sync::mpsc::TrySendError::Full(samples)
                | std::sync::mpsc::TrySendError::Disconnected(samples) => samples,
            })
        };
        while let Ok(answer) = inbox.answers.try_recv() {
            let mut shared = Shared {
                sounds,
                lead,
                send: &mut |_| false,
                spend: &mut spend,
            };
            match &mut voices[answer.voice] {
                Some(voice) if voice.token == answer.token => {
                    voice.take(answer.let_go, answer.samples, &mut shared);
                }
                _ => {
                    spend(answer.samples);
                }
            }
        }
        cell.fill(0.0);
        for (at, place) in voices.iter_mut().enumerate() {
            let Some(voice) = place else { continue };
            let mut shared = Shared {
                sounds,
                lead,
                send: &mut |request| {
                    let request = Request {
                        voice: at,
                        ..request
                    };
                    inbox.requests.try_send(request).is_ok()
                },
                spend: &mut spend,
            };
            let more = voice.mix(cell, self.clock, &mut shared);
            if voice.token == 0 {
                sounds.playing[at].store(0, Ordering::Release);
            }
            if !more {
                *place = None;
            }
        }
        self.gain.glide(cell);
        self.limiter.hold(cell);
        self.clock += cell.len() as u64;
        self.sounds.clock.store(self.clock, Ordering::Release);
    }
}

impl Glide {
    /// `cell` at the gain, a step nearer to where it goes at its end.
    fn glide(&mut self, cell: &mut [f32]) {
        let left = self.to - self.now;
        let end = if self.step == 0.0 || left.abs() <= self.step.abs() * 1.5 {
            self.to
        } else {
            self.now + self.step
        };
        if self.now != 1.0 || end != 1.0 {
            let step = (end - self.now) / cell.len() as f32;
            for (i, sample) in cell.iter_mut().enumerate() {
                *sample *= self.now + step * i as f32;
            }
        }
        self.now = end;
    }
}

#[cfg(test)]
impl LivePlayer {
    pub(super) fn sounding(&self) -> usize {
        let voices = self.voices.iter().flatten();
        voices.filter(|voice| voice.token != 0).count()
    }
}
