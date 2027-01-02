//! One note played live, from its key going down to its last sample.

use crate::live::sounds::{Answer, HELD, Part, Rendered, Request, Sounds, Struck, Wanted};
use crate::synth::rise;
use crate::time::{Micros, samples_for};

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

/// How late a slur on a string may be after its key: later, the key is plucked.
const SLUR_LATEST_MS: usize = 50;

/// How long a string takes from one gain to the next, as in a track.
const REACHED: Micros = Micros(3_000);

pub(super) struct Voice {
    /// The key it sounds, or is being slurred to.
    pub(super) struck: Struck,
    /// The one it was struck as, of which its start is.
    pub(super) plucked: Struck,
    /// Of this note alone; 0 where the voice is free.
    pub(super) token: u64,
    gain: f32,
    /// Another gain before, and the sample from which on it goes over.
    gain_before: Option<(f32, usize)>,
    /// The player's clock where its first sample was.
    began: Option<u64>,
    /// How many of its samples have sounded.
    played: usize,
    /// Its key is down.
    pub(super) down: bool,
    /// It is to end, its key up and no pedal holding it.
    let_go: bool,
    /// By the player's clock, when it is let go if no key is slurred to before.
    lets_go_at: Option<u64>,
    /// How often its string has been slurred on.
    step: u32,
    /// The slur asked for, and the one wanted after it.
    asked_slur: Option<Slur>,
    wanted_slur: Option<Slur>,
    /// Its sample that its key starts at.
    since: usize,
    asked_start: bool,
    /// More than its start, once rendered.
    longer: Option<Part>,
    /// Longer still, or slurred on.
    taking_over: Option<TakingOver>,
    /// How many of [`HELD`] are asked for.
    asked: usize,
    /// Where it was when its release was asked for last.
    asked_release: Option<usize>,
    /// From this sample on it goes on as its release.
    release: Option<Part>,
    fade: Option<Fade>,
    /// It is slurred to, rising over so many samples from where it is read from on.
    slurred: Option<usize>,
    /// Where that is, once known.
    entry: usize,
    /// How many samples it waits before it sounds.
    pub(super) waits: usize,
}

/// Slurred to on a string, its key down since `since` by the player's clock.
#[derive(Clone, Copy)]
struct Slur {
    gain: f32,
    since: u64,
}

/// Samples that go on for those before, from sample `from` on over `over`.
struct TakingOver {
    part: Part,
    from: usize,
    over: usize,
    /// Another sound, not more of the same.
    slurs: bool,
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

/// Gives the samples of `part` away; it is back where there is no room.
fn spend(part: Part, shared: &mut Shared) -> Option<Part> {
    let Part { at, samples } = part;
    (shared.spend)(samples).map(|samples| Part { at, samples })
}

fn ms(count: usize, rate: u32) -> usize {
    count * rate as usize / 1000
}

impl Voice {
    pub(super) fn new(struck: Struck, token: u64, gain: f32) -> Voice {
        Voice {
            struck,
            plucked: struck,
            token,
            gain,
            gain_before: None,
            began: None,
            played: 0,
            down: true,
            let_go: false,
            lets_go_at: None,
            step: 0,
            asked_slur: None,
            wanted_slur: None,
            since: 0,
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
        self.token != 0 && !self.let_go && (self.fade.is_none() || self.is_slurring())
    }

    fn is_slurring(&self) -> bool {
        self.asked_slur.or(self.wanted_slur).is_some()
    }

    /// Slurs its string to `struck` as soon as it is rendered.
    pub(super) fn slur_to(&mut self, struck: Struck, gain: f32, since: u64) {
        self.struck = struck;
        self.wanted_slur = Some(Slur { gain, since });
        self.down = true;
        self.lets_go_at = None;
    }

    /// Whether the slur it waits for comes too late, at `clock`.
    pub(super) fn slurs_too_late(&self, clock: u64, rate: u32) -> bool {
        let latest = ms(SLUR_LATEST_MS, rate) as u64;
        // Of several keys the last.
        let slur = self.wanted_slur.or(self.asked_slur);
        slur.is_some_and(|slur| clock.saturating_sub(slur.since) > latest)
    }

    /// Gives up its string over `over` samples: what is struck anew for the key it
    /// was to be slurred to, its key up or down as it is here.
    pub(super) fn plucks_instead(&mut self, struck: Struck, over: usize) -> Voice {
        let slur = self.wanted_slur.or(self.asked_slur);
        let gain = slur.map_or(self.gain, |slur| slur.gain);
        let plucked = Voice {
            down: self.down,
            let_go: self.let_go,
            lets_go_at: self.lets_go_at,
            ..Voice::new(struck, 0, gain)
        };
        self.give_way(over);
        plucked
    }

    pub(super) fn is_ending(&self) -> bool {
        self.fade.is_some() || self.release.is_some()
    }

    pub(super) fn let_go(&mut self) {
        self.let_go = true;
    }

    /// Lets it go at `clock`, unless its string is slurred on before.
    pub(super) fn let_go_at(&mut self, clock: u64) {
        self.lets_go_at = Some(clock);
    }

    /// Silent after `over` samples, whatever it was to be slurred to.
    pub(super) fn give_way(&mut self, over: usize) {
        (self.asked_slur, self.wanted_slur) = (None, None);
        self.fade_out(over);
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
    pub(super) fn take(&mut self, answer: Answer, shared: &mut Shared) {
        let Answer {
            step,
            rendered,
            part,
            ..
        } = answer;
        let refused = match rendered {
            Rendered::Slurred => match self.asked_slur.filter(|_| step == self.step + 1) {
                // It fades out, its samples having run out.
                Some(_) if self.fade.is_some() => Some(part),
                Some(slur) => {
                    self.slurred_on(slur, part, shared);
                    None
                }
                None => Some(part),
            },
            // Of a note since slurred from.
            _ if step != self.step || self.asked_slur.is_some() => Some(part),
            Rendered::Released if self.release.is_some() || self.fade.is_some() => Some(part),
            // Past what there is of the note before.
            Rendered::Released if part.at > self.there(shared.sounds) => {
                self.fade_out(self.there(shared.sounds).saturating_sub(self.played));
                Some(part)
            }
            Rendered::Released if part.at >= self.played => {
                self.in_time(part.at, shared);
                self.release = Some(part);
                None
            }
            Rendered::Released => {
                self.late(shared);
                Some(part)
            }
            Rendered::Held if self.taking_over.is_none() => {
                self.taking_over = Some(TakingOver {
                    from: self.played.max(part.at),
                    over: ms(TAKES_OVER_MS, shared.sounds.sample_rate),
                    part,
                    slurs: false,
                });
                None
            }
            Rendered::Held => Some(part),
        };
        // Asked for once at a time, there is always room; else freed here.
        if let Some(part) = refused {
            (shared.spend)(part.samples);
        }
    }

    /// What was asked for from sample `at` on is there early enough: next time
    /// nearly as soon again.
    fn in_time(&self, at: usize, shared: &mut Shared) {
        if at - self.played > *shared.lead / 2 {
            *shared.lead -= *shared.lead / 16;
        }
    }

    /// Goes on as `part`, its string slurred to another key.
    fn slurred_on(&mut self, slur: Slur, part: Part, shared: &mut Shared) {
        let rate = shared.sounds.sample_rate;
        // The same sound, whichever goes on.
        if let Some(next) = self.taking_over.take() {
            let before = self.longer.replace(next.part);
            before.and_then(|part| (shared.spend)(part.samples));
        }
        let over = if part.at >= self.played {
            self.in_time(part.at, shared);
            0
        } else {
            *shared.lead = (*shared.lead * 2).min(ms(LATEST_MS, rate));
            ms(TAKES_OVER_MS, rate)
        };
        let from = part.at.max(self.played);
        self.gain_before = Some((self.gain, from));
        self.gain = slur.gain;
        self.since = part.at;
        self.taking_over = Some(TakingOver {
            part,
            from,
            over,
            slurs: true,
        });
        self.step += 1;
        self.asked = 0;
        self.asked_slur = None;
    }

    /// How long it can sound with what is rendered.
    fn there(&self, sounds: &Sounds) -> usize {
        match (&self.taking_over, &self.longer) {
            (Some(next), _) => next.part.end(),
            (_, Some(longer)) => longer.end(),
            _ => sounds.start(self.plucked).map_or(0, <[f32]>::len),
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
        let Some(start) = shared.sounds.start(self.plucked) else {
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
                self.entry = shared.sounds.entry(self.plucked, start);
                self.played = self.entry;
                return clock - self.played as u64;
            }
            // The harp's finger is on the string for 14 ms, in silence, before it
            // slips off. Live that would only be late.
            let silent = start.iter().take_while(|sample| **sample == 0.0).count();
            self.played = silent - silent % cell.len();
            clock - self.played as u64
        });
        if self.lets_go_at.is_some_and(|at| at <= clock) {
            self.let_go();
        }
        self.ask_for_more(began, clock, shared);

        let now = |i: usize| match &self.longer {
            Some(longer) => longer.get(i),
            None => start.get(i).copied(),
        };
        let until = self.release.as_ref().map_or(usize::MAX, Part::end);
        let faded = self.fade.map_or(usize::MAX, |fade| fade.end());
        for (i, out) in (self.played..).zip(cell.iter_mut()) {
            if i >= until || i >= faded {
                break;
            }
            let sample = match (&self.release, &self.taking_over) {
                (Some(release), _) if i >= release.at => release.get(i).unwrap_or(0.0),
                (
                    _,
                    Some(TakingOver {
                        part, from, over, ..
                    }),
                ) if i >= *from => {
                    let next = part.get(i).unwrap_or(0.0);
                    match now(i) {
                        Some(now) if i - from < *over => {
                            now + (next - now) * ((i - from) as f32 / *over as f32)
                        }
                        _ => next,
                    }
                }
                _ => now(i).unwrap_or(0.0),
            };
            let fade = self.fade.map_or(1.0, |fade| fade.at(i) as f32);
            let risen = match self.slurred {
                Some(over) if i - self.entry < over => {
                    rise((i - self.entry) as f64 / over as f64) as f32
                }
                _ => 1.0,
            };
            *out += sample * self.gain_at(i, rate) * fade * risen;
        }
        self.played += cell.len();
        if self.played >= until.min(faded) {
            self.token = 0;
            return self.give_back(shared);
        }
        // What it took over from is given back once there is room.
        let taken = |next: &TakingOver| self.played >= next.from + next.over;
        if self.taking_over.as_ref().is_some_and(taken) {
            self.longer = self.longer.take().and_then(|old| spend(old, shared));
            if self.longer.is_none() {
                self.longer = self.taking_over.take().map(|next| next.part);
            }
        }
        true
    }

    fn gain_at(&self, i: usize, rate: u32) -> f32 {
        let over = samples_for(REACHED, rate) as usize;
        match self.gain_before {
            Some((before, from)) if i < from + over => {
                let gone = rise(i.saturating_sub(from) as f64 / over as f64) as f32;
                before + (self.gain - before) * gone
            }
            _ => self.gain,
        }
    }

    /// Asks for its slur, its release, or for more of it before what there is runs out.
    fn ask_for_more(&mut self, began: u64, clock: u64, shared: &mut Shared) {
        if self.is_ending() {
            return;
        }
        let rate = shared.sounds.sample_rate;
        let there = self.there(shared.sounds);
        let left = there.saturating_sub(self.played);
        // One after the other: the slur before is to sound first.
        let waits = self.asked_slur.is_some() || self.taking_over.as_ref().is_some_and(|n| n.slurs);
        if self.wanted_slur.is_some() && !waits {
            let (to, lead) = (self.struck, *shared.lead);
            let wanted = Wanted::Slur { to, began, lead };
            if self.ask(wanted, clock + lead as u64, shared) {
                self.asked_slur = self.wanted_slur.take();
            }
        }
        let slurring = self.is_slurring();
        if self.let_go && !slurring {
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
        // Of the key it sounds.
        let rendered = there - self.since.min(there);
        if left <= ms(RUNS_OUT_MS, rate) {
            self.fade_out(left);
        } else if left < (rendered / 4).max(ms(SPARE_MS, rate))
            && self.taking_over.is_none()
            && !slurring
            && let Some(&length) = HELD.get(self.asked)
            && samples_for(length, rate) as usize > rendered
        {
            // Needed well before the last sample.
            let by = clock + left as u64 / 2;
            if self.asked_for(rendered, rate) && self.ask(Wanted::Held(length), by, shared) {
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
        let slurs = matches!(wanted, Wanted::Slur { .. });
        (shared.send)(Request {
            voice: 0,
            token: self.token,
            step: self.step + u32::from(slurs),
            struck: self.plucked,
            by,
            wanted,
        })
    }

    /// Whether it still has samples to give back, for want of room.
    fn give_back(&mut self, shared: &mut Shared) -> bool {
        self.longer = self.longer.take().and_then(|part| spend(part, shared));
        if let Some(next) = self.taking_over.take() {
            let kept = spend(next.part, shared);
            self.taking_over = kept.map(|part| TakingOver { part, ..next });
        }
        self.release = self.release.take().and_then(|part| spend(part, shared));
        self.longer.is_some() || self.taking_over.is_some() || self.release.is_some()
    }
}

#[cfg(test)]
impl Voice {
    /// How often its string has been slurred on, and its sample that was from last.
    pub(super) fn slurred_since(&self) -> (u32, usize) {
        (self.step, self.since)
    }
}
