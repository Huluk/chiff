//! A second voice with suspensions, after the rules of G. H. Stölzel's Kurzer und
//! gründlicher Unterricht (about 1719 to 1749), as translated by Derek Remeš, Music
//! Theory Online 26.3, 2020.
//!
//! Of two voices one, the patient, is struck as a consonance, held while the other,
//! the agent, strikes against it, and goes a step down to a consonance; the agent
//! stays meanwhile (§ 3 to 8). The dissonance falls on the strong part, the
//! consonances before and after on weak ones (§ 6). Against the bass the ninth goes to
//! the octave, the fourth to the third and the seventh to the sixth (§ 9 to 11);
//! under the tune the second goes to the third (§ 14). How much each choice pays
//! stands in `tuning/right-hand`.

use crate::arrange::harmony::Key;
use crate::arrange::right_figures::{LOW, LOWEST, Slot, foreign, has, leads};
use crate::arrange::right_hand::likeliest;
use crate::arrange::right_tables::{second_voice, suspensions as cost};

/// A note, and the one held over before it, if any.
type Way = Option<(u8, Option<u8>)>;

/// How long a note held over into `slot` stays, if there is time for it: a beat, or
/// half or a third of one under a shorter note. The tune waits for the resolution.
fn late(slot: &Slot) -> Option<i64> {
    let lasts = slot.end.0 - slot.start.0;
    if !slot.on_beat {
        None
    } else if lasts * 8 >= slot.beat * 15 {
        Some(slot.beat)
    } else if slot.by_thirds && lasts * 8 >= slot.beat * 5 {
        Some(slot.beat / 3)
    } else if !slot.by_thirds && lasts * 8 >= slot.beat * 7 {
        Some(slot.beat / 2)
    } else {
        None
    }
}

/// The notes of the voice under `slots`, each its start, its end and its key.
pub(super) fn play(slots: &[Slot], tonality: Key) -> Vec<(i64, i64, u8)> {
    let chosen = likeliest(
        slots.len(),
        |i| ways(&slots[i], tonality),
        |i, from, to| step(slots, i, *from, *to),
    );
    let mut notes: Vec<(i64, i64, u8)> = Vec::new();
    for (slot, way) in slots.iter().zip(chosen) {
        let Some((key, over)) = way else { continue };
        let (start, end) = (slot.start.0, slot.end.0);
        let last = notes.last_mut().filter(|last| last.1 == start);
        match (last, over, late(slot)) {
            (Some(last), Some(_), Some(late)) => {
                last.1 = start + late;
                notes.push((start + late, end, key));
            }
            (Some(last), None, _) if last.2 == key => last.1 = end,
            _ => notes.push((start, end, key)),
        }
    }
    notes
}

/// Whether `far` semitones under the tune are a consonance.
fn consonant(far: u8) -> bool {
    matches!(far % 12, 0 | 3 | 4 | 5 | 7 | 8 | 9)
}

fn ways(slot: &Slot, tonality: Key) -> Vec<(Way, f64)> {
    let mut ways = vec![(None, second_voice::NONE)];
    for (far, apart) in (3u8..).zip(second_voice::APART) {
        if slot.over < LOWEST + far {
            continue;
        }
        let key = slot.over - far;
        let mut likely = apart + foreign(key, slot.chord, tonality);
        let in_chord = has(key, slot.chord);
        if !in_chord {
            likely += if slot.on_beat {
                second_voice::OUT_ON_BEAT
            } else {
                second_voice::OUT_OFF_BEAT
            };
        }
        if key < LOW {
            likely += second_voice::LOW;
        }
        ways.push((Some((key, None)), likely));
        // Over the bass it may go to the third of a seventh chord under its seventh.
        let is_third = key % 12 == (slot.chord.0 + slot.chord.1[1]) % 12;
        let resolves = consonant(far) || (far == 6 && is_third);
        if !in_chord || !resolves || late(slot).is_none() {
            continue;
        }
        for held in [key + 1, key + 2] {
            if held + 1 > slot.over || has(held, slot.chord) || !tonality.allows(held % 12) {
                continue;
            }
            let above = |key: u8| (key + 12 - slot.chord.0) % 12;
            let against_bass = match above(held) {
                1 | 2 => held == key + 2 && above(key) == 0,
                5 | 6 => above(key) == slot.chord.1[1],
                _ => false,
            };
            // The ninth goes down a whole tone (§ 9), also where the tune has it.
            let is_short_ninth = above(held) == 1 && above(key) == 0;
            let under_tune = slot.over - held <= 2 && slot.sung && !is_short_ninth;
            if !against_bass && !under_tune {
                continue;
            }
            // The tune is a semitone off, or it clashes with the tune besides.
            let harsh = match (slot.over - held) % 12 {
                1 => cost::UNDER_SEMITONE,
                11 => cost::UNDER_SEVENTH,
                _ => 0.0,
            };
            let gains = cost::SUSPENDED + harsh + if under_tune { cost::UNDER_TUNE } else { 0.0 };
            // How the resolution lies counts less than that it comes.
            ways.push((Some((key, Some(held))), cost::RESOLVED * likely + gains));
        }
    }
    ways
}

fn step(slots: &[Slot], i: usize, from: Way, to: Way) -> f64 {
    const NEVER: f64 = -1000.0;
    let (slot, before) = (&slots[i], &slots[i - 1]);
    let Some((key, held)) = to else { return 0.0 };
    let Some((last, suspended)) = from.filter(|_| slot.follows) else {
        return if held.is_some() { NEVER } else { 0.0 };
    };
    let sounded = before.end.0 - before.start.0 - suspended.and(late(before)).unwrap_or(0);
    if let Some(held) = held {
        let far = before.over - last;
        let over_root = (last + 12 - before.chord.0) % 12;
        let above = (held + 12 - slot.chord.0) % 12;
        let prepared = held == last
            // Also the seventh of a chord, though Stölzel has consonances alone: a
            // dominant seventh held into the close is common later.
            && has(last, before.chord)
            && consonant(far)
            && late(slot).is_some_and(|late| sounded * 8 >= late * 7)
            // The ninth never from the octave, the second never from the fifth.
            && !(matches!(above, 1 | 2) && over_root == 0)
            && !(slot.over - held <= 2 && far == 7)
            // Nor does a suspension hide fifths or octaves in a row with the tune.
            && !(far == slot.over - key && matches!(far, 7 | 12));
        return match (prepared, suspended) {
            (false, _) => NEVER,
            (true, Some(_)) => cost::CHAINED,
            (true, None) => 0.0,
        };
    }
    let apart = key.abs_diff(last);
    let mut likely = leads(before, last, slot, key);
    if apart > 5 {
        likely += cost::WIDE;
    }
    if apart > 2 && !slot.on_beat {
        likely += cost::OFF_BEAT;
    }
    if apart > 0 && !slot.sung && slot.chord == before.chord {
        likely += cost::ALONE;
    }
    likely
}
