//! The slurs of a flute and a clarinet played live: as in a track, but that
//! they start as the key goes down instead of before it.

use crate::instrument::guitar::live::fret_of;
use crate::instrument::{Guitar, Instrument};
use crate::live::event::LiveNote;
use crate::live::sounds::KEYS;
use crate::math::note_of;
use crate::plan::{articulation, attack_at};
use crate::sound::Join;
use crate::synth::run::{Articulation, LineNote, SlurJoin, slur_join};
use crate::time::{Micros, samples_for};

/// A note that has sounded for less, from its own attack, has hardly begun to
/// speak: the next starts anew in its place. So do two keys struck nearly
/// together.
pub(super) const SPEAKS: Micros = Micros(30_000);

/// The widest slur of a guitarist's hand in semitones, by judgement: wider, a key
/// is plucked.
const WIDEST: f64 = 4.0;

/// How the instrument goes over from note to note.
pub(super) struct Slurs {
    articulation: &'static Articulation,
    instrument: Instrument,
}

/// How a voice takes over from another, in samples from the key on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Crossing {
    pub(super) out_from: usize,
    pub(super) out_over: usize,
    pub(super) in_from: usize,
    pub(super) in_over: usize,
}

impl Slurs {
    /// None for an instrument without slurs of this kind.
    pub(super) fn of(instrument: &Instrument) -> Option<Slurs> {
        articulation(instrument).map(|articulation| Slurs {
            articulation,
            instrument: instrument.clone(),
        })
    }

    /// Where the held level of a note starts that is slurred to, and a period,
    /// to find a rising zero crossing in.
    pub(super) fn entry(&self, hz: f64, emphasis: f64) -> (Micros, Micros) {
        let held = attack_at(&self.instrument, hz, emphasis);
        (held, Micros((1e6 / hz).ceil() as i64))
    }

    /// Into the note at `hz`, at 0, from one that sounds since `sounded`. How long
    /// the next will last nobody knows: as long as the one before.
    pub(super) fn join(&self, hz: f64, sounded: Micros) -> SlurJoin {
        // Only its start, length and pitch count.
        let note = |start, length| LineNote {
            hz,
            start,
            length,
            join: Join::Slur,
            seed: 0,
            emphasis: 0.0,
        };
        let sounded = Micros(sounded.0.max(1));
        let (before, next) = (note(Micros(-sounded.0), sounded), note(Micros(0), sounded));
        let key = note_of(hz).round() as i64;
        slur_join(&before, &next, key, self.articulation)
    }

    /// [`Slurs::join`], begun as the key goes down.
    pub(super) fn crossing(&self, hz: f64, sounded: Micros, rate: u32) -> Crossing {
        let join = self.join(hz, sounded);
        let key_down = join.out_from.min(join.in_from);
        let samples = |from: Micros, to: Micros| samples_for(Micros(to.0 - from.0), rate) as usize;
        Crossing {
            out_from: samples(key_down, join.out_from),
            out_over: samples(join.out_from, join.out_to),
            in_from: samples(key_down, join.in_from),
            in_over: samples(join.in_from, join.in_to),
        }
    }
}

/// Where the keys of a guitar lie on its strings.
pub(super) struct Neck {
    /// Of each key that has a pitch its note, fractions included, and how many
    /// semitones above the open string it is plucked on.
    keys: Vec<Option<(f64, f64)>>,
}

impl Neck {
    /// `hz` is the pitch of each key.
    pub(super) fn of(guitar: &Guitar, hz: &[Option<f64>]) -> Neck {
        let key = |hz: &Option<f64>| hz.map(|hz| (note_of(hz), fret_of(guitar, hz)));
        Neck {
            keys: hz.iter().map(key).collect(),
        }
    }

    /// How many semitones a hand goes from `key` to `next`, both with a pitch, if it
    /// gets there on the string that `plucked` was plucked on.
    pub(super) fn reach(&self, plucked: u8, key: u8, next: u8) -> Option<f64> {
        let far = (self.note(next) - self.note(key)).abs();
        // Half a semitone for tunings that are not equal.
        (far < WIDEST + 0.5 && self.is_on(plucked, next)).then_some(far)
    }

    /// Whether `key` is on the string that `plucked` was plucked on, not below it open.
    pub(super) fn is_on(&self, plucked: u8, key: u8) -> bool {
        let fret = self.keys[usize::from(plucked)].map_or(0.0, |(_, fret)| fret);
        fret + self.note(key) - self.note(plucked) > -0.5
    }

    fn note(&self, key: u8) -> f64 {
        self.keys[usize::from(key)].map_or(f64::NAN, |(note, _)| note)
    }
}

/// The keys held down, in the order they were struck.
pub(super) struct Held {
    notes: [LiveNote; KEYS],
    count: usize,
}

impl Held {
    pub(super) fn new() -> Held {
        Held {
            notes: [LiveNote::new(0); KEYS],
            count: 0,
        }
    }

    /// Its key, held already or not, is struck last. A key is below [`KEYS`].
    pub(super) fn strike(&mut self, note: LiveNote) {
        self.let_go(note.key);
        self.notes[self.count] = note;
        self.count += 1;
    }

    pub(super) fn let_go(&mut self, key: u8) {
        let held = &self.notes[..self.count];
        if let Some(at) = held.iter().position(|note| note.key == key) {
            self.notes.copy_within(at + 1..self.count, at);
            self.count -= 1;
        }
    }

    pub(super) fn clear(&mut self) {
        self.count = 0;
    }

    /// The one struck last.
    pub(super) fn last(&self) -> Option<LiveNote> {
        self.last_of(|_| true)
    }

    /// The one struck last of those `is` holds for.
    pub(super) fn last_of(&self, is: impl Fn(u8) -> bool) -> Option<LiveNote> {
        let mut held = self.notes[..self.count].iter().rev();
        held.find(|note| is(note.key)).copied()
    }
}
