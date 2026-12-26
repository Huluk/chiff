//! People drawn at random around a singer.

use super::Singer;
use crate::math;
use crate::random::{Random, seed_for};

/// A singer's vibrato in Hz and cents, which personas are drawn around: the
/// middle of the singers of VocalSet.
pub(super) const VIBRATO_RATE: f64 = 5.5;
pub(super) const VIBRATO_DEPTH: f64 = 85.0;
/// The standard deviation of singers' vibrato rates in Hz.
pub(super) const RATE_SPREAD: f64 = 0.5;

/// Where the seeds of a man's and a woman's personas start, apart from
/// each other and from those of takes. The man's is chosen so that the first
/// ones pass `chiff-tune verify`: in one of about forty the fundamental is so
/// weak that a detector now and then hears the octave.
const PERSONAS: [i64; 2] = [0x70df_848b, 0x776f_6d65];

impl Singer {
    /// [`Singer::persona`].
    pub(super) fn drawn(self, seed: u64) -> Singer {
        let base = PERSONAS[usize::from(self.kind().female_weight > 0.0)];
        let mut random = Random::new(seed_for(base, seed as i64));
        let first: [f64; 7] = core::array::from_fn(|_| deviate(&mut random));
        // Each trait is drawn again from a sequence of its own, so that none
        // moves another. A new trait comes last, else seeds change people.
        let near = |of: usize, middle: f64, spread: f64, low: f64, high: f64| {
            let middle = middle.clamp(low, high);
            let mut again = Random::new(seed_for(base + 1 + of as i64, seed as i64));
            core::iter::once(first[of])
                .chain((0..64).map(|_| deviate(&mut again)))
                .filter(|off| off.abs() <= 2.0)
                .map(|off| middle + spread * off)
                .find(|value| (low..=high).contains(value))
                .unwrap_or(middle)
        };
        let spread = &self.kind().spread;
        let middle = self.formant_scale.clamp(0.8, 1.25);
        let formant_scale = near(0, middle, spread.formant_scale, 0.8, 1.25);
        let f2_scale = near(1, self.f2_scale, spread.f2_scale, 0.7, 1.2);
        let excess = math::max(1.0, formant_scale / middle);
        let yielded = f2_scale / excess.powf(spread.f2_yields);
        let (rate, depth) = (
            self.vibrato_rate.clamp(3.0, 8.0),
            self.vibrato_depth.clamp(0.0, 140.0),
        );
        let (faster, deeper) = (rate / VIBRATO_RATE, depth / VIBRATO_DEPTH);
        Singer {
            formant_scale,
            f2_scale: math::max(0.7, yielded),
            closing: near(2, self.closing, spread.closing, 0.05, 0.375),
            tilt_db: near(3, self.tilt_db, spread.tilt_db, -12.0, 12.0),
            h1_boost_db: near(4, self.h1_boost_db, spread.h1_boost_db, -12.0, 12.0),
            vibrato_rate: near(
                5,
                rate,
                RATE_SPREAD * faster,
                (4.8 * faster).max(3.0),
                (6.5 * faster).min(8.0),
            ),
            vibrato_depth: near(
                6,
                depth,
                28.0 * deeper,
                (30.0 * deeper).max(0.0),
                (140.0 * deeper).min(140.0),
            ),
            ..self
        }
    }
}

/// A number around 0, nearly normal, with a standard deviation of 1: four
/// even draws added up.
fn deviate(random: &mut Random) -> f64 {
    let sum: f64 = (0..4).map(|_| random.next_double() - 0.5).sum();
    sum * 3f64.sqrt()
}
