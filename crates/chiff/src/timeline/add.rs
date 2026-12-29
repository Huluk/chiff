//! Parts put on a timeline, their sounds shared with those it has.

use std::collections::HashMap;
use std::sync::Arc;

use crate::error::Error;
use crate::plan::{ClipId, check_gain};
use crate::signal::from_db;
use crate::time::sample_at;
use crate::timeline::placed::Placed;
use crate::timeline::sides::check_pan;
use crate::timeline::slot::Shared;
use crate::timeline::source::{Planned, Source};
use crate::timeline::{Part, Timeline};

impl Timeline {
    /// [`Timeline::sharing`].
    pub(super) fn with_sounds_of(other: &Timeline) -> Timeline {
        let mut sounds: HashMap<ClipId, Vec<Shared>> = HashMap::new();
        for sound in other.parts.iter().flat_map(|part| part.source.sounds()) {
            let known = sounds.entry(sound.0.id().clone()).or_default();
            if !known.iter().any(|known| known.is(sound)) {
                known.push(sound.clone());
            }
        }
        Timeline {
            sample_rate: other.sample_rate,
            limited: other.limited,
            stereo: other.stereo,
            room: other.room.clone(),
            parts: Vec::new(),
            lead_in: other.lead_in,
            sounds,
            levels: other.levels.clone(),
        }
    }

    /// [`Timeline::add`].
    pub(super) fn place(&mut self, part: Part) -> Result<(), Error> {
        let at = self.parts.len();
        let Part {
            mut source,
            start,
            gain_db,
            pan,
        } = part;
        if source.sample_rate() != self.sample_rate {
            return Err(Error::InvalidSampleRate(source.sample_rate()));
        }
        if start.0 < 0 {
            return Err(Error::InvalidStart { start, at });
        }
        check_gain(gain_db, Some(at))?;
        check_pan(pan, at)?;
        if let Source::Plan(planned) = &mut source {
            self.share(planned);
        }
        // Where its 0 falls, and how long before it it starts.
        let zero = sample_at(start, self.sample_rate);
        let early = source.lead_in();
        let longer = early.saturating_sub(zero + self.lead_in);
        for part in &mut self.parts {
            part.at += longer;
        }
        self.lead_in += longer;
        let mut placed = Placed {
            source,
            at: self.lead_in + zero - early,
            gain: from_db(gain_db),
            pan,
            sides: None,
        };
        placed.place(self.stereo);
        self.parts.push(placed);
        Ok(())
    }

    /// Puts sounds it has in place of those of `planned` they serve for.
    fn share(&mut self, planned: &mut Arc<Planned>) {
        let mut sounds = planned.sounds.clone();
        for sound in &mut sounds {
            let known = self.sounds.entry(sound.0.id().clone()).or_default();
            if let Some(serves) = known.iter().find(|known| known.0.serves(&sound.0)) {
                *sound = serves.clone();
                continue;
            }
            let shorter = known
                .iter()
                .position(|known| !known.0.is_taken() && sound.0.serves(&known.0));
            match shorter {
                Some(i) if replace(&mut self.parts, &known[i], sound) => {
                    known[i] = sound.clone();
                }
                _ => known.push(sound.clone()),
            }
        }
        Arc::make_mut(planned).sounds = sounds;
    }
}

/// Puts `new` in place of `old` in `parts`; not, giving false, where
/// something else holds a part of them, a mixer perhaps, which waits for
/// `old`.
fn replace(parts: &mut [Placed], old: &Shared, new: &Shared) -> bool {
    let mut holders = Vec::new();
    for part in parts {
        let Source::Plan(planned) = &mut part.source else {
            continue;
        };
        if planned.sounds.iter().any(|sound| sound.is(old)) {
            match Arc::get_mut(planned) {
                Some(planned) => holders.push(planned),
                None => return false,
            }
        }
    }
    for sound in holders.into_iter().flat_map(|held| &mut held.sounds) {
        if sound.is(old) {
            *sound = new.clone();
        }
    }
    true
}
