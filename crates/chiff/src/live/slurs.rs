//! The slurs of a flute and a clarinet played live: as in a track, but that
//! they start as the key goes down instead of before it.

use crate::instrument::Instrument;
use crate::live::event::LiveNote;
use crate::math::note_of;
use crate::plan::{articulation, attack_at};
use crate::sound::Join;
use crate::synth::run::{Articulation, LineNote, SlurJoin, slur_join};
use crate::time::{Micros, samples_for};

/// A note that has sounded for less, from its own attack, has hardly begun to
/// speak: the next starts anew in its place. So do two keys struck nearly
/// together.
pub(super) const SPEAKS: Micros = Micros(30_000);

const KEYS: usize = 128;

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
        self.notes[..self.count].last().copied()
    }
}
