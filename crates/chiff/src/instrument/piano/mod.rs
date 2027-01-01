//! The piano, a grand or an upright: its strings struck by felt hammers, their
//! partials starting and dying away as measured on four grands or three
//! uprights, on a soundboard; held, let go by its dampers, with the pedal up
//! or down; at note loudness.

mod body;
mod case;
mod kinds;
mod strings;
mod tables;
#[cfg(feature = "tuning")]
pub(crate) mod tuning;
mod upright;

use crate::instrument::{Piano, PianoPedal};
use crate::renderer::Scratch;
use crate::synth::additive::{finish_tone, peak_gain};
use crate::synth::let_go::Level;
use crate::synth::loudness::with_dying_loudness;
use crate::synth::modal_string::HIGHEST_PARTIAL;
use crate::synth::render_rate;
use crate::time::{Micros, samples_for};

use self::strings::Struck;

pub(crate) use self::strings::release_length;

/// How long before its end a note's dampers fall: no two notes of different
/// lengths differ before that.
pub(crate) const END: Micros = Micros(160_000);

/// The fade at the very end of a note, and without a damper, whose strings
/// would ring on, over all of [`END`].
const FADE: Micros = Micros(80_000);

/// The peak a note is normalised to before its loudness is set.
const PEAK: f64 = 0.8;

/// How long a note is rendered to find its level: any note rendered as
/// long or longer has the same.
const LEVELLED: Micros = Micros(1_000_000);

/// The lowest pitch the piano cannot render at `rate`: its string keeps
/// no partial at or above [`HIGHEST_PARTIAL`] of the rate it renders at
/// ([`render_rate`]).
pub(crate) fn pitch_limit(rate: u32) -> f64 {
    HIGHEST_PARTIAL * f64::from(render_rate(rate))
}

/// A note on the piano.
pub(crate) struct Key<'a> {
    pub(crate) piano: &'a Piano,
    pub(crate) pedal: PianoPedal,
    pub(crate) hz: f64,
    pub(crate) emphasis: f64,
    pub(crate) seed: u64,
}

impl Key<'_> {
    fn struck(&self, rate: u32) -> Struck<'static> {
        Struck::new(
            kinds::kind(self.piano.kind),
            self.hz,
            self.emphasis,
            self.pedal,
            self.piano.strung.as_ref(),
            self.seed,
            rate,
        )
    }

    /// When the note is heard to start.
    pub(crate) fn attack_point(&self) -> Micros {
        Struck::attack_point(kinds::kind(self.piano.kind), self.hz, self.emphasis)
    }

    fn fade(&self) -> Micros {
        if self.pedal.is_between() {
            END
        } else {
            fade(self.hz)
        }
    }

    /// Appends the note, `length` long, to `out` at `rate`; returns how many
    /// samples it appended.
    pub(crate) fn render(
        &self,
        length: Micros,
        rate: u32,
        scratch: &mut Scratch,
        out: &mut Vec<f32>,
    ) -> usize {
        render(&self.struck(rate), self.fade(), length, rate, scratch, out)
    }

    /// Appends what sounds of the note from `held` on, its key, and the pedal
    /// with it, let go there: from the very sample the note, rendered for
    /// longer, would go on with, at its level.
    pub(crate) fn let_go(
        &self,
        held: Micros,
        rate: u32,
        scratch: &mut Scratch,
        out: &mut Vec<f32>,
    ) -> usize {
        let struck = self.struck(rate);
        let level = Level::held(scratch, |scratch| {
            let (whole, start) = struck.sound(LEVELLED, END);
            Level::of(whole, Some(start), rate, self.fade(), PEAK, scratch)
        });
        let count = samples_for(release_length(self.hz, self.pedal), rate) as usize;
        let held = samples_for(held, rate) as usize;
        let sound = struck.let_go(held, count, level.start);
        let fade = strings::release_fade(self.hz, self.pedal);
        level.finish(&sound, samples_for(fade, rate) as usize, out);
        count
    }
}

/// How long the end of a note at `hz` fades.
fn fade(hz: f64) -> Micros {
    if strings::has_damper(hz) { FADE } else { END }
}

/// [`Key::render`] of the strings `struck`.
fn render(
    struck: &Struck<'_>,
    fade: Micros,
    length: Micros,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let start = out.len();
    let (mut sound, begun) = struck.sound(length, END);
    finish_tone(&mut sound, rate, fade, PEAK, out);
    scratch.level = Some(Level {
        to_peak: peak_gain(&sound, PEAK),
        to_loudness: with_dying_loudness(&mut out[start..], Micros(0), rate, &mut scratch.values),
        start: Some(begun),
    });
    out.len() - start
}

#[cfg(test)]
mod tests;
