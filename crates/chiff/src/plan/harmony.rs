//! Harmony: a track's notes as written, several at once where they
//! overlap, as Tontreffer's `TrackRequest` plays them.

use std::collections::BTreeMap;

use crate::instrument::organ::{self, OrganTouch};
use crate::instrument::{Instrument, InstrumentKind, clarinet, flute};
use crate::plan::accent;
use crate::plan::clip::Clip;
use crate::plan::expression::{self, PHRASE_GAP, Part, Phrasing};
use crate::plan::melody::{LetGo, Placed};
use crate::plan::placement::{Glide, GoesOn, Placement, Skip};
use crate::plan::rules::{app_length, as_timed, release};
use crate::plan::track::Hand;
use crate::renderer::MAX_NOTE;
use crate::signal::{from_db, power_db};
use crate::sound::{Join, Note, Onset, Sound};
use crate::synth::run::{self, Articulation, LineNote, SlurJoin};
use crate::time::{Micros, samples_for};

/// Longest time from the start of one note to the next for the two to
/// start together, in written time (Tontreffer's `chordSpread`).
const CHORD_SPREAD: Micros = Micros(30_000);

/// Longest time from the first note of a chord to the start of its last, in
/// written time (Tontreffer's `chordSpan`).
const CHORD_SPAN: Micros = Micros(150_000);

/// The most a note of a line starts after the end of the one before to be
/// slurred to it, in written time (Tontreffer's `touchingGap`).
const TOUCHING_GAP: Micros = Micros(15_000);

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

/// The gain of block chords without a lead on the piano and the organ
/// (Tontreffer's `blockChordGain`).
const BLOCK_CHORD_GAIN: f64 = 2.0;

/// How long before a repeat of its pitch a note stops but on the organ
/// (Tontreffer's `repeatAttackGap`).
const REPEAT_GAP: Micros = Micros(50_000);

/// Share of its length a note sounds with [`OrganTouch::Detached`].
const DETACHED_SHARE: f64 = 0.8;

/// A note of a harmony, checked: its Hz, written key, times, metric
/// weight, if any, linear gain, hand, join, seed, emphasis and the number
/// its chance variation is drawn from.
#[derive(Clone)]
pub(crate) struct HarmonyNote {
    pub(crate) hz: f64,
    pub(crate) key: u8,
    pub(crate) start: Micros,
    pub(crate) length: Micros,
    pub(crate) weight: Option<f64>,
    pub(crate) gain: f64,
    pub(crate) hand: Hand,
    pub(crate) join: Join,
    pub(crate) seed: u64,
    pub(crate) emphasis: f64,
    pub(crate) chance: u64,
}

/// How a harmony's chords are led: with a lead or as block chords, its
/// lead on the notes of the given line, keys from a start, if any.
pub(crate) struct Leading {
    pub(crate) lead: bool,
    pub(crate) sung: Vec<(Micros, u8)>,
}

/// What a harmony is played with: its instrument, how many times faster
/// than written it plays, where its sections start, its leading, its gain, the
/// rate, and where it ends as it fades out (in samples and in time).
pub(crate) struct Setting<'a> {
    pub(crate) instrument: &'a Instrument,
    pub(crate) tempo_factor: f64,
    pub(crate) sections: &'a [Micros],
    pub(crate) leading: &'a Leading,
    pub(crate) track_gain: f64,
    pub(crate) rate: u32,
    pub(crate) cut: Option<(u64, Micros)>,
    /// Whether its keys are let go with a release: then none sounds on
    /// under a new stroke of it.
    pub(crate) lets_go: bool,
    /// Whether the piano plays with an improvised expression.
    pub(crate) expressive: bool,
    /// Whether the piano's pedal is improvised: then none sounds on under a
    /// new stroke of its key either.
    pub(crate) pedalled: bool,
}

/// A pitch as one: its written key and the bits of its Hz.
type Id = (u8, u64);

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
/// attack; read from `entry`, a held level and a period, in a slur; its key
/// let go at `let_go`, its written end or before a repeat; of the melody
/// where `leads`; its emphasis, its own or that of an expression.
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
    entry: Option<(Micros, Micros)>,
    let_go: Micros,
    leads: bool,
    emphasis: f64,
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
    // As written, before the pedal holds them.
    let phrasing = setting.expressive.then(|| {
        Phrasing::of(
            top_line(notes, setting, timed(CHORD_SPREAD)),
            timed(PHRASE_GAP),
        )
    });
    let held;
    let notes = if setting.pedalled {
        held = pedalled(notes, timed(CHORD_SPREAD), timed(PHRASE_GAP));
        &held
    } else {
        notes
    };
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
    let sounding = rules.struck(sounding, &all);
    let sounding = rules.slurred(sounding, &line, timed(TOUCHING_GAP));
    let sounding = match &phrasing {
        Some(phrasing) => rules.shaped(sounding, phrasing),
        None => sounding,
    };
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
    let sounds = if end.0 == 0 || organ {
        end
    } else {
        Micros(end.0.saturating_add(release(kind).0))
    };
    let length = faded.map_or(sounds, |faded| sounds.min(faded));
    rules.placed(&sounding, samples_for(length, setting.rate))
}

/// `notes` held as the improvised pedal holds them.
fn pedalled(notes: &[HarmonyNote], spread: Micros, gap: Micros) -> Vec<HarmonyNote> {
    let mut order: Vec<usize> = (0..notes.len()).collect();
    order.sort_by_key(|&i| notes[i].start);
    let line: Vec<expression::LineNote> = order.iter().map(|&i| line_note(&notes[i])).collect();
    let mut held = notes.to_vec();
    for (&i, up) in order.iter().zip(expression::pedalled(&line, spread, gap)) {
        held[i].length = Micros(up.0 - held[i].start.0);
    }
    held
}

fn line_note(note: &HarmonyNote) -> expression::LineNote {
    expression::LineNote {
        start: note.start,
        end: Micros(note.start.0.saturating_add(note.length.0)),
        key: note.key,
    }
}

/// The line that shapes the phrases of `notes`: of the notes starting
/// within `spread` one, the highest of the given line, else the highest of
/// the upper hand; of both hands where the upper plays none.
fn top_line(notes: &[HarmonyNote], setting: &Setting, spread: Micros) -> Vec<expression::LineNote> {
    let upper = notes.iter().any(|n| n.hand == Hand::Upper);
    let sung = |n: &HarmonyNote| {
        let mut sung = setting.leading.sung.iter();
        sung.any(|&(at, key)| key == n.key && (at.0 - n.start.0).abs() <= spread.0)
    };
    let mut candidates: Vec<(bool, &HarmonyNote)> = notes
        .iter()
        .map(|n| (sung(n), n))
        .filter(|&(sung, n)| sung || !upper || n.hand == Hand::Upper)
        .collect();
    candidates.sort_by_key(|(_, n)| n.start);
    let mut line: Vec<(bool, expression::LineNote)> = Vec::new();
    let mut from = Micros(0);
    for (sung, n) in candidates {
        let note = line_note(n);
        match line.last_mut() {
            Some(top) if n.start.0 - from.0 <= spread.0 => {
                if (sung, note.key) > (top.0, top.1.key) {
                    *top = (sung, note);
                }
            }
            _ => {
                from = n.start;
                line.push((sung, note));
            }
        }
    }
    line.into_iter().map(|(_, note)| note).collect()
}

/// The articulation of an instrument of tongued and slurred notes.
fn articulation(instrument: &Instrument) -> Option<&'static Articulation> {
    match instrument {
        Instrument::Flute(_) => Some(flute::run::ARTICULATION),
        Instrument::Clarinet(c) => Some(clarinet::run::articulation(c.sound)),
        _ => None,
    }
}

/// Whether notes of `kind` sound several at once (Tontreffer's
/// `Instrument.polyphonic`).
fn polyphonic(kind: InstrumentKind) -> bool {
    matches!(
        kind,
        InstrumentKind::Piano
            | InstrumentKind::Harp
            | InstrumentKind::Harpsichord
            | InstrumentKind::Guitar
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

    /// The own attack of a note at `hz` on a wind.
    fn attack_at(&self, hz: f64) -> Micros {
        match self.setting.instrument {
            Instrument::Flute(f) => flute::attack_at(hz, flute::alone(f.sound)),
            Instrument::Clarinet(c) => clarinet::attack_at(hz, c.sound),
            _ => Micros(0),
        }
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
                1 => HARMONY_LEVEL,
                k => HARMONY_FLOOR.max(HARMONY_LEVEL / ((k - 1) as f64).sqrt()),
            }
    }

    /// `notes` chord by chord, each pitch of a chord once, at its level:
    /// its lead as a note alone, the others under it, all accented by the
    /// strongest weight of the chord (Tontreffer's `_levelsOf`).
    fn levels_of(&self, notes: &[Written]) -> Vec<Levelled> {
        let mut out = Vec::new();
        for group in self.chords_of(notes) {
            let weight = group.iter().map(|n| n.weight).fold(None, stronger);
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

    /// When `n` stops sounding, among the `starts` of all notes, in order
    /// (Tontreffer's `_endOf`).
    fn end_of(&self, n: &Written, starts: &[Micros]) -> Micros {
        let end = n.end();
        let release = release(self.kind);
        let Some(touch) = self.touch() else {
            let released = Micros(end.0.saturating_add(release.0));
            if polyphonic(self.kind) {
                return released;
            }
            let next = starts.get(starts.partition_point(|&s| s < end));
            return next
                .filter(|&&next| next < released)
                .map_or(released, |&next| next);
        };
        match (touch, n.weight) {
            (OrganTouch::Detached, _) => {
                return Micros(n.start.0 + n.length.times(DETACHED_SHARE).0);
            }
            (OrganTouch::Articulated, Some(weight)) if weight < 0.5 => {
                return Micros(n.start.0 + accent::hold(weight, n.length).0);
            }
            _ => {}
        }
        let spread = self.spread.0;
        let low = starts.partition_point(|&s| s.0 < end.0 - spread || s <= n.start);
        match starts.get(low) {
            Some(&next) if next.0 <= end.0 + spread => Micros(next.max(end).0 + release.0),
            _ => end,
        }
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
        let release = release(self.kind);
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
                    let end = self.end_of(&n, starts);
                    let released = Micros(end.0 - n.end().0);
                    let chord_tone = chord > 1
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
                            self.attack_at(played.hz),
                            closely.contains(&(self.id(n.note), n.start)),
                            articulation,
                        ),
                    };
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
                        entry: None,
                        let_go: n.end(),
                        leads: if line {
                            Some(played.key) == top
                        } else {
                            self.is_sung(&n)
                        },
                        emphasis: played.emphasis,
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
        } else if apart.0 > 2 * REPEAT_GAP.0 {
            REPEAT_GAP
        } else {
            Micros(apart.0 / 4)
        }
    }

    /// Whether `before`, of the pitch of `next` and earlier, is held on
    /// through it on the organ (Tontreffer's `_holds`).
    fn holds(&self, before: &Sounding, next: &Sounding) -> bool {
        matches!(self.touch(), Some(touch) if touch != OrganTouch::Detached)
            && next.chord_tone
            && next.start.0 - before.end.0 <= self.spread.0
            && next.end.0 - before.start.0 <= MAX_NOTE.0
    }

    /// `sounding`, in order of start, each note struck again while it
    /// sounds stopping before, or held through on the organ, two of one
    /// pitch at one start one (Tontreffer's `_struck`).
    fn struck(&self, sounding: Vec<Sounding>, notes: &[Written]) -> Vec<Sounding> {
        let unit_at = self.units(notes);
        let organ = self.touch().is_some();
        let cuts_repeated = self.setting.lets_go
            || self.setting.pedalled
            || self.setting.leading.lead
            || !polyphonic(self.kind)
            || organ
            || self.kind == InstrumentKind::Guitar;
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
                    }
                    before.end = before.end.max(n.end);
                    before.let_go = before.let_go.max(n.let_go);
                    before.chord_tone = before.chord_tone && n.chord_tone;
                    before.attack = before.attack.max(n.attack);
                    continue;
                }
                let before = &out[i];
                let apart = Micros(n.start.0 - before.start.0);
                let gap = if n.start.0 - before.end.0 > self.spread.0 || !organ {
                    self.attack_gap(apart)
                } else {
                    let at = before.levels.last().map_or(before.start, |&(at, _)| at);
                    organ::run::repeat_gap(apart, unit_at(at), Micros(0))
                };
                let rule = Micros(n.start.0 - gap.0);
                let middle = match before.levels.last() {
                    Some(&(at, _)) => Micros(at.0 + (n.start.0 - at.0) / 2),
                    None => rule,
                };
                let cut = middle.max(rule);
                if cuts_repeated && cut <= before.end {
                    let before = &mut out[i];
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

    /// `sounding` with the levels, the emphases and, under the melody,
    /// the delays of an improvised expression, its phrases `phrasing`.
    fn shaped(&self, sounding: Vec<Sounding>, phrasing: &Phrasing) -> Vec<Sounding> {
        let lead = self.setting.leading.lead;
        let mut sounding = sounding;
        for n in &mut sounding {
            let note = &self.notes[n.note];
            let part = match note.hand {
                _ if n.leads => Part::Melody,
                Hand::Lower if lead => Part::Lower,
                _ => Part::Chord,
            };
            n.gain *= from_db(phrasing.level_db(n.start, note.key, part, note.chance));
            let level = n.gain * note.gain;
            n.emphasis = expression::emphasis(power_db(level * level), note.emphasis);
        }
        let leads: Vec<(Micros, f64)> = sounding
            .iter()
            .filter(|n| n.leads)
            .map(|n| (n.start, n.emphasis))
            .collect();
        for n in sounding.iter_mut().filter(|n| !n.leads) {
            let from = leads.partition_point(|&(at, _)| at.0 < n.start.0 - self.spread.0);
            let under = leads
                .get(from)
                .filter(|&&(at, _)| at.0 <= n.start.0 + self.spread.0);
            if let Some(&(_, lead)) = under {
                let late = expression::late(n.emphasis, lead, Micros(n.end.0 - n.start.0));
                n.start = Micros(n.start.0 + late.0).min(n.let_go);
            }
        }
        sounding.sort_by_key(|n| n.start);
        sounding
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
            && (before.length < limit || next.length < limit)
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
                let hz = self.notes[n.note].hz;
                Sounding {
                    start: into.map_or(n.start, |j| j.in_from),
                    end: out.map_or(n.end, |j| j.out_to),
                    fade: out.map_or(n.fade, |j| Micros(j.out_to.0 - j.out_from.0)),
                    fade_in: into.map_or(n.fade_in, |j| Micros(j.in_to.0 - j.in_from.0)),
                    entry: match into {
                        Some(_) => Some((
                            self.attack_at(hz).times(n.attack),
                            Micros((1e6 / hz).ceil() as i64),
                        )),
                        None => n.entry,
                    },
                    ..n
                }
            })
            .collect()
    }

    /// Whether a note of the share `attack` of its own that sounds up to
    /// `sounds` goes on past its start as the note of its own attack.
    fn goes_on(&self, attack: f64, sounds: Micros) -> bool {
        match self.articulation {
            Some(a) if attack != 1.0 => sounds.0 > a.tongued_start.0 + a.tongued_crossfade.0,
            _ => false,
        }
    }

    /// The clips and placements of `sounding`, up to `total` samples: each
    /// pitch, seed, emphasis and attack one clip, as long as its longest note sounds
    /// (Tontreffer's `_notesMixer`).
    fn placed(&self, sounding: &[Sounding], total: i64) -> Vec<Placed> {
        let rate = self.setting.rate;
        let samples = |time: Micros| samples_for(time, rate);
        // Each pitch, seed, emphasis and attack and how long it sounds at most.
        let mut longest: Vec<((Id, u64, u64, u64), Micros)> = Vec::new();
        // 0 and −0 are one emphasis.
        let emphasis = |n: &Sounding| (n.emphasis + 0.0).to_bits();
        let layer = |n: &Sounding| {
            let seed = self.notes[n.note].seed;
            (self.id(n.note), seed, emphasis(n), n.attack.to_bits())
        };
        for n in sounding {
            let (from, within) = n.entry.unwrap_or((Micros(0), Micros(0)));
            let sounds = Micros(n.end.0 - n.start.0 + from.0 + within.0);
            match longest.iter_mut().find(|(at, _)| *at == layer(n)) {
                Some((_, before)) => *before = (*before).max(sounds),
                None => longest.push((layer(n), sounds)),
            }
        }
        // How long a note of the pitch, seed and emphasis of `n`, of its own
        // attack, sounds at most.
        let own = |n: &Sounding| {
            let (id, seed) = (self.id(n.note), self.notes[n.note].seed);
            longest
                .iter()
                .filter(|&&((i, s, e, attack), sounds)| {
                    i == id
                        && s == seed
                        && e == emphasis(n)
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
                    .emphasis(n.emphasis);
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
                    let length = app_length(self.kind, own(n));
                    Clip::new(Sound::Note(note(length)), rate)
                }
            }
        };
        let release = samples(release(self.kind));
        let mut placed = Vec::new();
        for n in sounding {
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
