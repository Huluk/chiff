//! The guitar: an archtop, a flat-top or a classical one, its strings
//! plucked by a pick or a fingertip, alone or strummed in a chord, ringing
//! through a body with resonances, at note loudness.

mod body;
mod kinds;
mod palm;
mod run;
mod strings;
mod strum;
#[cfg(feature = "tuning")]
pub(crate) mod tuning;

use crate::instrument::{Guitar, GuitarAttack};
use crate::math::note_of;
use crate::plan::MIN_CLIP;
use crate::renderer::Scratch;
use crate::signal::from_db;
use crate::sound::{Chord, Direction, Run, Step, pitch_order};
use crate::synth::additive::{finish_tone, peak_gain};
use crate::synth::let_go::Level;
use crate::synth::loudness::with_dying_loudness;
use crate::synth::modal_string::HIGHEST_PARTIAL;
use crate::synth::render_rate;
use crate::time::{Micros, samples_for};

use self::kinds::{Kind, kind};
pub use self::palm::PalmMute;
pub(crate) use self::strings::{MEET, Swinging};
use self::strings::{Played, Stroke};
use self::strum::{drawn, offsets, strings_of};

/// How long before its end a note's strings are damped, the body ringing
/// out: no two notes of different lengths differ before that.
pub(crate) const END: Micros = Micros(160_000);

/// The fade at the very end.
const FADE: Micros = Micros(40_000);

/// The peak a note is normalised to before its loudness is set.
const PEAK: f64 = 0.8;

/// How long a release sounds, and the fade at its end.
pub(crate) const RELEASE: Micros = Micros(400_000);
const RELEASE_FADE: Micros = Micros(100_000);

/// How long a note is rendered to find its level: any note rendered as
/// long or longer has the same.
const LEVELLED: Micros = Micros(1_000_000);

/// How long after its last string starts a strum is rendered at least to
/// find its level: past its loudest 400 ms, and [`END`].
const STRUMMED: Micros = Micros(600_000);

/// The lowest pitch the guitar cannot render at `rate`: its string keeps
/// no partial at or above [`HIGHEST_PARTIAL`] of the rate it renders at
/// ([`render_rate`]).
pub(crate) fn pitch_limit(rate: u32) -> f64 {
    HIGHEST_PARTIAL * f64::from(render_rate(rate))
}

/// A note alone on a guitar.
pub(crate) struct Alone<'a> {
    pub(crate) guitar: &'a Guitar,
    pub(crate) hz: f64,
    pub(crate) emphasis: f64,
    pub(crate) palm: PalmMute,
    pub(crate) seed: u64,
}

impl Alone<'_> {
    fn played(&self, rate: u32) -> Played {
        let kind = kind(self.guitar.kind);
        let key = key_on(self.guitar, self.hz);
        let string = strings_of(&[key], &kind.strings)[0];
        let stroke = Stroke {
            string,
            hz: self.hz,
            key,
            start: Micros(0),
            attack: self.guitar.attack.unwrap_or(GuitarAttack::Finger),
            strummed: false,
            palm: self.palm,
            emphasis: self.emphasis,
            gain: 1.0,
            place: drawn(string, self.seed).place,
        };
        Played::new(kind, &[stroke], self.seed, rate)
    }

    /// The same with the palm lifted, if it lies on the strings: a muted sound is
    /// played as strongly as the same one open, so it takes that one's level.
    fn unmuted(&self, rate: u32) -> Option<Played> {
        let palm = PalmMute::OFF;
        (self.palm != palm).then(|| Alone { palm, ..*self }.played(rate))
    }

    /// How its string swings.
    pub(crate) fn swinging(&self, rate: u32) -> Option<Swinging> {
        self.played(rate).swinging()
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
        hold(
            &self.played(rate),
            self.unmuted(rate).as_ref(),
            Micros(0),
            length,
            self.seed,
            rate,
            scratch,
            out,
        )
    }

    /// Appends what sounds of the note from `held` on, its string damped
    /// there: from the very sample the note, rendered for longer, would go on
    /// with, at its level.
    pub(crate) fn let_go(
        &self,
        held: Micros,
        rate: u32,
        scratch: &mut Scratch,
        out: &mut Vec<f32>,
    ) -> usize {
        let held = samples_for(held, rate) as usize;
        let_go(
            &self.played(rate),
            self.unmuted(rate).as_ref(),
            LEVELLED,
            held,
            self.seed,
            rate,
            scratch,
            out,
        )
    }
}

/// Which note `hz` is on the strings of `guitar`, as a MIDI note, fractions
/// included: 45 on the open A string, whatever A4 that is tuned to.
fn key_on(guitar: &Guitar, hz: f64) -> f64 {
    note_of(hz) - guitar.strung
}

/// The string each note of a strum at `hz` is played on, from 0, the lowest.
pub(crate) fn strings_at(guitar: &Guitar, hz: &[f64]) -> Vec<usize> {
    let keys: Vec<f64> = hz.iter().map(|&hz| key_on(guitar, hz)).collect();
    strings_of(&keys, &kind(guitar.kind).strings)
}

/// The strings of `chord`, each starting at its offset in `starts`.
fn strummed(guitar: &Guitar, chord: &Chord, starts: &[Micros], rate: u32) -> Played {
    strummed_on(guitar, chord, starts, u8::MAX, rate)
}

/// The same with the palm lifted, if it lies on the strings, for its level
/// ([`Alone::unmuted`]).
fn unmuted(guitar: &Guitar, chord: &Chord, starts: &[Micros], rate: u32) -> Option<Played> {
    let open = || chord.clone().palm_mute(PalmMute::OFF);
    let muted = chord.palm_mute != PalmMute::OFF;
    muted.then(|| strummed(guitar, &open(), starts, rate))
}

/// Those `strings` of `chord`, a bit each, the lowest string's the lowest, as they
/// sound in it.
fn strummed_on(
    guitar: &Guitar,
    chord: &Chord,
    starts: &[Micros],
    strings: u8,
    rate: u32,
) -> Played {
    let kind = kind(guitar.kind);
    let keys: Vec<f64> = chord.hz.iter().map(|&hz| key_on(guitar, hz)).collect();
    let on = strings_at(guitar, &chord.hz);
    let strokes: Vec<Stroke> = pitch_order(&chord.hz)
        .into_iter()
        .filter(|&i| strings & (1 << on[i]) != 0)
        .map(|i| {
            let drawn = drawn(on[i], chord.seed);
            let accent = match &chord.accent {
                Some(accent) if chord.hz[i] == chord.hz[accent.index] => accent.boost_db,
                _ => 0.0,
            };
            Stroke {
                string: on[i],
                hz: chord.hz[i],
                key: keys[i],
                start: starts[i],
                attack: strum_attack(guitar, kind),
                strummed: true,
                palm: chord.palm_mute,
                emphasis: chord.emphasis.get(i).copied().unwrap_or(0.0),
                gain: from_db(kind.strings[on[i]].level + drawn.level + accent),
                place: drawn.place,
            }
        })
        .collect();
    Played::new(kind, &strokes, chord.seed, rate)
}

/// Appends the strum of `chord`, checked, to `out` at `rate`, each string
/// starting at its offset in `starts`; returns how many samples it appended.
pub(crate) fn render_chord(
    guitar: &Guitar,
    chord: &Chord,
    starts: &[Micros],
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let played = strummed(guitar, chord, starts, rate);
    let open = unmuted(guitar, chord, starts, rate);
    let open = open.as_ref();
    let levelled = levelled(chord, starts);
    if levelled == chord.length {
        let last = starts.iter().max().copied().unwrap_or(Micros(0));
        return hold(
            &played, open, last, levelled, chord.seed, rate, scratch, out,
        );
    }
    let level = level_of(&played, open, levelled, chord.seed, rate, scratch);
    scratch.level = Some(level);
    let (sound, _) = played.sound(chord.length, END, chord.seed);
    level.finish(&sound, samples_for(FADE, rate) as usize, out);
    sound.len()
}

/// Appends what those `strings` ([`strummed_on`]) sound like in the strum of
/// `chord`, at its level: from its start for its length, or what sounds of them
/// from sample `held` on, damped there. Returns how many samples it appended.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_strings(
    guitar: &Guitar,
    chord: &Chord,
    starts: &[Micros],
    strings: u8,
    held: Option<usize>,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let level = Level::held(scratch, |scratch| {
        let whole = strummed(guitar, chord, starts, rate);
        let open = unmuted(guitar, chord, starts, rate);
        let levelled = levelled(chord, starts);
        level_of(&whole, open.as_ref(), levelled, chord.seed, rate, scratch)
    });
    let played = strummed_on(guitar, chord, starts, strings, rate);
    let (sound, fade) = match held {
        None => (played.sound(chord.length, END, chord.seed).0, FADE),
        Some(held) => {
            let count = samples_for(RELEASE, rate) as usize;
            // The hand is as loud as these strings, not as all.
            (played.let_go(held, count, chord.seed, None), RELEASE_FADE)
        }
    };
    level.finish(&sound, samples_for(fade, rate) as usize, out);
    sound.len()
}

/// How long the strum of `chord` is rendered to find its level: from
/// [`MIN_CLIP`] on, any length has the same.
fn levelled(chord: &Chord, starts: &[Micros]) -> Micros {
    if chord.length < MIN_CLIP {
        return chord.length;
    }
    let last = starts.iter().max().map_or(0, |start| start.0);
    let strummed = Micros(last.saturating_add(STRUMMED.0));
    chord.length.max(LEVELLED).max(strummed)
}

/// Appends what sounds of [`render_chord`]'s strum from sample `held` on,
/// all strings damped there; returns how many samples it appended.
pub(crate) fn let_go_chord(
    guitar: &Guitar,
    chord: &Chord,
    starts: &[Micros],
    held: usize,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let played = strummed(guitar, chord, starts, rate);
    let open = unmuted(guitar, chord, starts, rate);
    let levelled = levelled(chord, starts);
    let_go(
        &played,
        open.as_ref(),
        levelled,
        held,
        chord.seed,
        rate,
        scratch,
        out,
    )
}

/// The strings of [`strings_of`] for whole `keys` on a guitar tuned to A4 = 440 Hz.
#[cfg(all(test, feature = "arrange"))]
pub(crate) fn guitar_strings(keys: &[u8]) -> Vec<usize> {
    let keys: Vec<f64> = keys.iter().map(|&key| f64::from(key)).collect();
    strings_of(&keys, &kind(crate::instrument::GuitarKind::FlatTop).strings)
}

/// When each string at `hz` starts as `guitar` strums them in `direction`
/// with `seed` and a mean `emphasis`, one per string in the order of `hz`.
pub(crate) fn natural_offsets(
    guitar: &Guitar,
    hz: &[f64],
    direction: Direction,
    emphasis: f64,
    seed: u64,
) -> Vec<Micros> {
    let attack = strum_attack(guitar, kind(guitar.kind));
    offsets(attack, hz, direction, emphasis, seed)
}

/// Appends the run of `steps`, checked, to `out` at `rate`; returns how
/// many samples before its 0 it starts: as each of its plucks slips off
/// equally late, all of it is as much sooner.
pub(crate) fn render_run(
    guitar: &Guitar,
    steps: &[Step],
    seed: u64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let (sound, last) = run::sound(guitar, steps, seed, RELEASE, rate);
    heard(sound, last, RELEASE_FADE, rate, scratch, out);
    if steps.iter().all(|step| matches!(step, Step::Rest(_))) {
        return 0;
    }
    samples_for(attack_point(guitar, false, 0.0), rate) as usize
}

/// Appends `steps` of a track, slurred on one string, the first plucked, to `out`
/// at `rate`, under `palm`, each with its emphasis of `emphases`: as loud as the
/// first plucked alone. The last is let go at its end, the body ringing out over [`RELEASE`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_slurred(
    guitar: &Guitar,
    steps: &[Step],
    emphases: &[f64],
    palm: PalmMute,
    seed: u64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) {
    let (sound, alone) = run::slurred(guitar, steps, emphases, palm, seed, RELEASE, rate);
    let (alone, start) = alone.sound(LEVELLED, END, seed);
    // Muted, it starts otherwise than open.
    let start = start.filter(|_| palm == PalmMute::OFF);
    let level = Level::of(alone, start, rate, FADE, PEAK, scratch);
    level.finish(&sound, samples_for(RELEASE_FADE, rate) as usize, out);
}

/// How the string of [`render_slurred`] swings at its last note, and how many s after
/// its pluck; `first` is how the first swings alone.
pub(crate) fn last_swinging(
    guitar: &Guitar,
    slurred: &Run,
    first: Swinging,
    rate: u32,
) -> (f64, Swinging) {
    let Run {
        steps, emphases, ..
    } = slurred;
    let palm = slurred.palm_mute;
    run::last_swinging(guitar, steps, emphases, palm, slurred.seed, first, rate)
}

/// When a string of `guitar` plucked at `emphasis`, alone or `strummed`, is
/// heard to start.
pub(crate) fn attack_point(guitar: &Guitar, strummed: bool, emphasis: f64) -> Micros {
    let attack = if strummed {
        strum_attack(guitar, kind(guitar.kind))
    } else {
        guitar.attack.unwrap_or(GuitarAttack::Finger)
    };
    strings::attack_point(attack, strummed, emphasis)
}

fn strum_attack(guitar: &Guitar, kind: &Kind) -> GuitarAttack {
    guitar.attack.unwrap_or(kind.strum)
}

/// Appends `sound` at note loudness to `out`, its last string starting at
/// `last`, over `fade` faded out; returns its level.
fn heard(
    mut sound: Vec<f64>,
    last: Micros,
    fade: Micros,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> Level {
    let start = out.len();
    finish_tone(&mut sound, rate, fade, PEAK, out);
    Level {
        to_peak: peak_gain(&sound, PEAK),
        to_loudness: with_dying_loudness(&mut out[start..], last, rate, &mut scratch.values),
        start: None,
    }
}

/// Appends `played` for `length` to `out`, as loud as `open`, the same
/// unmuted, where it is muted.
#[allow(clippy::too_many_arguments)]
fn hold(
    played: &Played,
    open: Option<&Played>,
    last: Micros,
    length: Micros,
    seed: u64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let (sound, start) = played.sound(length, END, seed);
    let count = sound.len();
    let level = if let Some(open) = open {
        let (whole, _) = open.sound(length, END, seed);
        let level = heard(whole, last, FADE, rate, scratch, &mut Vec::new());
        level.finish(&sound, samples_for(FADE, rate) as usize, out);
        level
    } else {
        heard(sound, last, FADE, rate, scratch, out)
    };
    scratch.level = Some(Level { start, ..level });
    count
}

/// The level of `played`, or of `open`, the same unmuted, where it is muted,
/// rendered for `levelled`.
fn level_of(
    played: &Played,
    open: Option<&Played>,
    levelled: Micros,
    seed: u64,
    rate: u32,
    scratch: &mut Scratch,
) -> Level {
    let (whole, start) = open.unwrap_or(played).sound(levelled, END, seed);
    // Muted, it starts otherwise than `open`: found where it is let go.
    let start = start.filter(|_| open.is_none());
    Level::of(whole, start, rate, FADE, PEAK, scratch)
}

#[allow(clippy::too_many_arguments)]
fn let_go(
    played: &Played,
    open: Option<&Played>,
    levelled: Micros,
    held: usize,
    seed: u64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    let level = Level::held(scratch, |scratch| {
        level_of(played, open, levelled, seed, rate, scratch)
    });
    let count = samples_for(RELEASE, rate) as usize;
    let sound = played.let_go(held, count, seed, level.start);
    level.finish(&sound, samples_for(RELEASE_FADE, rate) as usize, out);
    count
}

#[cfg(test)]
mod tests;
