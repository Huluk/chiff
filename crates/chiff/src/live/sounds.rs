//! What the notes played live are made of, rendered off the audio thread.
//!
//! The two sides share no lock: the player asks and is answered through
//! bounded channels, of which it only ever tries the end nobody waits at, and
//! reads the starts of the keys once they are set.

use core::fmt;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use crate::error::Error;
use crate::instrument::guitar::Alone;
use crate::instrument::guitar::live::{Fingered, OnString};
use crate::instrument::{Capability, Closing, Guitar, Instrument, PalmMute};
use crate::live::slurs::{Neck, Slurs};
use crate::plan::{MIN_CLIP, Pitch, Session, Skip, coda, shortest_of};
use crate::renderer::{Data, MAX_NOTE, Renderer};
use crate::sound::{Note, Sound};
use crate::synth::let_go::Levels;
use crate::time::{Micros, samples_for};

/// How much of each key is rendered ahead, at least.
pub(super) const START: Micros = Micros(400_000);

/// How much more of it at least past where a note slurred to is read from, so that
/// there is time to render more.
const SLURRED_START: Micros = Micros(300_000);

/// How long a note that is held on is rendered next, from its start each
/// time: each render costs less than the time it leaves for the next.
pub(super) const HELD: [Micros; 3] = [Micros(4_000_000), Micros(16_000_000), MAX_NOTE];

/// How much of a note slurred to on a string is rendered at first.
const SLURRED: Micros = Micros(500_000);

/// The notes that may sound at once, those giving way to a new stroke on
/// their key included.
pub(super) const VOICES: usize = 192;

/// How many messages wait at most: a voice has an extension and a release
/// asked for at a time.
const QUEUE: usize = 4 * VOICES;

pub(super) const KEYS: usize = 128;

/// Emphases from −1 to 1 in quarters.
const EMPHASES: usize = 9;
const PLAIN: usize = EMPHASES / 2;

/// The keys of a piano, the ones [`Live::ready`](super::Live::ready) waits
/// for; others are rendered when they are played.
const KEYBOARD: std::ops::RangeInclusive<u8> = 21..=108;

/// The sound of a key at an emphasis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Struck {
    pub(super) key: u8,
    emphasis: u8,
}

impl Struck {
    fn place(self) -> usize {
        usize::from(self.key) * EMPHASES + usize::from(self.emphasis)
    }

    pub(super) fn emphasis(self) -> f64 {
        (f64::from(self.emphasis) - PLAIN as f64) / PLAIN as f64
    }
}

/// What the player asks for.
#[derive(Debug, Clone, Copy)]
pub(super) struct Request {
    pub(super) voice: usize,
    /// The note the voice plays: where it plays another by now, nothing is
    /// rendered.
    pub(super) token: u64,
    /// How often its string has been slurred on, with what is wanted.
    pub(super) step: u32,
    /// What it was struck as at first.
    pub(super) struck: Struck,
    /// By the player's clock, in samples, when it is needed.
    pub(super) by: u64,
    pub(super) wanted: Wanted,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Wanted {
    /// The start of a key not rendered yet.
    Start,
    /// The note held longer.
    Held(Micros),
    /// The release of a note that began at sample `began` of the player's clock,
    /// let go `lead` samples after it is begun to be rendered.
    Release { began: u64, lead: usize },
    /// The string slurred on to `to`, `lead` samples after that is begun to be rendered.
    Slur { to: Struck, began: u64, lead: usize },
}

#[derive(Debug)]
pub(super) struct Answer {
    pub(super) voice: usize,
    pub(super) token: u64,
    pub(super) step: u32,
    pub(super) rendered: Rendered,
    pub(super) part: Part,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Rendered {
    Held,
    Released,
    Slurred,
}

/// Samples of a note from its sample `at` on.
#[derive(Debug)]
pub(super) struct Part {
    pub(super) at: usize,
    pub(super) samples: Vec<f32>,
}

impl Part {
    pub(super) fn end(&self) -> usize {
        self.at + self.samples.len()
    }

    /// Sample `i` of the note, if it is there.
    pub(super) fn get(&self, i: usize) -> Option<f32> {
        self.samples.get(i.checked_sub(self.at)?).copied()
    }
}

/// The string of a voice that has been slurred on, `step` times.
struct Slurred {
    token: u64,
    step: u32,
    string: OnString,
}

/// The player's ends of the channels.
pub(super) struct Inbox {
    pub(super) requests: SyncSender<Request>,
    pub(super) answers: Receiver<Answer>,
    /// Samples it is done with, freed on the other side.
    pub(super) spent: SyncSender<Vec<f32>>,
}

#[derive(Default)]
struct Start {
    taken: AtomicBool,
    samples: OnceLock<Vec<f32>>,
}

struct Desk {
    requests: Receiver<Request>,
    waiting: Vec<Request>,
    spent: Receiver<Vec<f32>>,
}

pub(super) struct Sounds {
    instrument: Instrument,
    pub(super) sample_rate: u32,
    data: Data,
    levels: Arc<Levels>,
    /// How it slurs, if it does.
    slurs: Option<Slurs>,
    /// Where each key at each emphasis is read from where slurred to
    /// ([`Slurs::entry`]): worked out ahead, as that allocates. Empty without slurs.
    entries: Vec<(Micros, Micros)>,
    /// Where its keys lie on the strings, if it slurs on those.
    neck: Option<Neck>,
    /// The string each voice plays, once slurred on. The player never looks.
    strings: Vec<Mutex<Option<Slurred>>>,
    /// The pitch of each key, none where it has none.
    hz: Vec<Option<f64>>,
    starts: Vec<Start>,
    /// The starts rendered ahead, in this order: the first `plain` at an
    /// emphasis of 0.
    order: Vec<Struck>,
    plain: usize,
    next: AtomicUsize,
    desk: Mutex<Desk>,
    answers: SyncSender<Answer>,
    /// Samples the player has mixed.
    pub(super) clock: AtomicU64,
    /// The token of the note each voice plays.
    pub(super) playing: Vec<AtomicU64>,
}

impl fmt::Debug for Sounds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sounds")
            .field("instrument", &self.instrument)
            .field("sample_rate", &self.sample_rate)
            .finish_non_exhaustive()
    }
}

impl Sounds {
    pub(super) fn new(
        session: &Session,
        instrument: &Instrument,
    ) -> Result<(Sounds, Inbox), Error> {
        session.check()?;
        if !instrument.supports(Capability::Live) {
            return Err(Error::Unsupported {
                instrument: instrument.kind(),
                what: Capability::Live,
            });
        }
        // Its open strings, and those that ring along, tuned as in a track.
        let instrument = &session.strung(instrument.clone());
        let renderer = session.renderer();
        let mut hz = Vec::with_capacity(KEYS);
        for key in 0..KEYS as u8 {
            let checked = session.hz(Pitch::Key(key), 0).and_then(|hz| {
                let note = note(instrument, key, hz, 0.0, START);
                renderer.check(&Sound::Note(note)).map(|()| hz)
            });
            hz.push(match checked {
                Ok(hz) => Some(hz),
                Err(Error::InvalidPitch { .. } | Error::InvalidKey { .. }) => None,
                Err(error) => return Err(error),
            });
        }
        let mut keys: Vec<u8> = KEYBOARD.filter(|k| hz[usize::from(*k)].is_some()).collect();
        keys.sort_by_key(|key| key.abs_diff(64));
        let mut emphases: Vec<usize> = match instrument.supports(Capability::Emphasis) {
            true => (0..EMPHASES).collect(),
            false => vec![PLAIN],
        };
        emphases.sort_by_key(|emphasis| emphasis.abs_diff(PLAIN));
        let order = emphases
            .iter()
            .flat_map(|&emphasis| {
                let emphasis = emphasis as u8;
                keys.iter().map(move |&key| Struck { key, emphasis })
            })
            .collect();
        let (requests, asked) = sync_channel(QUEUE);
        let (answers, answered) = sync_channel(QUEUE);
        let (spent, freed) = sync_channel(QUEUE);
        let slurs = Slurs::of(instrument);
        let entries = slurs.iter().flat_map(|slurs| {
            let struck = (0..KEYS as u8)
                .flat_map(|key| (0..EMPHASES as u8).map(move |emphasis| Struck { key, emphasis }));
            struck.map(|struck| {
                let hz = hz[usize::from(struck.key)];
                hz.map_or((Micros(0), Micros(0)), |hz| {
                    slurs.entry(hz, struck.emphasis())
                })
            })
        });
        let entries = entries.collect();
        let neck = match instrument {
            Instrument::Guitar(guitar) => Some(Neck::of(guitar, &hz)),
            _ => None,
        };
        let sounds = Sounds {
            instrument: instrument.clone(),
            sample_rate: session.sample_rate(),
            data: session.data().clone(),
            levels: Arc::default(),
            slurs,
            entries,
            neck,
            strings: (0..VOICES).map(|_| Mutex::default()).collect(),
            hz,
            starts: (0..KEYS * EMPHASES).map(|_| Start::default()).collect(),
            order,
            plain: keys.len(),
            next: AtomicUsize::new(0),
            desk: Mutex::new(Desk {
                requests: asked,
                waiting: Vec::new(),
                spent: freed,
            }),
            answers,
            clock: AtomicU64::new(0),
            playing: (0..VOICES).map(|_| AtomicU64::new(0)).collect(),
        };
        let inbox = Inbox {
            requests,
            answers: answered,
            spent,
        };
        Ok((sounds, inbox))
    }

    /// `key` at the emphasis nearest to `emphasis`; none where it has no pitch.
    pub(super) fn struck(&self, key: u8, emphasis: f64) -> Option<Struck> {
        (*self.hz.get(usize::from(key))?)?;
        let emphasis = match self.instrument.supports(Capability::Emphasis) {
            // Not a number becomes 0, the cast's own.
            true => {
                ((emphasis.clamp(-1.0, 1.0) * PLAIN as f64).round() as i32 + PLAIN as i32) as u8
            }
            false => PLAIN as u8,
        };
        Some(Struck { key, emphasis })
    }

    /// The sound of `key` to strike now: that at the emphasis nearest to
    /// `emphasis` that is rendered, so that it sounds at once; the nearest of all
    /// where none is.
    pub(super) fn strike(&self, key: u8, emphasis: f64) -> Option<Struck> {
        let wanted = self.struck(key, emphasis)?;
        let ready = (0..EMPHASES as u8)
            .map(|emphasis| Struck { key, emphasis })
            .filter(|struck| self.start(*struck).is_some())
            .min_by_key(|struck| struck.emphasis.abs_diff(wanted.emphasis));
        Some(ready.unwrap_or(wanted))
    }

    /// Its first [`START`], if rendered.
    pub(super) fn start(&self, struck: Struck) -> Option<&[f32]> {
        self.starts[struck.place()].samples.get().map(Vec::as_slice)
    }

    pub(super) fn closing(&self) -> Closing {
        let closing = self.instrument.kind().closing();
        closing.expect("an instrument played live is held")
    }

    pub(super) fn slurs(&self) -> Option<&Slurs> {
        self.slurs.as_ref()
    }

    pub(super) fn neck(&self) -> Option<&Neck> {
        self.neck.as_ref()
    }

    /// The pitch of a key that has one.
    pub(super) fn hz(&self, struck: Struck) -> f64 {
        self.hz[usize::from(struck.key)].expect("only keys with a pitch are struck")
    }

    /// The sample of its start, `samples`, that a note slurred to is read from, as
    /// in a track.
    pub(super) fn entry(&self, struck: Struck, samples: &[f32]) -> usize {
        let Some(&(held, within)) = self.entries.get(struck.place()) else {
            return 0;
        };
        let count = |time| samples_for(time, self.sample_rate) as usize;
        let skip = Skip::RisingFrom {
            from: count(held),
            within: count(within),
        };
        skip.find(samples.len(), |i| samples[i])
    }

    /// How much of it is rendered ahead.
    fn start_length(&self, struck: Struck) -> Micros {
        let Some(&(held, within)) = self.entries.get(struck.place()) else {
            return START;
        };
        Micros(held.0 + within.0 + SLURRED_START.0).max(START)
    }

    pub(super) fn instrument(&self) -> &Instrument {
        &self.instrument
    }

    pub(super) fn ready(&self) -> bool {
        self.order[..self.plain]
            .iter()
            .all(|struck| self.start(*struck).is_some())
    }

    pub(super) fn render_next(&self) -> Result<bool, Error> {
        while let Some(request) = self.take() {
            if self.answer(request)? {
                return Ok(true);
            }
        }
        loop {
            let next = self.next.fetch_add(1, Ordering::Relaxed);
            let Some(struck) = self.order.get(next) else {
                // It never wraps around.
                self.next.store(self.order.len(), Ordering::Relaxed);
                return Ok(false);
            };
            if self.render_start(*struck)? {
                return Ok(true);
            }
        }
    }

    /// The request needed soonest.
    fn take(&self) -> Option<Request> {
        let mut desk = self.desk.lock().unwrap_or_else(PoisonError::into_inner);
        let Desk {
            requests,
            waiting,
            spent,
        } = &mut *desk;
        spent.try_iter().for_each(drop);
        waiting.extend(requests.try_iter());
        let soonest = (0..waiting.len()).min_by_key(|&i| waiting[i].by)?;
        Some(waiting.remove(soonest))
    }

    /// Renders what `request` wants; false where there was no need.
    fn answer(&self, request: Request) -> Result<bool, Error> {
        let Request { voice, token, .. } = request;
        if self.playing[voice].load(Ordering::Acquire) != token {
            return Ok(false);
        }
        let in_time = |began: u64, lead: usize| {
            let played = self.clock.load(Ordering::Acquire).saturating_sub(began);
            let played = usize::try_from(played).unwrap_or(usize::MAX);
            played.saturating_add(lead)
        };
        let whole = |samples| Part { at: 0, samples };
        let (rendered, part) = match request.wanted {
            Wanted::Start => return self.render_start(request.struck),
            Wanted::Slur { to, began, lead } => {
                let Some(part) = self.slur(request, to, in_time(began, lead))? else {
                    return Ok(false);
                };
                (Rendered::Slurred, part)
            }
            Wanted::Held(length) if request.step > 0 => {
                let count = samples_for(length, self.sample_rate) as usize;
                let Some(part) = self.on_string(request, |string| string.hold(count)) else {
                    return Ok(false);
                };
                (Rendered::Held, part)
            }
            Wanted::Release { began, lead } if request.step > 0 => {
                let at = in_time(began, lead);
                let Some(part) = self.on_string(request, |string| string.let_go(at)) else {
                    return Ok(false);
                };
                (Rendered::Released, part)
            }
            Wanted::Held(length) => (Rendered::Held, whole(self.held(request.struck, length)?)),
            Wanted::Release { began, lead } => {
                let let_go = in_time(began, lead);
                let Some(length) = shortest_of(let_go, self.sample_rate) else {
                    return Ok(false);
                };
                let note = self.note(request.struck, length);
                let mut samples = Vec::new();
                self.renderer()?
                    .render_clip_into(&Sound::Release(note), &mut samples)?;
                (
                    Rendered::Released,
                    Part {
                        at: let_go,
                        samples,
                    },
                )
            }
        };
        // Full only where the player has stopped; it asks again.
        let _ = self.answers.try_send(Answer {
            voice,
            token,
            step: request.step,
            rendered,
            part,
        });
        Ok(true)
    }

    /// What `render` gives of the string of the voice `request` is for; none where
    /// that is not as the voice knows it.
    fn on_string(
        &self,
        request: Request,
        render: impl FnOnce(&OnString) -> (usize, Vec<f32>),
    ) -> Option<Part> {
        let slurred = self.strings[request.voice].lock();
        let slurred = slurred.unwrap_or_else(PoisonError::into_inner);
        let slurred = slurred.as_ref()?;
        if (slurred.token, slurred.step) != (request.token, request.step) {
            return None;
        }
        let (at, samples) = render(&slurred.string);
        Some(Part { at, samples })
    }

    /// The string of the voice `request` is for from sample `at` on, or a little
    /// later, slurred to `to`.
    fn slur(&self, request: Request, to: Struck, at: usize) -> Result<Option<Part>, Error> {
        let Instrument::Guitar(guitar) = &self.instrument else {
            return Ok(None);
        };
        let place = self.strings[request.voice].lock();
        let mut place = place.unwrap_or_else(PoisonError::into_inner);
        if request.step == 1 {
            *place = Some(Slurred {
                token: request.token,
                step: 0,
                string: self.plucked(guitar, request.struck)?,
            });
        }
        let before = (request.token, request.step - 1);
        let slurred = place.as_mut();
        let Some(slurred) = slurred.filter(|slurred| (slurred.token, slurred.step) == before)
        else {
            return Ok(None);
        };
        slurred.step = request.step;
        let count = samples_for(SLURRED, self.sample_rate) as usize;
        let (at, samples) = slurred.string.slur(self.fingered(to), at, count);
        Ok(Some(Part { at, samples }))
    }

    fn plucked(&self, guitar: &Guitar, struck: Struck) -> Result<OnString, Error> {
        let first = self.fingered(struck);
        let alone = Alone {
            guitar,
            hz: first.hz,
            emphasis: first.emphasis,
            palm: PalmMute::OFF,
            seed: 0,
        };
        let sound = Sound::Note(self.note(struck, START.max(MIN_CLIP)));
        let rate = self.sample_rate;
        let level = self
            .renderer()?
            .levelled(&sound, |renderer| alone.level(rate, renderer.scratch()));
        Ok(OnString::plucked(guitar, first, level, rate))
    }

    fn fingered(&self, struck: Struck) -> Fingered {
        Fingered {
            hz: self.hz(struck),
            emphasis: struck.emphasis(),
        }
    }

    /// False where it is rendered or being rendered.
    fn render_start(&self, struck: Struck) -> Result<bool, Error> {
        let start = &self.starts[struck.place()];
        if start.taken.swap(true, Ordering::AcqRel) {
            return Ok(false);
        }
        let _ = start
            .samples
            .set(self.held(struck, self.start_length(struck))?);
        Ok(true)
    }

    /// The first `length` of the note, unfaded.
    fn held(&self, struck: Struck, length: Micros) -> Result<Vec<f32>, Error> {
        let rendered = Micros(length.0 + coda(self.instrument.kind()).0).max(MIN_CLIP);
        let mut samples = Vec::new();
        self.renderer()?
            .render_clip_into(&Sound::Note(self.note(struck, rendered)), &mut samples)?;
        samples.truncate(samples_for(length, self.sample_rate) as usize);
        samples.shrink_to_fit();
        Ok(samples)
    }

    fn note(&self, struck: Struck, length: Micros) -> Note {
        let hz = self.hz(struck);
        note(&self.instrument, struck.key, hz, struck.emphasis(), length)
    }

    fn renderer(&self) -> Result<Renderer, Error> {
        Ok(Renderer::new(self.sample_rate)?
            .with_data(self.data.clone())
            .with_levels(self.levels.clone()))
    }
}

fn note(instrument: &Instrument, key: u8, hz: f64, emphasis: f64, length: Micros) -> Note {
    Note {
        emphasis,
        ..Note::new(instrument.clone(), hz, length).key(key)
    }
}

#[cfg(test)]
impl Sounds {
    pub(super) fn order_len(&self) -> usize {
        self.order.len()
    }

    /// Leaves out the starts rendered ahead before `next`.
    pub(super) fn skip_to(&self, next: usize) {
        self.next.store(next, Ordering::Relaxed);
    }

    pub(super) fn prepare(&self, key: u8) {
        let struck = self.struck(key, 0.0).unwrap();
        self.render_start(struck).unwrap();
    }

    pub(super) fn start_len(&self, key: u8) -> Option<usize> {
        self.start(self.struck(key, 0.0)?).map(<[f32]>::len)
    }
}
