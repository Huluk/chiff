//! How a voice starts a note: its take, drawn from the seed (Tontreffer's
//! `VoiceTake`), and its sung onset, drawn from the pitch and the seed
//! (`VoiceOnset.drawFor`), `lib/synth/voice_type.dart` at 9c4d57a1d.

use super::{Singer, Voice, VoiceBlend};
use crate::random::{Random, seed_for, seed_of};
use crate::synth::glide::Approach;
use crate::time::Micros;

/// How a voice sings one note among others, drawn from a seed: it starts
/// up to [`Take::LATEST`] late, its vibrato has a rate, a start in its
/// cycle (`swing_from`) and, alone, a depth (`deeper`, -1..1 of the
/// voice's spread) of its own, and among others it sings `detune` (-1..1) of its scatter off its pitch.
/// Seed 0 is the voice alone: on time, at 5.5 Hz, on its pitch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Take {
    pub(super) late: Micros,
    pub(super) vibrato_rate: f64,
    pub(super) detune: f64,
    /// Where in its cycle the vibrato starts, from 0 to 1.
    pub(super) swing_from: f64,
    deeper: f64,
    alone: bool,
}

/// A number from `low` to `high` drawn from `random`.
fn within(random: &mut Random, low: f64, high: f64) -> f64 {
    low + (high - low) * random.next_double()
}

impl Take {
    /// The longest a voice starts late.
    pub(super) const LATEST: Micros = Micros(40_000);

    /// The rates in Hz a take's vibrato is drawn from.
    pub(super) const RATES: (f64, f64) = (5.2, 6.2);

    /// The deepest a take swings, in cents: the end of the singer's box.
    const DEEPEST: f64 = 140.0;

    /// Hz by which a take moves a singer's own vibrato rate at most.
    const OWN_RATE_SPREAD: f64 = 0.3;

    /// The take for `seed`, the same whenever asked.
    pub(super) fn of(seed: i64) -> Take {
        if seed == 0 {
            return Take {
                late: Micros(0),
                vibrato_rate: 5.5,
                detune: 0.0,
                swing_from: 0.0,
                deeper: 0.0,
                alone: true,
            };
        }
        // parity: 102
        let mut random = Random::new(seed);
        let late = Micros(within(&mut random, 0.0, Take::LATEST.0 as f64).round() as i64);
        let vibrato_rate = within(&mut random, Take::RATES.0, Take::RATES.1);
        // Tontreffer draws a vibrato start here that it does not use.
        let deeper = within(&mut random, -1.0, 1.0);
        let detune = within(&mut random, -1.0, 1.0);
        Take {
            late,
            vibrato_rate,
            detune,
            swing_from: random.next_double(),
            deeper,
            alone: false,
        }
    }

    /// The vibrato rate of `singer` in this take: its own, moved by up to
    /// [`Take::OWN_RATE_SPREAD`] as this take's lies among the rates drawn,
    /// so that one singer twice in a chord does not swing in step; else the
    /// take's.
    pub(super) fn vibrato_rate_of(&self, singer: &Singer) -> f64 {
        match singer.vibrato_rate {
            None => self.vibrato_rate,
            Some(own) if self.alone => own,
            Some(own) => {
                let (low, high) = Take::RATES;
                let middle = (low + high) / 2.0;
                let half = (high - low) / 2.0;
                // parity: 7
                own + Take::OWN_RATE_SPREAD * (self.vibrato_rate - middle) / half
            }
        }
    }

    /// The vibrato depth of `voice`'s singer in this take, in cents:
    /// moved by up to `spread` of itself, at most to [`Take::DEEPEST`];
    /// among others the singer's own.
    pub(super) fn vibrato_depth_of(&self, voice: &Voice, spread: f64) -> f64 {
        let own = voice.singer.vibrato_depth;
        if voice.blend != VoiceBlend::Alone {
            return own;
        }
        crate::math::min(own * (1.0 + spread * self.deeper), Take::DEEPEST)
    }
}

/// How a note starts as trained singers start it, with tone and air
/// together: `approach` onto the pitch, the breath `puff_db` stronger and
/// the periods `jitter_puff` times as uneven again at first, the vibrato
/// setting in after `vibrato_delay`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Onset {
    pub(super) approach: Approach,
    pub(super) vibrato_delay: Micros,
    pub(super) puff_db: f64,
    pub(super) jitter_puff: f64,
}

/// Singers start straight long tones about 45 cents off and settle over
/// 100–200 ms, 55 % from above (VocalSet, train singers). The approach
/// keeps to the lower half of that: 15–30 cents off over 50–80 ms, scaled
/// to its note; the vibrato sets in within 100 ms.
const FROM_ABOVE: f64 = 0.55;
const CENTS: (f64, f64) = (15.0, 30.0);
const GLIDES: (f64, f64) = (50_000.0, 80_000.0);
const VIBRATO_DELAYS: (f64, f64) = (0.0, 100_000.0);
const PUFF_DB: f64 = 6.0;
const JITTER_PUFF: f64 = 1.0;

/// Notes shorter than this start on their pitch.
pub(super) const SHORTEST: Micros = Micros(150_000);

/// How much of a note its pitch is judged over at most.
pub(super) const JUDGED: Micros = Micros(800_000);

/// Cent-milliseconds of approach per millisecond of a note judged: as a
/// raised cosine, the approach moves the mean pitch by at most 1 cent.
pub(super) const BUDGET: f64 = 2.0;

/// The onset of a note at `hz` with `seed` whose approach, `share` of
/// the one drawn, is sized for a note `note` long: none under
/// [`SHORTEST`]; a note judged over less than [`JUDGED`] gets a smaller
/// approach within [`BUDGET`], not a shorter one.
pub(super) fn onset_for(hz: f64, note: Micros, seed: i64, share: f64) -> Onset {
    // parity: 102
    let mut random = Random::new(seed_for(53, seed_for(seed_of(hz), seed)));
    let size = within(&mut random, CENTS.0, CENTS.1);
    let glide = Micros(within(&mut random, GLIDES.0, GLIDES.1).round() as i64);
    let above = random.next_double() < FROM_ABOVE;
    let vibrato_delay =
        Micros(within(&mut random, VIBRATO_DELAYS.0, VIBRATO_DELAYS.1).round() as i64);
    let span = if note < JUDGED { note } else { JUDGED };
    let most = BUDGET * span.0 as f64 / glide.0 as f64;
    let off = if note < SHORTEST {
        0.0
    } else {
        share * crate::math::min(size, most)
    };
    Onset {
        approach: Approach {
            cents: if above { off } else { -off },
            glide,
        },
        vibrato_delay,
        puff_db: PUFF_DB,
        jitter_puff: JITTER_PUFF,
    }
}
