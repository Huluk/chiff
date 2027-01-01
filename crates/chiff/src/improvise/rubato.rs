//! Rubato a player adds unasked: where the time of a piece is stretched and
//! where it is made up for, from the notes of one track, for all that share
//! its beat.
//!
//! Pianists hold back the one note before the melody arrives on a longer
//! one, the more the longer it ran up to there, most on a downbeat and hardly
//! on one it does not arrive on; and they slow down where a phrase ends. The
//! amounts are set by judgement. A phrase takes the time it is written in, so
//! that nothing drifts; only the last one ends later.

use crate::improvise::{Rubato, RubatoStyle};
use std::collections::{BTreeMap, BTreeSet};

use crate::improvise::expression::Reading;
use crate::improvise::melody::{LineNote, Melody};
use crate::instrument::InstrumentKind;
use crate::plan::harmony::{CHORD_SPAN, CHORD_SPREAD};
use crate::plan::rules::{as_timed, key_of, sound_seed};
use crate::plan::track::{Event, Hand, Lead, Style, Track};
use crate::random::Random;
use crate::time::Micros;

/// How much longer time gets at a strength of 1, as a natural logarithm:
/// before an arrival on a downbeat after a long run, as a share of that on the
/// arrival itself, where the first phrase starts, where a phrase ends and
/// where the last one does.
const BEFORE_ARRIVAL: f64 = 0.4;
const ON_ARRIVAL: f64 = 0.3;
const FIRST_START: f64 = 0.35;
const PHRASE_END: f64 = 0.12;
const LAST_END: f64 = 0.4;

/// How long at most before and after an arrival that lasts, and how long
/// after the first start and before an end, fading out or in.
const BEFORE_LASTS: Micros = Micros(300_000);
const ON_LASTS: Micros = Micros(250_000);
const START_LASTS: f64 = 500_000.0;
const END_LASTS: f64 = 1_000_000.0;

/// A note is arrived on if it is this many times as long as the one before.
const LONGER: f64 = 1.4;

/// The share of the amount right after the last arrival, and after what run
/// it is in full.
const SHORT_RUN: f64 = 0.1;
const LONG_RUN: f64 = 2_500_000.0;

/// The share of the amount up to the metric weight of a beat, in full at 1,
/// and without weights.
const BEAT_WEIGHT: f64 = 0.3;
const OFF_DOWNBEAT: f64 = 0.2;
const UNWEIGHTED: f64 = 0.6;

/// How far the amounts differ by chance, as a share.
const CHANCE: f64 = 0.2;

/// How much earlier than its chord a note of the melody starts at a strength
/// of 1, unless given, and at most: later ones would be no chord to the
/// planner.
const MELODY_LEAD: f64 = 16_000.0;
const MOST_MELODY_LEAD: Micros = CHORD_SPREAD;

/// How much louder than usual the melody is, in dB, for twice that lead: as much
/// as the planner has it over one note under it, so that the lead goes with
/// the whole difference. A hammer thrown harder arrives sooner (Goebl 2001).
const LEAD_DOUBLED_DB: f64 = 9.0;

/// The steps in which a stretch is drawn.
const STEP: i64 = 50_000;

/// A stretch of time: from where to where and how much at each of them.
struct Stretch {
    from: f64,
    to: f64,
    first: f64,
    last: f64,
}

impl Stretch {
    fn at(&self, time: f64) -> f64 {
        if time < self.from || time > self.to || self.to <= self.from {
            return 0.0;
        }
        let x = (time - self.from) / (self.to - self.from);
        self.first + (self.last - self.first) * x
    }
}

/// [`rubato()`](super::rubato()) in `style`.
pub(super) fn made_up(track: &Track, style: RubatoStyle) -> Rubato {
    let strength = if style.strength > 0.0 {
        style.strength.min(1.0)
    } else {
        0.0
    };
    let lead = style
        .melody_lead
        .unwrap_or(Micros((MELODY_LEAD * strength).round() as i64));
    let lead = lead.clamp(Micros(0), MOST_MELODY_LEAD);
    let points = points(track, strength, style.slow_ending);
    points.map_or_else(Rubato::default, |points| Rubato {
        points,
        melody_lead: lead,
        lead_by_touch: style.melody_lead.is_none() && lead.0 > 0,
    })
}

/// The points of a rubato, none at a strength of 0; no list at all for a
/// track that has none.
fn points(track: &Track, strength: f64, slow_ending: bool) -> Option<Vec<(Micros, Micros)>> {
    let phrasing = Reading::of(track, strength)?.phrasing;
    phrasing.line.first()?;
    if strength == 0.0 {
        return Some(Vec::new());
    }
    let line = &phrasing.line;
    let arrivals = arrivals(track, line, strength);
    let mut points: Vec<(Micros, Micros)> = Vec::new();
    for (i, phrase) in phrasing.phrases.iter().enumerate() {
        let from = line[phrase.from].start;
        let sounds_to = line[phrase.to - 1].end;
        let to = phrasing.phrases.get(i + 1).map(|p| line[p.from].start);
        let end = to.map_or(sounds_to, |to| to.min(sounds_to));
        let slowing = |most: f64| Stretch {
            from: end.0 as f64 - END_LASTS,
            to: end.0 as f64,
            first: 0.0,
            last: strength * most,
        };
        let mut stretches = vec![slowing(PHRASE_END)];
        if i == 0 {
            stretches.push(Stretch {
                from: from.0 as f64,
                to: from.0 as f64 + START_LASTS,
                first: strength * FIRST_START,
                last: 0.0,
            });
        }
        let whole = to.unwrap_or(sounds_to);
        let first = arrivals.partition_point(|a| a.at < from);
        // One on the next phrase's start is held back before it here.
        for arrival in arrivals[first..].iter().take_while(|a| a.at <= whole) {
            for (from, to, much) in [
                (arrival.from, arrival.at, arrival.much),
                (arrival.at, arrival.to, ON_ARRIVAL * arrival.much),
            ] {
                stretches.push(Stretch {
                    from: from.0 as f64,
                    to: to.0 as f64,
                    first: much,
                    last: much,
                });
            }
        }
        let ending = (slow_ending && to.is_none()).then_some(slowing(LAST_END));
        draw(from, whole, &stretches, ending.as_ref(), &mut points);
        if to.is_some() {
            // The next phrase starts there itself.
            points.pop();
        }
    }
    Some(points)
}

/// Adds the points of a phrase from `from` to `to`: its `stretches` made up
/// for within it, `last` not.
fn draw(
    from: Micros,
    to: Micros,
    stretches: &[Stretch],
    last: Option<&Stretch>,
    points: &mut Vec<(Micros, Micros)>,
) {
    let mut times = vec![from.0, to.0];
    for stretch in stretches.iter().chain(last) {
        let (start, end) = (stretch.from as i64, stretch.to as i64);
        times.extend((start..=end).step_by(STEP as usize));
        times.push(end);
    }
    times.retain(|t| (from.0..=to.0).contains(t));
    times.sort_unstable();
    times.dedup();
    let spans: Vec<(f64, f64, f64)> = times
        .windows(2)
        .map(|w| {
            let (lasts, middle) = ((w[1] - w[0]) as f64, (w[0] as f64 + w[1] as f64) / 2.0);
            // One may reach into another: the most of them, not their sum.
            let most = stretches.iter().map(|s| s.at(middle)).fold(0.0, f64::max);
            let late = last.map_or(1.0, |s| s.at(middle).exp());
            (lasts, most.exp(), late)
        })
        .collect();
    let written: f64 = spans.iter().map(|s| s.0).sum();
    let stretched: f64 = spans.iter().map(|s| s.0 * s.1).sum();
    let made_up = if stretched > 0.0 {
        written / stretched
    } else {
        1.0
    };
    let mut played = from.0 as f64;
    points.push((from, from));
    for (&time, (lasts, factor, late)) in times[1..].iter().zip(spans) {
        played += lasts * factor * made_up * late;
        points.push((Micros(time), Micros(played.round() as i64)));
    }
}

/// A note of the melody longer than the one before: when it starts, from and
/// to when time is stretched around it, and how much before it.
struct Arrival {
    at: Micros,
    from: Micros,
    to: Micros,
    much: f64,
}

/// The arrivals of `line`, the melody of `track`.
fn arrivals(track: &Track, line: &[LineNote], strength: f64) -> Vec<Arrival> {
    let mut weights: BTreeMap<Micros, f64> = BTreeMap::new();
    for event in &track.events {
        let (at, weight) = match event {
            Event::Note(note) => (note.start, note.weight),
            Event::Chord(chord) => (chord.start, chord.weight),
            Event::Hit(_) => continue,
        };
        if let Some(weight) = weight.filter(|w| (0.0..=1.0).contains(w)) {
            let heaviest = weights.entry(at).or_insert(weight);
            *heaviest = heaviest.max(weight);
        }
    }
    let lasts = |i: usize| match line.get(i + 1) {
        Some(next) => next.start.0 - line[i].start.0,
        None => line[i].end.0 - line[i].start.0,
    };
    let mut arrivals = Vec::new();
    let mut since = line.first().map_or(Micros(0), |n| n.start);
    for (i, note) in line.iter().enumerate().skip(1) {
        let (at, before, own) = (note.start, lasts(i - 1), lasts(i));
        if own as f64 <= LONGER * before as f64 {
            continue;
        }
        let run = ((at.0 - since.0) as f64 / LONG_RUN).min(1.0);
        since = at;
        let metre = match weights.get(&at) {
            Some(weight) => {
                let heavy = ((weight - BEAT_WEIGHT) / (1.0 - BEAT_WEIGHT)).max(0.0);
                OFF_DOWNBEAT + (1.0 - OFF_DOWNBEAT) * heavy
            }
            None if weights.is_empty() => UNWEIGHTED,
            None => OFF_DOWNBEAT,
        };
        let chance = Random::new(sound_seed(track.seed, at, &[]) as i64).next_double();
        arrivals.push(Arrival {
            at,
            from: Micros(at.0 - before.min(BEFORE_LASTS.0)),
            to: Micros(at.0 + own.min(ON_LASTS.0)),
            much: strength
                * BEFORE_ARRIVAL
                * (SHORT_RUN + (1.0 - SHORT_RUN) * run)
                * metre
                * (1.0 + CHANCE * (2.0 * chance - 1.0)),
        });
    }
    arrivals
}

impl Rubato {
    /// [`Rubato::at`].
    pub(super) fn played(&self, time: Micros) -> Micros {
        let after = self.points.partition_point(|p| p.0 <= time);
        let Some(&(written, played)) = after.checked_sub(1).and_then(|i| self.points.get(i)) else {
            return time;
        };
        let into = time.0.saturating_sub(written.0);
        match self.points.get(after) {
            Some(&(to, played_to)) => {
                let share = into as f64 / (to.0 - written.0) as f64;
                Micros(played.0 + ((played_to.0 - played.0) as f64 * share).round() as i64)
            }
            None => Micros(played.0.saturating_add(into)),
        }
    }

    /// [`Rubato::apply`].
    pub(super) fn play(&self, track: Track) -> Track {
        if self.points.is_empty() && self.melody_lead.0 == 0 {
            return track;
        }
        let mut track = track;
        let chords = Chords::of(self, &track);
        let ahead = chords.ahead(&track);
        let moved = |time: Micros| chords.at(time);
        for event in &mut track.events {
            match event {
                Event::Note(note) => {
                    let (start, length) = (note.start, note.length);
                    (note.start, note.length) = chords.held(start, length);
                    if let Some(notes) = ahead.of(note.hand, start, key_of(note.pitch)) {
                        let own = notes.get(&start).map_or(0, |by| by.0);
                        // Up to the next of the melody, early as well.
                        let end = Micros(start.0.saturating_add(length.0));
                        let next = notes.get(&end).map_or(0, |by| by.0);
                        note.start.0 -= own;
                        note.length = Micros((note.length.0 + own - next).max(1));
                    }
                }
                Event::Chord(chord) => {
                    (chord.start, chord.length) = chords.held(chord.start, chord.length);
                }
                Event::Hit(hit) => hit.start = moved(hit.start),
            }
        }
        if let Style::Harmony(Lead::Given(line)) = &mut track.style {
            for (at, _) in line {
                *at = moved(*at);
            }
        }
        for (at, _) in &mut track.pedal {
            *at = moved(*at);
        }
        for at in &mut track.sections {
            *at = moved(*at);
        }
        track.fade_out_at = track.fade_out_at.map(moved);
        track
    }
}

/// Where the chords of a track, notes starting closely one after another,
/// start and end theirs.
struct Chords<'a> {
    rubato: &'a Rubato,
    chords: Vec<(Micros, Micros)>,
}

/// The notes of a melody and how much earlier those struck with others start.
#[derive(Default)]
struct Ahead {
    melody: BTreeSet<(Micros, u8)>,
    /// Whether the melody is one given, by either hand.
    given: bool,
    by: BTreeMap<Micros, Micros>,
}

impl Ahead {
    /// By how much, if the note of `hand` from `start` on `key` is of it.
    fn of(&self, hand: Hand, start: Micros, key: u8) -> Option<&BTreeMap<Micros, Micros>> {
        let of_it = (self.given || hand == Hand::Upper) && self.melody.contains(&(start, key));
        of_it.then_some(&self.by)
    }
}

impl Chords<'_> {
    fn of<'a>(rubato: &'a Rubato, track: &Track) -> Chords<'a> {
        let timed = |own| match track.style {
            Style::Harmony(_) if track.tempo_factor.is_finite() && track.tempo_factor > 0.0 => {
                as_timed(own, track.tempo_factor)
            }
            _ => own,
        };
        let (spread, span) = (timed(CHORD_SPREAD), timed(CHORD_SPAN));
        let mut starts: Vec<Micros> = track
            .events
            .iter()
            .map(|event| match event {
                Event::Note(note) => note.start,
                Event::Chord(chord) => chord.start,
                Event::Hit(hit) => hit.start,
            })
            .collect();
        if let Style::Harmony(Lead::Given(line)) = &track.style {
            starts.extend(line.iter().map(|(at, _)| *at));
        }
        starts.retain(|at| at.0 >= 0);
        starts.sort_unstable();
        let mut chords: Vec<(Micros, Micros)> = Vec::new();
        for at in starts {
            match chords.last_mut() {
                Some((first, last)) if at.0 - last.0 <= spread.0 && at.0 - first.0 <= span.0 => {
                    *last = at;
                }
                _ => chords.push((at, at)),
            }
        }
        Chords { rubato, chords }
    }

    fn ahead(&self, track: &Track) -> Ahead {
        let given = match &track.style {
            Style::Harmony(lead) => matches!(lead, Lead::Given(_)),
            _ => return Ahead::default(),
        };
        let most = as_timed(MOST_MELODY_LEAD, track.tempo_factor).0;
        let lead = self.rubato.melody_lead.0;
        // Where a key struck harder sounds sooner.
        let by_touch =
            self.rubato.lead_by_touch && track.instrument.kind() == InstrumentKind::Piano;
        let Some(melody) = Melody::of(track).and_then(Melody::led) else {
            return Ahead::default();
        };
        let spread = as_timed(CHORD_SPREAD, track.tempo_factor).0;
        let mut struck: BTreeMap<Micros, usize> = BTreeMap::new();
        let mut levels: BTreeMap<Micros, Vec<(u8, f64)>> = BTreeMap::new();
        for event in &track.events {
            if let Event::Note(note) = event {
                *struck.entry(note.start).or_default() += 1;
                if by_touch && note.gain_db.is_finite() {
                    let level = (key_of(note.pitch), note.gain_db);
                    levels.entry(note.start).or_default().push(level);
                }
            }
        }
        let mut by = BTreeMap::new();
        for &(start, key) in &melody {
            let i = self.chords.partition_point(|c| c.0 <= start);
            let Some(&(first, last)) = i.checked_sub(1).and_then(|i| self.chords.get(i)) else {
                continue;
            };
            if struck.range(first..=last).map(|(_, n)| n).sum::<usize>() < 2 {
                continue;
            }
            // Of a chord spread wide the line may have several: its highest.
            let of_chord = melody.range((first, 0)..=(last, u8::MAX));
            if of_chord.map(|(_, key)| *key).max() > Some(key) {
                continue;
            }
            // Never before 0, nor past half the way to what starts before.
            let room = match i.checked_sub(2).and_then(|i| self.chords.get(i)) {
                Some(before) => (self.at(start).0 - self.at(before.1).0) / 2,
                None => self.at(start).0,
            };
            // Nor so far that the next of its chord is none to the planner.
            let mut others = struck
                .range(first..=last)
                .filter(|&(&at, &n)| at != start || n > 1);
            let after = others.next().map_or(0, |(at, _)| (at.0 - start.0).max(0));
            let louder = louder(&levels, (start, key), (first, last));
            let own = lead as f64 * (1.0 + louder / LEAD_DOUBLED_DB);
            let own = (own.round() as i64).min(most);
            by.insert(start, Micros(own.min(room).min(spread - after).max(0)));
        }
        Ahead { melody, given, by }
    }

    fn at(&self, time: Micros) -> Micros {
        let after = self.chords.partition_point(|c| c.0 <= time);
        let Some(&(first, last)) = after.checked_sub(1).and_then(|i| self.chords.get(i)) else {
            return self.rubato.at(time);
        };
        let start = self.rubato.at(first).0;
        if time <= last {
            return Micros(start + (time.0 - first.0));
        }
        self.rubato.at(time).max(Micros(start + (last.0 - first.0)))
    }

    /// The start and the length of what is written from `start` for
    /// `length`.
    fn held(&self, start: Micros, length: Micros) -> (Micros, Micros) {
        if start.0 < 0 || length.0 <= 0 {
            return (start, length);
        }
        let from = self.at(start);
        let to = self.at(Micros(start.0.saturating_add(length.0)));
        (from, Micros((to.0 - from.0).max(1)))
    }
}

/// How much louder, in dB, the note of `melody` is than the others from
/// `first` to `last` on average, by their `levels`; 0 where none is known.
fn louder(
    levels: &BTreeMap<Micros, Vec<(u8, f64)>>,
    melody: (Micros, u8),
    (first, last): (Micros, Micros),
) -> f64 {
    let (mut own, mut others, mut count) = (None, 0.0, 0.0);
    for (&start, notes) in levels.range(first..=last) {
        for &(key, db) in notes {
            if (start, key) == melody {
                own = Some(own.map_or(db, |own: f64| own.max(db)));
            } else {
                others += db;
                count += 1.0;
            }
        }
    }
    match own {
        Some(own) if count > 0.0 => own - others / count,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PianoPedal;
    use crate::improvise::rubato;

    use crate::{
        Claves, Instrument, NoteEnd, Piano, Pitch, Session, TrackChord, TrackHit, TrackNote,
    };

    fn ms(ms: i64) -> Micros {
        Micros(ms * 1000)
    }

    fn piano(events: Vec<Event>) -> Track {
        let style = Style::Harmony(Lead::Highest);
        Track::new(Instrument::Piano(Piano::default()), style, events)
    }

    /// Two phrases in notes of 300 ms with a rest between, each running to one
    /// of 900 ms on the first beat of a bar of 1200 ms, over a bass.
    fn piece() -> Track {
        let upper = [60, 62, 64, 65, 67, 65, 64, 62, 64, 0, 0, 0, 62, 64, 65, 67];
        let more = [69, 67, 65, 64, 65, 64, 62, 61, 60];
        let upper = (0..)
            .zip(upper.into_iter().chain(more))
            .filter(|(_, key)| *key > 0);
        let upper = upper.map(|(i, key)| {
            let weight = if i % 4 == 0 { 1.0 } else { 0.15 };
            let length = if i == 8 || i == 24 { 900 } else { 300 };
            TrackNote::new(Pitch::Key(key + 12), ms(i * 300), ms(length)).weight(weight)
        });
        let lower =
            (0..32).map(|i| TrackNote::new(Pitch::Key(48), ms(i * 300), ms(300)).hand(Hand::Lower));
        piano(upper.chain(lower).map(Event::Note).collect())
    }

    fn starts(track: &Track) -> Vec<i64> {
        let start = |event: &Event| match event {
            Event::Note(note) => note.start.0,
            Event::Chord(chord) => chord.start.0,
            Event::Hit(hit) => hit.start.0,
        };
        track.events.iter().map(start).collect()
    }

    #[test]
    fn holds_back_before_an_arrival_and_makes_up_for_it() {
        let rubato = rubato(&piece(), 1.0);
        let lasts = |from: i64, to: i64| rubato.at(ms(to)).0 - rubato.at(ms(from)).0;
        // Of the notes of the run the last is the longest; a downbeat it runs
        // over is not held back.
        assert!(lasts(2100, 2400) > ms(330).0);
        for start in [900, 1200, 1500, 1800] {
            assert!(lasts(start, start + 300) < ms(300).0);
        }
        // The second phrase starts as written; the last ends late.
        for start in [0, 3600] {
            assert_eq!(rubato.at(ms(start)), ms(start));
        }
        assert!(rubato.at(ms(8100)).0 > ms(8200).0);
        let after = rubato.at(ms(20_000)).0 - rubato.at(ms(8100)).0;
        assert_eq!(after, ms(11_900).0);
        let times: Vec<Micros> = (0..1000).map(|i| rubato.at(ms(i * 10))).collect();
        assert!(times.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn grows_with_its_strength() {
        let track = piece();
        let off = |strength| {
            let rubato = rubato(&track, strength);
            let off = (0..96).map(|i| (rubato.at(ms(i * 100)).0 - ms(i * 100).0).abs());
            off.max().unwrap()
        };
        assert!(0 < off(0.3) && off(0.3) < off(0.6) && off(0.6) < off(1.0));
        assert_eq!(off(f64::INFINITY), off(1.0));
        for none in [0.0, -1.0, f64::NAN] {
            let rubato = rubato(&track, none);
            assert_eq!(rubato, Rubato::default());
            assert_eq!(rubato.apply(track.clone()), track);
        }
        let seeded = rubato(&track.clone().seed(1), 1.0);
        assert_ne!(seeded, rubato(&track, 1.0));
    }

    /// Notes stay joined, hands together, and another track with them.
    #[test]
    fn keeps_what_sounds_together() {
        let style = RubatoStyle::new(1.0).melody_lead(Micros(0));
        let track = piece().note_end(NoteEnd::Release).pedal(vec![
            (ms(600), PianoPedal::DOWN),
            (ms(1200), PianoPedal::UP),
        ]);
        let rubato = rubato(&track, style);
        let claves = Instrument::Claves(Claves::default());
        let hits = (0..16).map(|i| Event::Hit(TrackHit::new(ms(i * 600))));
        let hits = rubato.apply(Track::new(claves, Style::Hits, hits.collect()));
        let played = rubato.apply(track.clone());
        let written = starts(&track);
        let of = |at: i64| {
            let i = written.iter().position(|&w| w == at).unwrap();
            starts(&played)[i]
        };
        for (i, hit) in (0..).zip(starts(&hits)) {
            assert_eq!(hit, of(i * 600_000));
        }
        let pedal = [(600_000, PianoPedal::DOWN), (1_200_000, PianoPedal::UP)];
        assert_eq!(
            played.pedal,
            pedal.map(|(at, pedal)| (Micros(of(at)), pedal))
        );
        let ends = |event: &Event| match event {
            Event::Note(note) => note.start.0 + note.length.0,
            _ => 0,
        };
        assert_eq!(ends(&played.events[0]), of(300_000));
        let session = Session::new(48_000).unwrap();
        session.plan(&played).unwrap();
        session.plan(&hits).unwrap();
    }

    #[test]
    fn ends_on_time_where_the_piece_goes_on() {
        let style = RubatoStyle::new(1.0).slow_ending(false);
        let rubato = rubato(&piece(), style);
        assert_eq!(rubato.at(ms(8100)), ms(8100));
        assert_eq!(rubato.at(ms(9000)), ms(9000));
        assert_ne!(rubato.at(ms(7200)), ms(7200));
    }

    /// The melody over a bass note starts early, and the note before it ends
    /// there; the bass, and a strength of 0, move nothing.
    #[test]
    fn strikes_the_melody_first() {
        let style = |lead| RubatoStyle::new(0.0).melody_lead(lead);
        let track = piece();
        let played = rubato(&track, style(ms(20))).apply(track.clone());
        for (written, played) in track.events.iter().zip(&played.events) {
            let (Event::Note(written), Event::Note(played)) = (written, played) else {
                panic!("a note");
            };
            let ahead = match (written.hand, written.start) {
                (Hand::Lower, _) | (_, Micros(0)) => 0,
                _ => ms(20).0,
            };
            assert_eq!(played.start.0, written.start.0 - ahead);
        }
        let ends = |event: &Event| match event {
            Event::Note(note) => note.start.0 + note.length.0,
            _ => 0,
        };
        assert_eq!(ends(&played.events[0]), ms(280).0);
        let most = rubato(&track, style(ms(500))).apply(track.clone());
        assert_eq!(starts(&most)[1], ms(270).0);
        assert_eq!(rubato(&track, style(ms(-5))).apply(track.clone()), track);
        Session::new(48_000).unwrap().plan(&most).unwrap();
    }

    /// Unless a lead is given, by how much louder it is, on the piano.
    #[test]
    fn strikes_a_louder_melody_sooner() {
        let ahead = |melody: f64, under: f64, instrument: Instrument, style: RubatoStyle| {
            let mut track = piece();
            track.instrument = instrument;
            for event in &mut track.events {
                if let Event::Note(note) = event {
                    note.gain_db = match note.hand {
                        Hand::Upper => melody,
                        Hand::Lower => under,
                    };
                }
            }
            let played = starts(&rubato(&track, style).apply(track.clone()));
            let bass = track.events.iter().position(|event| match event {
                Event::Note(note) => note.hand == Hand::Lower && note.start == ms(300),
                _ => false,
            });
            played[bass.unwrap()] - played[1]
        };
        let piano = || Instrument::Piano(Piano::default());
        let half = RubatoStyle::new(0.5);
        assert_eq!(ahead(0.0, 0.0, piano(), half), 8_000);
        assert_eq!(ahead(-3.0, -3.0, piano(), half), 8_000);
        assert_eq!(ahead(4.5, 0.0, piano(), half), 12_000);
        assert_eq!(ahead(0.0, -9.0, piano(), half), 16_000);
        assert_eq!(ahead(-4.5, 0.0, piano(), half), 4_000);
        assert_eq!(ahead(-40.0, 0.0, piano(), half), 0);
        assert_eq!(ahead(40.0, 0.0, piano(), half), 30_000);
        assert_eq!(ahead(f64::NAN, 0.0, piano(), half), 8_000);
        let given = half.melody_lead(ms(5));
        assert_eq!(ahead(9.0, 0.0, piano(), given), 5_000);
        let harpsichord = Instrument::Harpsichord(crate::Harpsichord::default());
        assert_eq!(ahead(9.0, 0.0, harpsichord, half), 8_000);
    }

    /// A chord spread by hand stays as it was, though time is stretched.
    #[test]
    fn keeps_chords_as_they_are_spread() {
        let mut track = piece();
        let spread = [0, 25, 50].into_iter().zip([50, 55, 59]);
        track.events.extend(spread.map(|(late, key)| {
            Event::Note(TrackNote::new(Pitch::Key(key), ms(2400 + late), ms(500)))
        }));
        let played = starts(&rubato(&track, 1.0).apply(track.clone()));
        let chord = &played[played.len() - 3..];
        assert_eq!(chord[1] - chord[0], 25_000);
        assert_eq!(chord[2] - chord[0], 50_000);
    }

    #[test]
    fn leaves_what_it_cannot_shape() {
        let note = |start, length| {
            Event::Note(TrackNote::new(Pitch::Key(60), Micros(start), Micros(length)).weight(1.0))
        };
        for track in [
            piano(Vec::new()),
            piano(vec![note(-1, 100), note(0, 100)]),
            piano(vec![note(0, 0)]),
            piece().tempo_factor(f64::NAN),
            Track::new(
                Instrument::Piano(Piano::default()),
                Style::Single,
                vec![note(0, 100)],
            ),
        ] {
            assert_eq!(rubato(&track, 1.0), Rubato::default());
        }
        let long = piano(vec![note(0, i64::MAX), note(i64::MAX, i64::MAX)]);
        rubato(&long, 1.0).apply(long);
        // Refused by the planner as it was before.
        let bad = rubato(&piece(), 1.0).apply(piano(vec![note(-5, 100), note(5, -1)]));
        assert_eq!(bad.events[0], note(-5, 100));
        let chord = TrackChord::new(vec![Pitch::Key(60)], ms(600), ms(600));
        let rubato = rubato(&piece(), 1.0);
        assert_ne!(
            starts(&rubato.apply(piano(vec![Event::Chord(chord)]))),
            [600_000]
        );
    }
}
