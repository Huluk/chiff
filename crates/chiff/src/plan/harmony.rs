//! Harmony: a track's notes as written, several at once where they
//! overlap, as Tontreffer's `TrackRequest` plays them.

use std::collections::BTreeMap;

use crate::instrument::organ::{self, OrganTouch};
use crate::instrument::{Instrument, InstrumentKind, PalmMute, Swell, clarinet, flute};
use crate::plan::accent;
use crate::plan::clip::Clip;
use crate::plan::melody::{LetGo, Placed};
use crate::plan::placement::{Glide, GoesOn, Placement, Skip};
use crate::plan::rules::{Heard, LEAD, as_timed, release, render_length, repeat_gap};
use crate::plan::slurred::{self, Ends, Slurred};
use crate::plan::track::Hand;
use crate::renderer::MAX_NOTE;
use crate::sound::{Join, Note, Onset, Sound};
use crate::synth::run::{self, Articulation, LineNote, SlurJoin};
use crate::time::{Micros, signed_sample_at};

/// Longest time from the start of one note to the next for the two to
/// start together, in written time (Tontreffer's `chordSpread`).
pub(crate) const CHORD_SPREAD: Micros = Micros(30_000);

/// Longest time from the first note of a chord to the start of its last, in
/// written time (Tontreffer's `chordSpan`).
pub(crate) const CHORD_SPAN: Micros = Micros(150_000);

/// The most a note of a line starts after the end of the one before to be
/// slurred to it, in written time (Tontreffer's `touchingGap`).
const TOUCHING_GAP: Micros = Micros(15_000);

/// The least rest before a note of a line for it to start a phrase, in
/// written time (Tontreffer's `phraseGap`).
pub(crate) const PHRASE_GAP: Micros = Micros(250_000);

/// How long a note of an instrument of one note at a time fades out at
/// least where its release ends at the start of the next (Tontreffer's
/// `lineCrossfade`).
const LINE_CROSSFADE: Micros = Micros(10_000);

/// The level of the notes of a chord besides its lead, all together,
/// against the lead (Tontreffer's `harmonyLevel`).
const HARMONY_LEVEL: f64 = 0.355;

/// The lowest level of a note of a chord against its lead (Tontreffer's
/// `harmonyFloor`).
const HARMONY_FLOOR: f64 = 0.178;

/// The level of a note of a chord of `count` notes that is not its lead.
pub(crate) fn level_under_lead(count: usize) -> f64 {
    match count {
        0 | 1 => HARMONY_LEVEL,
        k => HARMONY_FLOOR.max(HARMONY_LEVEL / ((k - 1) as f64).sqrt()),
    }
}

/// The gain of block chords without a lead on the piano and the organ
/// (Tontreffer's `blockChordGain`).
const BLOCK_CHORD_GAIN: f64 = 2.0;

/// Share of its length a note sounds with [`OrganTouch::Detached`].
const DETACHED_SHARE: f64 = 0.8;

/// A note of a harmony, checked: its Hz, written key, times, metric
/// weight, if any, linear gain, hand, join, seed, emphasis and whether it goes
/// on into the next of its ornament.
pub(crate) struct HarmonyNote {
    /// Its place in the track's events.
    pub(crate) at: usize,
    pub(crate) hz: f64,
    /// Of the note it ornaments, else its own.
    pub(crate) written_hz: f64,
    pub(crate) key: u8,
    pub(crate) start: Micros,
    pub(crate) length: Micros,
    pub(crate) weight: Option<f64>,
    /// The weight its level is accented by.
    pub(crate) loud_as: Option<f64>,
    pub(crate) gain: f64,
    pub(crate) hand: Hand,
    pub(crate) join: Join,
    pub(crate) seed: u64,
    pub(crate) emphasis: f64,
    pub(crate) palm: PalmMute,
    pub(crate) swell: Swell,
    pub(crate) goes_on: bool,
    /// How long it counts as for a slur after it.
    pub(crate) counts_as: Micros,
}

impl HarmonyNote {
    /// As slurs need it.
    pub(crate) fn written(&self) -> slurred::Written {
        slurred::Written {
            hz: self.hz,
            start: self.start,
            length: self.length,
            join: self.join,
            upper: self.hand == Hand::Upper,
        }
    }
}

/// How a harmony's chords are led: with a lead or as block chords, its
/// lead on the notes of the given line, keys from a start, if any; or every
/// note as loud as alone.
#[derive(Default)]
pub(crate) struct Leading {
    pub(crate) lead: bool,
    pub(crate) equal: bool,
    pub(crate) sung: Vec<(Micros, u8)>,
}

/// What a harmony is played with: its instrument, how many times faster
/// than written it plays, where its sections start, its leading, its gain, the
/// rate, and where it ends as it fades out (in samples and in time).
pub(crate) struct Setting<'a> {
    pub(crate) instrument: &'a Instrument,
    /// On the guitar, for each note the one it is slurred to, if any.
    pub(crate) befores: &'a [Option<usize>],
    pub(crate) tempo_factor: f64,
    pub(crate) sections: &'a [Micros],
    pub(crate) leading: &'a Leading,
    pub(crate) track_gain: f64,
    pub(crate) rate: u32,
    pub(crate) cut: Option<(u64, Micros)>,
    /// Whether its keys are let go with a release: then none sounds on
    /// under a new stroke of it.
    pub(crate) lets_go: bool,
    /// How long a note fades out after its end, if not over the time its
    /// joins take; 0 if that is a release apart, or none.
    pub(crate) closing: Micros,
    pub(crate) heard: &'a Heard<'a>,
}

/// A pitch as one: its written key and the bits of its Hz.
type Id = (u8, u64);

/// The notes of one clip: their pitch, seed, emphasis, palm and swell box, and attack.
type Layer = (Id, u64, (u64, PalmMute, Swell), u64);

/// A note as written, or several of one pitch in a chord as one: the
/// note of `notes` it is (its pitch, gain, join, seed and emphasis), from `start`
/// for `length`, of `weight`, if any.
#[derive(Clone, Copy)]
struct Written {
    note: usize,
    start: Micros,
    length: Micros,
    weight: Option<f64>,
}

/// The stronger of two weights, either if the other is none.
fn stronger(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.max(b)),
        _ => a.or(b),
    }
}

impl Written {
    fn end(&self) -> Micros {
        Micros(self.start.0.saturating_add(self.length.0))
    }
}

/// A written note at its level in a chord of `chord` pitches whose lead
/// is the key `top`, if it has one.
struct Levelled {
    note: Written,
    gain: f64,
    top: Option<u8>,
    chord: usize,
}

/// A note as it sounds (Tontreffer's `_Sounding`): from `start` to
/// `end` at the level `gain`, held into chords at each of `levels`,
/// there gliding to its level; fading out over `fade` at its end, in over
/// `fade_in` at its start; speaking with the share `attack` of its own
/// attack, begun `ahead` of its start to be heard there; read from `entry`, a held level and a period, in a slur; its key
/// let go at `let_go`, its written end or before a repeat, the last
/// `closing` before `end` its release on the organ.
#[derive(Clone)]
struct Sounding {
    note: usize,
    start: Micros,
    end: Micros,
    gain: f64,
    levels: Vec<(Micros, f64)>,
    chord_tone: bool,
    fade: Micros,
    fade_in: Micros,
    attack: f64,
    ahead: Micros,
    /// Whether the next of its line is slurred to it.
    slurs_on: bool,
    entry: Option<(Micros, Micros)>,
    let_go: Micros,
    closing: Micros,
}

impl Sounding {
    /// Where it stops but for its release.
    fn stops(&self) -> Micros {
        Micros(self.end.0 - self.closing.0)
    }
}

/// The rules of a harmony for one track.
struct Rules<'a> {
    notes: &'a [HarmonyNote],
    setting: &'a Setting<'a>,
    kind: InstrumentKind,
    articulation: Option<&'static Articulation>,
    spread: Micros,
    span: Micros,
}

pub(crate) fn plan(notes: &[HarmonyNote], setting: &Setting) -> Vec<Placed> {
    let kind = setting.instrument.kind();
    let timed = |own: Micros| as_timed(own, setting.tempo_factor);
    let rules = Rules {
        notes,
        setting,
        kind,
        articulation: articulation(setting.instrument),
        spread: timed(CHORD_SPREAD),
        span: timed(CHORD_SPAN),
    };
    let hand = |hand: Hand| {
        let mut written: Vec<Written> = notes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.hand == hand)
            .map(|(note, n)| Written {
                note,
                start: n.start,
                length: n.length,
                weight: n.weight,
            })
            .collect();
        written.sort_by_key(|n| n.start);
        written
    };
    let (upper, lower) = (hand(Hand::Upper), hand(Hand::Lower));
    let mut starts: Vec<Micros> = notes.iter().map(|n| n.start).collect();
    starts.sort();
    let line = rules.line_of(&upper);
    let closely = rules.following_closely(&line, timed(TOUCHING_GAP), timed(PHRASE_GAP));
    let mut sounding = rules.levelled(&upper, &starts, true, &closely);
    if !lower.is_empty() {
        sounding.extend(rules.levelled(&lower, &starts, false, &closely));
        sounding.sort_by_key(|s| s.start);
    }
    let all: Vec<Written> = upper.iter().chain(&lower).copied().collect();
    let sounding = rules.late(sounding, &all);
    let sounding = rules.struck(sounding, &all);
    let sounding = rules.slurred(sounding, &line, timed(TOUCHING_GAP));
    let sounding = rules.begun(sounding);
    let faded = setting.cut.map(|(_, ends)| ends);
    let sounding: Vec<Sounding> = match faded {
        None => sounding,
        Some(faded) => sounding
            .into_iter()
            .filter(|s| s.start < faded)
            .map(|s| Sounding {
                end: s.end.min(faded),
                ..s
            })
            .collect(),
    };
    let end = notes
        .iter()
        .map(|n| n.start.0.saturating_add(n.length.0))
        .max();
    let end = Micros(end.unwrap_or(0));
    let organ = kind == InstrumentKind::Organ;
    let sounds = if end.0 == 0 {
        end
    } else if organ {
        Micros(end.0.saturating_add(setting.closing.0))
    } else {
        Micros(end.0.saturating_add(rules.release().0))
    };
    let length = faded.map_or(sounds, |faded| sounds.min(faded));
    rules.placed(&sounding, signed_sample_at(length, setting.rate))
}

/// The articulation of an instrument of tongued and slurred notes.
pub(crate) fn articulation(instrument: &Instrument) -> Option<&'static Articulation> {
    match instrument {
        Instrument::Flute(_) => Some(flute::run::ARTICULATION),
        Instrument::Clarinet(c) => Some(clarinet::run::articulation(c.sound)),
        _ => None,
    }
}

/// The own attack of a note at `hz`, played at `emphasis`, on a wind.
pub(crate) fn attack_at(instrument: &Instrument, hz: f64, emphasis: f64) -> Micros {
    match instrument {
        Instrument::Flute(f) => flute::attack_at(hz, emphasis, flute::alone(f.sound)),
        Instrument::Clarinet(c) => clarinet::attack_at(hz, c.sound),
        _ => Micros(0),
    }
}

/// Whether notes of `kind` sound several at once (Tontreffer's
/// `Instrument.polyphonic`).
pub(crate) fn polyphonic(kind: InstrumentKind) -> bool {
    matches!(
        kind,
        InstrumentKind::Piano
            | InstrumentKind::Harp
            | InstrumentKind::Harpsichord
            | InstrumentKind::Guitar
            | InstrumentKind::PluckedCello
            | InstrumentKind::Organ
    )
}

impl Rules<'_> {
    fn id(&self, note: usize) -> Id {
        let n = &self.notes[note];
        (n.key, n.hz.to_bits())
    }

    fn touch(&self) -> Option<OrganTouch> {
        match self.setting.instrument {
            Instrument::Organ(organ) => Some(organ.touch),
            _ => None,
        }
    }

    /// The own attack of a note at `hz`, played at `emphasis`, on a wind.
    fn attack_at(&self, hz: f64, emphasis: f64) -> Micros {
        attack_at(self.setting.instrument, hz, emphasis)
    }

    /// `notes`, in order, starting together: within the spread of the one
    /// before, up to the span after the first; notes of no length left out
    /// (Tontreffer's `chordsOf`).
    fn chords_of(&self, notes: &[Written]) -> Vec<Vec<Written>> {
        let mut groups: Vec<Vec<Written>> = Vec::new();
        for &n in notes.iter().filter(|n| n.length.0 > 0) {
            match groups.last_mut() {
                Some(group)
                    if n.start.0 - group[group.len() - 1].start.0 <= self.spread.0
                        && n.start.0 - group[0].start.0 <= self.span.0 =>
                {
                    group.push(n);
                }
                _ => groups.push(vec![n]),
            }
        }
        groups
    }

    /// Of the notes of one pitch in `group` one, from the first start to
    /// the last end, of the strongest weight (Tontreffer's `onePerPitch`).
    fn one_per_pitch(&self, group: &[Written]) -> Vec<Written> {
        let mut by_pitch: Vec<(Id, Written)> = Vec::new();
        for &n in group {
            let id = self.id(n.note);
            match by_pitch.iter_mut().find(|(at, _)| *at == id) {
                None => by_pitch.push((id, n)),
                Some((_, before)) => {
                    let end = before.end().max(n.end());
                    *before = Written {
                        length: Micros(end.0 - before.start.0),
                        weight: stronger(before.weight, n.weight),
                        ..*before
                    };
                }
            }
        }
        by_pitch.into_iter().map(|(_, n)| n).collect()
    }

    /// Whether `n` is of the given line: a note of its key there starts
    /// within the spread of it (Tontreffer's `isSung`).
    fn is_sung(&self, n: &Written) -> bool {
        let key = self.notes[n.note].key;
        self.setting
            .leading
            .sung
            .iter()
            .any(|&(start, k)| k == key && (start.0 - n.start.0).abs() <= self.spread.0)
    }

    /// The key of the lead of `group`: its highest of the given line, else
    /// its highest (Tontreffer's `melodyOf`).
    fn lead_of(&self, group: &[Written]) -> u8 {
        let key = |n: &Written| self.notes[n.note].key;
        let sung = group.iter().filter(|n| self.is_sung(n)).map(key).max();
        sung.unwrap_or_else(|| group.iter().map(key).max().unwrap_or(0))
    }

    /// The level of each note of a chord of `count` pitches against a note
    /// alone (Tontreffer's `harmonyGain`).
    fn harmony(&self, count: usize) -> f64 {
        if self.setting.leading.equal {
            return 1.0;
        }
        let lead = self.setting.leading.lead;
        let gained = matches!(self.kind, InstrumentKind::Piano | InstrumentKind::Organ);
        let block = if lead || !gained {
            1.0
        } else {
            BLOCK_CHORD_GAIN
        };
        block
            * match count {
                1 if lead => 1.0,
                k => level_under_lead(k),
            }
    }

    /// `notes` chord by chord, each pitch of a chord once, at its level:
    /// its lead as a note alone, the others under it, all accented by the
    /// strongest weight of the chord (Tontreffer's `_levelsOf`).
    fn levels_of(&self, notes: &[Written]) -> Vec<Levelled> {
        let mut out = Vec::new();
        for group in self.chords_of(notes) {
            let loud_as = group.iter().map(|n| self.notes[n.note].loud_as);
            let weight = loud_as.fold(None, stronger);
            let accent = weight.map_or(1.0, |w| accent::gain(self.kind, w));
            let chord = self.one_per_pitch(&group);
            let top = self.setting.leading.lead.then(|| self.lead_of(&group));
            let harmony = self.harmony(chord.len());
            for &n in &chord {
                let lead = Some(self.notes[n.note].key) == top;
                out.push(Levelled {
                    note: n,
                    gain: if lead { accent } else { accent * harmony },
                    top,
                    chord: chord.len(),
                });
            }
        }
        out
    }

    /// How long a note sounds on after its end.
    fn release(&self) -> Micros {
        match self.setting.closing {
            Micros(0) => release(self.kind),
            closing => closing,
        }
    }

    /// When `n` stops sounding, among the `starts` of all notes, in order
    /// (Tontreffer's `_endOf`), and how much of that on the organ is its
    /// release, no other note following on it.
    fn end_of(&self, n: &Written, starts: &[Micros]) -> (Micros, Micros) {
        let end = n.end();
        let release = self.release();
        let Some(touch) = self.touch() else {
            let released = Micros(end.0.saturating_add(release.0));
            if polyphonic(self.kind) {
                return (released, Micros(0));
            }
            let next = starts.get(starts.partition_point(|&s| s < end));
            let stops = next.map_or(released, |&next| released.min(next));
            return (stops, Micros(0));
        };
        let spread = self.spread.0;
        let low = starts.partition_point(|&s| s.0 < end.0 - spread || s <= n.start);
        let next = starts
            .get(low)
            .filter(|next| next.0 <= end.0.saturating_add(spread));
        let closing = match next {
            Some(_) => Micros(0),
            None => self.setting.closing,
        };
        let legato = |next: Micros| Micros(next.max(end).0.saturating_add(release.0));
        let goes_on = self.notes[n.note].goes_on;
        let held = match (touch, n.weight, next) {
            (.., Some(&next)) if goes_on => legato(next),
            (OrganTouch::Detached, ..) => Micros(n.start.0 + n.length.times(DETACHED_SHARE).0),
            (OrganTouch::Articulated, Some(weight), _) if weight < 0.5 => {
                Micros(n.start.0 + accent::hold(weight, n.length).0)
            }
            (.., Some(&next)) => legato(next),
            _ => end,
        };
        (Micros(held.0.saturating_add(closing.0)), closing)
    }

    /// How much sooner than written a harpsichord's key is let go on a weak
    /// beat ([`accent::hold`]).
    fn held_short(&self, n: &Written) -> Micros {
        match n.weight {
            Some(weight) if self.kind == InstrumentKind::Harpsichord && weight < 0.5 => {
                Micros(n.length.0 - accent::hold(weight, n.length).0)
            }
            _ => Micros(0),
        }
    }

    /// `sounding` with the downbeats of a harpsichord late ([`accent::delay`]):
    /// what starts together in both hands by the same time, its shortest note's
    /// at its strongest weight, so that a chord stays one. On time where it is
    /// all there is, no rest before it, as in a melody.
    fn late(&self, mut sounding: Vec<Sounding>, notes: &[Written]) -> Vec<Sounding> {
        if self.kind != InstrumentKind::Harpsichord || notes.iter().all(|n| n.weight.is_none()) {
            return sounding;
        }
        let mut sorted = notes.to_vec();
        sorted.sort_by_key(|n| n.start);
        let chords = self.chords_of(&sorted);
        let mut late: BTreeMap<Micros, Micros> = BTreeMap::new();
        for chord in &chords {
            let weight = chord.iter().map(|n| n.weight).fold(None, stronger);
            let shortest = chord.iter().map(|n| n.length).min();
            let (Some(weight), Some(shortest)) = (weight, shortest) else {
                continue;
            };
            if chords.len() > 1 || chord[0].start > LEAD {
                let delay = accent::delay(self.kind, weight, shortest);
                late.extend(chord.iter().map(|n| (n.start, delay)));
            }
        }
        for n in &mut sounding {
            n.start.0 += late.get(&n.start).map_or(0, |delay| delay.0);
        }
        sounding.sort_by_key(|n| n.start);
        sounding
    }

    /// `notes` of one hand as they sound at their levels, of the lead's
    /// line where `line`, each to its end among the `starts` of all, the
    /// pitches and starts of `closely` tongued following the note before
    /// closely (Tontreffer's `_levelled`).
    fn levelled(
        &self,
        notes: &[Written],
        starts: &[Micros],
        line: bool,
        closely: &[(Id, Micros)],
    ) -> Vec<Sounding> {
        let release = self.release();
        let organ = self.touch().is_some();
        self.levels_of(notes)
            .into_iter()
            .map(
                |Levelled {
                     note: n,
                     gain,
                     top,
                     chord,
                 }| {
                    let played = &self.notes[n.note];
                    let (end, closing) = self.end_of(&n, starts);
                    let short = self.held_short(&n);
                    let released = Micros(end.0 - n.end().0);
                    let chord_tone = chord > 1
                        && !self.setting.leading.equal
                        && if line {
                            Some(played.key) != top
                        } else {
                            !self.is_sung(&n)
                        };
                    let fade = if organ || released >= release {
                        release
                    } else {
                        released.max(LINE_CROSSFADE)
                    };
                    let attack = match (self.articulation, played.join) {
                        (None, _) | (_, Join::Onset(Onset::Natural)) => 1.0,
                        (_, Join::Onset(Onset::Tongued { attack_fraction })) => attack_fraction,
                        (Some(articulation), _) => run::tongued_share(
                            n.length,
                            self.attack_at(played.hz, played.emphasis),
                            closely.contains(&(self.id(n.note), n.start)),
                            articulation,
                        ),
                    };
                    let ahead = self.ahead(n.note, attack);
                    // Held to the next on the organ, as much sooner as itself.
                    let sooner = match (organ, closing) {
                        (true, Micros(0)) => ahead.0,
                        _ => 0,
                    };
                    let end = Micros(end.0 - sooner - short.0);
                    Sounding {
                        note: n.note,
                        start: n.start,
                        end,
                        gain,
                        levels: Vec::new(),
                        chord_tone,
                        fade,
                        fade_in: Micros(0),
                        attack,
                        ahead,
                        slurs_on: false,
                        entry: None,
                        let_go: Micros(n.end().0 - sooner - short.0).min(Micros(end.0 - closing.0)),
                        closing,
                    }
                },
            )
            .collect()
    }

    /// The unit of value of each start of `notes`, both hands: that of the
    /// notes of its section, chords counted once at their shortest, all of
    /// a chord in the section of its first; of all notes where none.
    fn units(&self, notes: &[Written]) -> impl Fn(Micros) -> Micros {
        let mut changes = self.setting.sections.to_vec();
        changes.sort();
        let mut sections: BTreeMap<Micros, usize> = BTreeMap::new();
        let mut values: Vec<(usize, Vec<Micros>)> = Vec::new();
        let mut sorted = notes.to_vec();
        sorted.sort_by_key(|n| n.start);
        for group in self.chords_of(&sorted) {
            let section = changes.partition_point(|&change| change <= group[0].start);
            for n in &group {
                sections.insert(n.start, section);
            }
            let shortest = group.iter().map(|n| n.length).min().unwrap_or(Micros(0));
            match values.iter_mut().find(|(at, _)| *at == section) {
                Some((_, lengths)) => lengths.push(shortest),
                None => values.push((section, vec![shortest])),
            }
        }
        let all = organ::run::unit_of_value(values.iter().flat_map(|(_, l)| l.iter().copied()));
        let units: BTreeMap<usize, Micros> = values
            .iter()
            .map(|(section, lengths)| {
                (*section, organ::run::unit_of_value(lengths.iter().copied()))
            })
            .collect();
        move |start| {
            sections
                .get(&start)
                .and_then(|section| units.get(section))
                .copied()
                .unwrap_or(all)
        }
    }

    /// How long before a note of its pitch, `apart` after its start, a
    /// note stops but on the organ (Tontreffer's `_attackGap`).
    fn attack_gap(&self, apart: Micros) -> Micros {
        if self.articulation.is_some() {
            Micros(0)
        } else {
            repeat_gap(self.kind, self.setting.lets_go, apart)
        }
    }

    /// Whether `before`, of the pitch of `next` and earlier, is held on
    /// through it on the organ (Tontreffer's `_holds`).
    fn holds(&self, before: &Sounding, next: &Sounding) -> bool {
        matches!(self.touch(), Some(touch) if touch != OrganTouch::Detached)
            && next.chord_tone
            && self.notes[next.note].swell == self.notes[before.note].swell
            && next.start.0 - before.stops().0 <= self.spread.0
            && next.end.0 - before.start.0 <= MAX_NOTE.0
    }

    /// `sounding`, in order of start, each note struck again while it
    /// sounds stopping before, or held through on the organ, two of one
    /// pitch at one start one (Tontreffer's `_struck`).
    fn struck(&self, sounding: Vec<Sounding>, notes: &[Written]) -> Vec<Sounding> {
        let unit_at = self.units(notes);
        let organ = self.touch().is_some();
        let cuts_repeated = self.setting.lets_go
            || self.setting.leading.lead
            || self.setting.leading.equal
            || !polyphonic(self.kind)
            || organ
            || matches!(
                self.kind,
                InstrumentKind::Guitar | InstrumentKind::PluckedCello
            );
        // Let go, it rings on to there by its release.
        let rings_under =
            cuts_repeated && self.kind == InstrumentKind::Harp && !self.setting.lets_go;
        let mut out: Vec<Sounding> = Vec::new();
        let mut last: BTreeMap<Id, usize> = BTreeMap::new();
        for n in sounding {
            let id = self.id(n.note);
            if let Some(&i) = last.get(&id) {
                let together = n.start == out[i].start;
                if together || self.holds(&out[i], &n) {
                    let before = &mut out[i];
                    if !together {
                        before.levels.push((n.start, n.gain));
                    } else {
                        before.gain = before.gain.max(n.gain);
                    }
                    if n.end >= before.end {
                        before.fade = n.fade;
                        before.closing = n.closing;
                    }
                    before.end = before.end.max(n.end);
                    before.let_go = before.let_go.max(n.let_go);
                    before.chord_tone = before.chord_tone && n.chord_tone;
                    if n.attack > before.attack {
                        (before.attack, before.ahead) = (n.attack, n.ahead);
                    }
                    continue;
                }
                let before = &out[i];
                let apart = Micros(n.start.0 - before.start.0);
                let gap = if n.start.0 - before.stops().0 > self.spread.0 || !organ {
                    self.attack_gap(apart)
                } else {
                    let at = before.levels.last().map_or(before.start, |&(at, _)| at);
                    organ::run::repeat_gap(apart, unit_at(at), Micros(0))
                };
                let begins = Micros(n.start.0 - n.ahead.0);
                let rule = Micros(begins.0 - gap.0);
                let middle = match before.levels.last() {
                    Some(&(at, _)) => Micros(at.0 + (n.start.0 - at.0) / 2),
                    None => rule,
                };
                let cut = middle.max(rule);
                if before.closing.0 > 0 && cut > before.stops() {
                    // Its release ends at the repeat at the latest.
                    let before = &mut out[i];
                    let stops = before.stops();
                    let room = Micros((begins.0 - stops.0).max(0));
                    (before.closing, before.fade) =
                        run::ending(before.closing, room, release(self.kind));
                    before.end = Micros(stops.0 + before.closing.0);
                } else if rings_under {
                    // A harp's string is not silenced for its next pluck.
                    let before = &mut out[i];
                    let faded = Micros(begins.0.saturating_add(release(self.kind).0));
                    before.end = before.end.min(faded);
                } else if cuts_repeated && cut <= before.end {
                    let before = &mut out[i];
                    before.closing = Micros(0);
                    before.end = cut;
                    before.let_go = before.let_go.min(cut);
                    before.fade = release(self.kind);
                }
            }
            last.insert(id, out.len());
            out.push(n);
        }
        out
    }

    /// The upper hand's `notes`, in order, as a line: none for a note of no
    /// length or starting within the spread of the one before or after it,
    /// as of a chord (Tontreffer's `lineOf`).
    fn line_of(&self, notes: &[Written]) -> Vec<Option<Written>> {
        let together = |i: usize, j: Option<usize>| {
            j.and_then(|j| notes.get(j))
                .is_some_and(|other| (notes[i].start.0 - other.start.0).abs() <= self.spread.0)
        };
        (0..notes.len())
            .map(|i| {
                let alone = notes[i].length.0 > 0
                    && !together(i, i.checked_sub(1))
                    && !together(i, Some(i + 1));
                alone.then_some(notes[i])
            })
            .collect()
    }

    /// Whether `next` is slurred to `before`, of the line, by its
    /// articulation, at most `touching` after its end (Tontreffer's
    /// `Articulation._joins`); not a note of an onset of its own.
    fn joins(&self, before: &Written, next: &Written, touching: Micros) -> bool {
        let Some(articulation) = self.articulation else {
            return false;
        };
        let limit = articulation.slur_limit;
        self.notes[next.note].join == Join::Auto
            && self.id(before.note) != self.id(next.note)
            && next.start > before.start
            && next.start.0 - before.end().0 <= touching.0
            && (self.notes[before.note].goes_on
                || before.length.max(self.notes[before.note].counts_as) < limit
                || next.length < limit)
    }

    /// The pitch and start of each note of `line` tongued following the
    /// one before closely: less than `gap` after its end, not slurred to it
    /// (Tontreffer's `Articulation.followsClosely`).
    fn following_closely(
        &self,
        line: &[Option<Written>],
        touching: Micros,
        gap: Micros,
    ) -> Vec<(Id, Micros)> {
        line.windows(2)
            .filter_map(|pair| match pair {
                [Some(before), Some(next)]
                    if next.start.0 - before.end().0 < gap.0
                        && !self.joins(before, next, touching) =>
                {
                    Some((self.id(next.note), next.start))
                }
                _ => None,
            })
            .collect()
    }

    /// `sounding` with each note of a slur of the `line` taking over from
    /// the one before by a crossfade, read from where it is at its held
    /// level (Tontreffer's `_slurred`).
    fn slurred(
        &self,
        sounding: Vec<Sounding>,
        line: &[Option<Written>],
        touching: Micros,
    ) -> Vec<Sounding> {
        let Some(articulation) = self.articulation else {
            return sounding;
        };
        let mut into: BTreeMap<(Id, Micros), SlurJoin> = BTreeMap::new();
        let mut out_of: BTreeMap<(Id, Micros), SlurJoin> = BTreeMap::new();
        for pair in line.windows(2) {
            let [Some(before), Some(next)] = pair else {
                continue;
            };
            if !self.joins(before, next, touching) {
                continue;
            }
            let as_line = |n: &Written| LineNote {
                hz: self.notes[n.note].hz,
                start: n.start,
                length: n.length,
                join: Join::Auto,
                seed: 0,
                emphasis: 0.0,
            };
            let key = i64::from(self.notes[next.note].key);
            let join = run::slur_join(&as_line(before), &as_line(next), key, articulation);
            into.insert((self.id(next.note), next.start), join);
            out_of.insert((self.id(before.note), before.start), join);
        }
        sounding
            .into_iter()
            .map(|n| {
                let at = (self.id(n.note), n.start);
                let (into, out) = (into.get(&at), out_of.get(&at));
                let played = &self.notes[n.note];
                let hz = played.hz;
                Sounding {
                    start: into.map_or(n.start, |j| j.in_from),
                    end: out.map_or(n.end, |j| j.out_to),
                    slurs_on: out.is_some(),
                    fade: out.map_or(n.fade, |j| Micros(j.out_to.0 - j.out_from.0)),
                    fade_in: into.map_or(n.fade_in, |j| Micros(j.in_to.0 - j.in_from.0)),
                    entry: match into {
                        Some(_) => Some((
                            self.attack_at(hz, played.emphasis).times(n.attack),
                            Micros((1e6 / hz).ceil() as i64),
                        )),
                        None => n.entry,
                    },
                    ..n
                }
            })
            .collect()
    }

    /// How long after it starts a note of the share `attack` of its own is
    /// heard.
    fn ahead(&self, note: usize, attack: f64) -> Micros {
        let played = &self.notes[note];
        let mut sound = Note::new(self.setting.instrument.clone(), played.hz, played.length)
            .seed(played.seed)
            .emphasis(played.emphasis)
            .palm_mute(played.palm)
            .swell(played.swell);
        if self.articulation.is_some() {
            sound = sound.onset(Onset::Tongued {
                attack_fraction: attack,
            });
        }
        if let Instrument::Organ(_) = self.setting.instrument {
            sound = sound.key(played.key);
        }
        self.setting.heard.after(&sound)
    }

    /// `sounding` begun so much sooner that each is heard at its start; a slur
    /// crosses there already. On an instrument of one note at a time one that stops
    /// for the next does so where that begins, but keeps half its length.
    fn begun(&self, mut sounding: Vec<Sounding>) -> Vec<Sounding> {
        if !polyphonic(self.kind) {
            // By written start, how much sooner the first begins there.
            let mut begins: BTreeMap<Micros, Micros> = BTreeMap::new();
            for n in sounding.iter().filter(|n| n.entry.is_none()) {
                let ahead = begins.entry(n.start).or_default();
                *ahead = n.ahead.max(*ahead);
            }
            for n in sounding.iter_mut().filter(|n| !n.slurs_on) {
                let next = begins.range(n.let_go..).find(|&(&at, _)| at > n.start);
                let Some((at, ahead)) = next else { continue };
                let stops = Micros((at.0 - ahead.0).max(n.start.0 + (n.end.0 - n.start.0) / 2));
                n.end = n.end.min(stops);
                n.let_go = n.let_go.min(stops);
            }
        }
        for n in sounding.iter_mut().filter(|n| n.entry.is_none()) {
            n.start.0 -= n.ahead.0;
        }
        sounding.sort_by_key(|n| n.start);
        sounding
    }

    /// Whether a note of the share `attack` of its own that sounds up to
    /// `sounds` goes on past its start as the note of its own attack.
    fn goes_on(&self, attack: f64, sounds: Micros) -> bool {
        match self.articulation {
            Some(a) if attack != 1.0 => sounds.0 > a.tongued_start.0 + a.tongued_crossfade.0,
            _ => false,
        }
    }

    /// The notes of `sounding` slurred to each, by their places, one after another;
    /// and whether each is slurred to another that sounds.
    fn strings(&self, sounding: &[Sounding]) -> (Vec<Vec<usize>>, Vec<bool>) {
        let mut slurred = vec![Vec::new(); sounding.len()];
        let mut follows = vec![false; sounding.len()];
        if self.setting.befores.iter().all(Option::is_none) {
            return (slurred, follows);
        }
        let mut places = vec![None; self.notes.len()];
        for (i, n) in sounding.iter().enumerate() {
            places[n.note] = Some(i);
        }
        // The place of the first of its string, of each met. In order of their
        // starts, a note comes after the one it is slurred to.
        let mut firsts: Vec<usize> = (0..sounding.len()).collect();
        let mut order: Vec<usize> = (0..sounding.len()).collect();
        order.sort_by_key(|&i| sounding[i].start.0 + sounding[i].ahead.0);
        for i in order {
            let before = self.setting.befores[sounding[i].note];
            if let Some(before) = before.and_then(|before| places[before]) {
                firsts[i] = firsts[before];
                slurred[firsts[i]].push(i);
                follows[i] = true;
            }
        }
        (slurred, follows)
    }

    /// `string` of `sounding`, by their places, the first plucked and the others
    /// slurred, up to `total` samples.
    fn on_a_string(&self, sounding: &[Sounding], string: &[usize], total: i64) -> Placed {
        let rate = self.setting.rate;
        let samples = |time: Micros| signed_sample_at(time, rate).max(0) as u64;
        let total = total.max(0) as u64;
        let slurred = string.iter().map(|&i| {
            let n = &sounding[i];
            let played = &self.notes[n.note];
            Slurred {
                hz: played.hz,
                start: Micros(n.start.0 + n.ahead.0),
                emphasis: played.emphasis,
                level: played.gain * n.gain,
            }
        });
        let slurred: Vec<Slurred> = slurred.collect();
        let (first, last) = (&sounding[string[0]], &sounding[string[string.len() - 1]]);
        let key = self.notes[last.note].key;
        let ends = if self.setting.lets_go {
            Ends::LetGo(key, samples(last.let_go).min(total))
        } else {
            Ends::Faded(
                key,
                samples(last.end).min(total),
                samples(last.fade) as usize,
            )
        };
        let begins = samples(first.start);
        let mut placed = slurred::placed(
            self.setting.instrument,
            self.notes[first.note].palm,
            &slurred,
            begins,
            ends,
            self.notes[first.note].seed,
            self.setting.track_gain,
            rate,
        );
        if self.setting.cut.is_some() {
            let left = usize::try_from(total.saturating_sub(begins)).unwrap_or(usize::MAX);
            placed.placement.count = placed.placement.count.min(left);
        }
        placed
    }

    /// The clips and placements of `sounding`, up to `total` samples: each
    /// pitch, seed, emphasis, palm, swell box and attack one clip, as long as its longest
    /// note sounds (Tontreffer's `_notesMixer`).
    fn placed(&self, sounding: &[Sounding], total: i64) -> Vec<Placed> {
        let rate = self.setting.rate;
        let samples = |time: Micros| signed_sample_at(time, rate);
        // Each pitch, seed, emphasis, palm, swell box and attack and how long it sounds at most.
        let mut longest: Vec<(Layer, Micros)> = Vec::new();
        // How it is struck; 0 and −0 are one emphasis.
        let struck = |note: usize| {
            let note = &self.notes[note];
            ((note.emphasis + 0.0).to_bits(), note.palm, note.swell)
        };
        let layer = |n: &Sounding| {
            let seed = self.notes[n.note].seed;
            (self.id(n.note), seed, struck(n.note), n.attack.to_bits())
        };
        for n in sounding {
            let (from, within) = n.entry.unwrap_or((Micros(0), Micros(0)));
            let sounds = Micros(n.end.0 - n.start.0 + from.0 + within.0);
            match longest.iter_mut().find(|(at, _)| *at == layer(n)) {
                Some((_, before)) => *before = (*before).max(sounds),
                None => longest.push((layer(n), sounds)),
            }
        }
        // How long a note of the pitch, seed, emphasis, palm and swell box of
        // `note`, of its own attack, sounds at most.
        let own = |note: usize| {
            let (id, seed) = (self.id(note), self.notes[note].seed);
            longest
                .iter()
                .filter(|&&((i, s, e, attack), sounds)| {
                    i == id
                        && s == seed
                        && e == struck(note)
                        && (attack == 1f64.to_bits()
                            || self.goes_on(f64::from_bits(attack), sounds))
                })
                .map(|&(_, sounds)| sounds)
                .max()
                .unwrap_or(Micros(0))
        };
        let clip = |n: &Sounding, attack: f64| {
            let played = &self.notes[n.note];
            let note = |length| {
                let note = Note::new(self.setting.instrument.clone(), played.hz, length)
                    .seed(played.seed)
                    .emphasis(played.emphasis)
                    .palm_mute(played.palm)
                    .swell(played.swell);
                match self.setting.instrument {
                    Instrument::Organ(_) => note.key(played.key),
                    _ => note,
                }
            };
            match self.articulation {
                Some(a) if attack != 1.0 => {
                    let onset = Onset::Tongued {
                        attack_fraction: attack,
                    };
                    Clip::start(note(run::tongued_length(a)).onset(onset), rate)
                }
                _ => {
                    let length = render_length(self.kind, own(n.note));
                    Clip::new(Sound::Note(note(length)), rate)
                }
            }
        };
        let release = samples(release(self.kind));
        let mut placed = Vec::new();
        let (slurred, follows) = self.strings(sounding);
        for (i, n) in sounding.iter().enumerate() {
            if follows[i] {
                continue;
            }
            if !slurred[i].is_empty() {
                let string: Vec<usize> = [i].into_iter().chain(slurred[i].clone()).collect();
                placed.push(self.on_a_string(sounding, &string, total));
                continue;
            }
            let written = samples(n.start);
            let early = (-written).max(0);
            let at = written + early;
            let skip = match n.entry {
                Some((from, within)) => Skip::RisingFrom {
                    from: samples(from) as usize,
                    within: samples(within) as usize,
                },
                None => Skip::At(0),
            };
            let mut glides = Vec::new();
            if n.fade_in.0 > 0 {
                glides.push(Glide {
                    at: -early,
                    over: samples(n.fade_in) as usize,
                    to: n.gain,
                });
            }
            glides.extend(n.levels.iter().map(|&(start, gain)| Glide {
                at: samples(start) - at,
                over: release as usize,
                to: gain,
            }));
            let start = clip(n, n.attack);
            let sounds = longest
                .iter()
                .find(|(at, ..)| *at == layer(n))
                .map_or(Micros(0), |&(_, sounds)| sounds);
            let goes = self.articulation.filter(|_| self.goes_on(n.attack, sounds));
            let own_clip = goes.map(|_| clip(n, 1.0));
            let read = match (&own_clip, skip) {
                (Some(own), Skip::At(skip)) => {
                    (own.samples() as i64).min(samples(sounds) + 1) - skip as i64
                }
                (None, Skip::At(skip)) => start.samples() as i64 - skip as i64,
                _ => i64::MAX,
            };
            let count = usize::try_from((total.min(samples(n.end)) - at).min(read)).unwrap_or(0);
            if count == 0 {
                continue;
            }
            let placement = Placement {
                clip: 0,
                at: at as u64,
                skip,
                count,
                gain: self.notes[n.note].gain * self.setting.track_gain,
                level: if n.fade_in.0 > 0 { 0.0 } else { n.gain },
                glides,
                fade_out: (samples(n.fade) as usize).min(count),
                goes_on: None,
                release: false,
            };
            let let_go = Some(LetGo {
                key: self.notes[n.note].key,
                held: usize::try_from(samples(n.let_go) - at).unwrap_or(0),
            });
            let latest = n
                .entry
                .map_or(0, |(from, within)| samples(from) + samples(within));
            match goes {
                Some(a)
                    if placement.count > (samples(a.tongued_start) - latest).max(0) as usize =>
                {
                    let from = samples(a.tongued_start);
                    let over = samples(a.tongued_crossfade).min(start.samples() as i64 - from);
                    let goes_on = GoesOn {
                        clip: 0,
                        from: from as usize,
                        over: over.max(0) as usize,
                    };
                    placed.push(Placed {
                        clip: start,
                        then: own_clip,
                        placement: Placement {
                            goes_on: Some(goes_on),
                            ..placement
                        },
                        let_go,
                    });
                }
                _ => placed.push(Placed {
                    clip: start,
                    then: None,
                    placement,
                    let_go,
                }),
            }
        }
        placed
    }
}
