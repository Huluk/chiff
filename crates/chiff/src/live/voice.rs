//! One note played live, from its key going down to its last sample.

use crate::live::sounds::{HELD, Request, Sounds, Struck, Wanted};
use crate::synth::rise;
use crate::time::samples_for;

/// Samples of a sound longer than the one before take over from it in this
/// many ms: the same to the bit but for the flute's lowest notes.
const TAKES_OVER_MS: usize = 20;

/// How long a note fades out whose samples run out.
const RUNS_OUT_MS: usize = 80;

/// How much of what is rendered is left at least when more is asked for.
const SPARE_MS: usize = 300;

/// How late a release may be at most; a note whose release is later fades out.
pub(super) const LATEST_MS: usize = 400;

/// How long it fades out then.
const GIVES_UP_MS: usize = 150;

pub(super) struct Voice {
    pub(super) struck: Struck,
    /// Of this note alone; 0 where the voice is free.
    pub(super) token: u64,
    gain: f32,
    /// The player's clock where its first sample was.
    began: Option<u64>,
    /// How many of its samples have sounded.
    played: usize,
    /// Its key is down.
    pub(super) down: bool,
    /// It is to end, its key up and no pedal holding it.
    let_go: bool,
    asked_start: bool,
    /// More than its start, once rendered.
    longer: Option<Vec<f32>>,
    /// Longer still, taking over from sample `.1` on.
    taking_over: Option<(Vec<f32>, usize)>,
    /// How many of [`HELD`] are asked for.
    asked: usize,
    /// Where it was when its release was asked for last.
    asked_release: Option<usize>,
    /// From this sample on it goes on as its release.
    release: Option<(usize, Vec<f32>)>,
    fade: Option<Fade>,
    /// It is slurred to, rising over so many samples from where it is read from on.
    slurred: Option<usize>,
    /// Where that is, once known.
    entry: usize,
    /// How many samples it waits before it sounds.
    pub(super) waits: usize,
}

/// Falling silent from sample `from` on over `over`, from `level`, which it has
/// until then.
#[derive(Clone, Copy)]
struct Fade {
    from: usize,
    over: usize,
    level: f64,
}

impl Fade {
    fn end(&self) -> usize {
        self.from + self.over
    }

    fn at(&self, i: usize) -> f64 {
        if i <= self.from {
            return self.level;
        }
        self.level * rise(self.end().saturating_sub(i) as f64 / self.over as f64)
    }
}

/// What of a player every voice needs.
pub(super) struct Shared<'a> {
    pub(super) sounds: &'a Sounds,
    /// How many samples a release is asked for ahead.
    pub(super) lead: &'a mut usize,
    pub(super) send: &'a mut dyn FnMut(Request) -> bool,
    /// Gives samples away; back where there is no room.
    pub(super) spend: &'a mut dyn FnMut(Vec<f32>) -> Option<Vec<f32>>,
}

fn ms(count: usize, rate: u32) -> usize {
    count * rate as usize / 1000
}

impl Voice {
    pub(super) fn new(struck: Struck, token: u64, gain: f32) -> Voice {
        Voice {
            struck,
            token,
            gain,
            began: None,
            played: 0,
            down: true,
            let_go: false,
            asked_start: false,
            longer: None,
            taking_over: None,
            asked: 0,
            asked_release: None,
            release: None,
            fade: None,
            slurred: None,
            entry: 0,
            waits: 0,
        }
    }

    /// Slurred to: after `waits` samples it rises over `over`, without its attack.
    pub(super) fn slurred(self, waits: usize, over: usize) -> Voice {
        Voice {
            slurred: Some(over.max(1)),
            waits,
            ..self
        }
    }

    pub(super) fn slurs_over(&self) -> Option<usize> {
        self.slurred
    }

    /// Whether any of it has sounded.
    pub(super) fn has_begun(&self) -> bool {
        self.began.is_some()
    }

    /// How many samples of it have sounded.
    pub(super) fn sounded(&self) -> usize {
        self.played - self.entry
    }

    /// Whether a key or the pedal still acts on it.
    pub(super) fn is_held(&self) -> bool {
        self.token != 0 && !self.let_go && self.fade.is_none()
    }

    pub(super) fn is_ending(&self) -> bool {
        self.fade.is_some() || self.release.is_some()
    }

    pub(super) fn let_go(&mut self) {
        self.let_go = true;
    }

    /// Silent after `over` samples, or sooner if it was to be.
    pub(super) fn fade_out(&mut self, over: usize) {
        self.fade_out_after(0, over);
    }

    /// Silent `over` samples after the next `after`, or sooner if it was to be.
    /// One not heard yet never is.
    pub(super) fn fade_out_after(&mut self, after: usize, over: usize) {
        if !self.has_begun() {
            self.token = 0;
            return;
        }
        let fade = Fade {
            from: self.played + after,
            over: over.max(1),
            // It may be fading already.
            level: self.fade.map_or(1.0, |fade| fade.at(self.played)),
        };
        if self.fade.is_none_or(|before| fade.end() < before.end()) {
            self.fade = Some(fade);
        }
    }

    /// Takes in what was asked for.
    pub(super) fn take(&mut self, let_go: Option<usize>, samples: Vec<f32>, shared: &mut Shared) {
        let refused = match let_go {
            Some(_) if self.release.is_some() || self.fade.is_some() => Some(samples),
            // Past what there is of the note before.
            Some(at) if at > self.there(shared.sounds) => {
                self.fade_out(self.there(shared.sounds).saturating_sub(self.played));
                Some(samples)
            }
            Some(at) if at >= self.played => {
                // Early enough: next time nearly as soon again.
                if at - self.played > *shared.lead / 2 {
                    *shared.lead -= *shared.lead / 16;
                }
                self.release = Some((at, samples));
                None
            }
            Some(_) => {
                self.late(shared);
                Some(samples)
            }
            None if self.taking_over.is_none() => {
                self.taking_over = Some((samples, self.played));
                None
            }
            None => Some(samples),
        };
        // Asked for once at a time, there is always room; else freed here.
        if let Some(samples) = refused {
            (shared.spend)(samples);
        }
    }

    /// How long it can sound with what is rendered.
    fn there(&self, sounds: &Sounds) -> usize {
        match (&self.taking_over, &self.longer) {
            (Some((next, _)), _) => next.len(),
            (_, Some(longer)) => longer.len(),
            _ => sounds.start(self.struck).map_or(0, <[f32]>::len),
        }
    }

    /// Its release came too late, or not at all.
    fn late(&mut self, shared: &mut Shared) {
        let rate = shared.sounds.sample_rate;
        let latest = ms(LATEST_MS, rate);
        if *shared.lead >= latest {
            self.fade_out(ms(GIVES_UP_MS, rate));
        }
        *shared.lead = (*shared.lead * 2).min(latest);
        self.asked_release = None;
    }

    /// Adds its next samples to `cell`, the player's clock at `clock`, and
    /// asks for those to come. Gives false once it is over and has given its
    /// samples back.
    pub(super) fn mix(&mut self, cell: &mut [f32], clock: u64, shared: &mut Shared) -> bool {
        let rate = shared.sounds.sample_rate;
        if self.token == 0 {
            return self.give_back(shared);
        }
        if self.waits >= cell.len() {
            self.waits -= cell.len();
            return true;
        }
        let Some(start) = shared.sounds.start(self.struck) else {
            if !self.asked_start {
                self.asked_start = self.ask(Wanted::Start, clock, shared);
            }
            return true;
        };
        let waits = core::mem::take(&mut self.waits);
        let clock = clock + waits as u64;
        let cell = &mut cell[waits..];
        let began = *self.began.get_or_insert_with(|| {
            if self.slurred.is_some() {
                self.entry = shared.sounds.entry(self.struck, start);
                self.played = self.entry;
                return clock - self.played as u64;
            }
            // The harp's finger is on the string for 14 ms, in silence, before it
            // slips off. Live that would only be late.
            let silent = start.iter().take_while(|sample| **sample == 0.0).count();
            self.played = silent - silent % cell.len();
            clock - self.played as u64
        });
        self.ask_for_more(began, clock, shared);

        let takes_over = ms(TAKES_OVER_MS, rate);
        let now = self.longer.as_deref().unwrap_or(start);
        let until = match (&self.release, &self.fade) {
            (Some((at, release)), _) => at + release.len(),
            _ => usize::MAX,
        };
        let faded = self.fade.map_or(usize::MAX, |fade| fade.end());
        for (i, out) in (self.played..).zip(cell.iter_mut()) {
            if i >= until || i >= faded {
                break;
            }
            let sample = match (&self.release, &self.taking_over) {
                (Some((at, release)), _) if i >= *at => release[i - at],
                (_, Some((next, from))) => {
                    let next = next.get(i).copied().unwrap_or(0.0);
                    match now.get(i) {
                        Some(now) if i - from < takes_over => {
                            now + (next - now) * ((i - from) as f32 / takes_over as f32)
                        }
                        _ => next,
                    }
                }
                _ => now.get(i).copied().unwrap_or(0.0),
            };
            let fade = self.fade.map_or(1.0, |fade| fade.at(i) as f32);
            let risen = match self.slurred {
                Some(over) if i - self.entry < over => {
                    rise((i - self.entry) as f64 / over as f64) as f32
                }
                _ => 1.0,
            };
            *out += sample * self.gain * fade * risen;
        }
        self.played += cell.len();
        if self.played >= until.min(faded) {
            self.token = 0;
            return self.give_back(shared);
        }
        // What it took over from is given back once there is room.
        let taken = |from: usize| self.played >= from + takes_over;
        if self.taking_over.as_ref().is_some_and(|next| taken(next.1)) {
            self.longer = self.longer.take().and_then(|old| (shared.spend)(old));
            if self.longer.is_none() {
                self.longer = self.taking_over.take().map(|(next, _)| next);
            }
        }
        true
    }

    /// Asks for its release, or for more of it before what there is runs out.
    fn ask_for_more(&mut self, began: u64, clock: u64, shared: &mut Shared) {
        if self.is_ending() {
            return;
        }
        let rate = shared.sounds.sample_rate;
        let there = self.there(shared.sounds);
        let left = there.saturating_sub(self.played);
        if self.let_go {
            if let Some(over) = shared.sounds.closing().fades() {
                let over = samples_for(over, rate) as usize;
                self.fade_out(over.min(left));
                return;
            }
            let lead = *shared.lead;
            if self
                .asked_release
                .is_some_and(|at| self.played > at + 4 * lead)
            {
                self.late(shared);
            }
            if self.asked_release.is_none() && self.fade.is_none() {
                let lead = *shared.lead;
                let wanted = Wanted::Release { began, lead };
                if self.ask(wanted, clock + lead as u64, shared) {
                    self.asked_release = Some(self.played);
                }
            }
        }
        if left <= ms(RUNS_OUT_MS, rate) {
            self.fade_out(left);
        } else if left < (there / 4).max(ms(SPARE_MS, rate))
            && self.taking_over.is_none()
            && let Some(&length) = HELD.get(self.asked)
            && samples_for(length, rate) as usize > there
        {
            // Needed well before the last sample.
            let by = clock + left as u64 / 2;
            if self.asked_for(there, rate) && self.ask(Wanted::Held(length), by, shared) {
                self.asked += 1;
            }
        }
    }

    /// Whether all that was asked for so far is there, `there` samples.
    fn asked_for(&self, there: usize, rate: u32) -> bool {
        self.asked
            .checked_sub(1)
            .is_none_or(|last| samples_for(HELD[last], rate) as usize <= there)
    }

    fn ask(&self, wanted: Wanted, by: u64, shared: &mut Shared) -> bool {
        (shared.send)(Request {
            voice: 0,
            token: self.token,
            struck: self.struck,
            by,
            wanted,
        })
    }

    /// Whether it still has samples to give back, for want of room.
    fn give_back(&mut self, shared: &mut Shared) -> bool {
        self.longer = self.longer.take().and_then(|s| (shared.spend)(s));
        if let Some((samples, from)) = self.taking_over.take() {
            self.taking_over = (shared.spend)(samples).map(|samples| (samples, from));
        }
        if let Some((at, samples)) = self.release.take() {
            self.release = (shared.spend)(samples).map(|samples| (at, samples));
        }
        self.longer.is_some() || self.taking_over.is_some() || self.release.is_some()
    }
}
