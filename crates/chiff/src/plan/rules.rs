//! The performance rules: a part's events into layers and placements.

use std::collections::BTreeMap;

use crate::error::Error;
use crate::instrument::{Capability, Instrument, InstrumentKind};
use crate::plan::layer::{Layer, LayerId, uses_seed};
use crate::plan::line::{self, LineEvent};
use crate::plan::part::{Event, Part, PartChord, Pitch, Texture, Variation};
use crate::plan::placement::{PartFade, Placement, Skip};
use crate::plan::{Plan, Session};
use crate::renderer::check_flute;
use crate::renderer::{Renderer, check_length};
use crate::signal::from_db;
use crate::sound::{Chord, Join, MAX_BOOST_DB, Note, Onset, Sound, Spread};
use crate::time::{Micros, sample_at};

/// How long a note held for its length fades out where it ends: as a key
/// let go on an instrument of several notes at once (Tontreffer's
/// `legatoRelease`), else as a note of a line ends (`sequenceRelease`).
pub(crate) fn release(kind: InstrumentKind) -> Micros {
    match kind {
        InstrumentKind::Piano
        | InstrumentKind::Harp
        | InstrumentKind::Harpsichord
        | InstrumentKind::Guitar => Micros(80_000),
        _ => Micros(50_000),
    }
}

/// How long a stroke fades out where it ends, right into the next
/// stroke's attack, so that attacks never stack (Tontreffer's strums).
const STROKE_FADE: Micros = Micros(40_000);

/// How long the part's fade-out takes (Tontreffer's `trackFadeOut`).
const PART_FADE: Micros = Micros(2_000_000);

/// The longest a layer is rendered for: level 1's longest note.
pub(crate) const MAX_LAYER: Micros = Micros(20_000_000);

/// How long past a note's end a layer is rendered: as long as the
/// instrument's own fade-out at the end of a render, or longer.
pub(crate) fn coda(kind: InstrumentKind) -> Micros {
    match kind {
        InstrumentKind::PlainTone => Micros(20_000),
        _ => Micros(80_000),
    }
}

/// The shortest a layer is rendered for: from this length on, renders of
/// one id agree up to the shorter one's coda (the harp's measured
/// length; the others' is shorter).
pub(crate) const MIN_LAYER: Micros = Micros(580_000);

/// How long a layer is rendered for a note held `held`: past it by the
/// coda, so that the layer sounds unfaded to where the note is cut, at
/// least [`MIN_LAYER`] (but on the plain tone and the clarinet, whose
/// level is measured over their whole render), at most [`MAX_LAYER`].
pub(crate) fn render_length(kind: InstrumentKind, held: Micros) -> Micros {
    let length = held.0.saturating_add(coda(kind).0);
    let length = match kind {
        InstrumentKind::PlainTone | InstrumentKind::Clarinet => length,
        _ => length.max(MIN_LAYER.0),
    };
    Micros(length.min(MAX_LAYER.0))
}

/// One sound of a part as planned, before its layer is found.
struct Sounding {
    sound: Sound,
    start: Micros,
    held: Micros,
    gain: f64,
    fade: Micros,
}

pub(crate) fn plan(session: &Session, part: &Part) -> Result<Plan, Error> {
    let instrument = &part.instrument;
    let needs = match part.texture {
        Texture::Alone => Capability::Note,
        Texture::Line => Capability::Line,
        Texture::Harmony(_) => Capability::Harmony,
        Texture::Strums => Capability::Strums,
    };
    let planned = !matches!(
        instrument.kind(),
        InstrumentKind::Organ | InstrumentKind::Voice
    );
    if !instrument.supports(needs) || !planned {
        return Err(unsupported(instrument, needs));
    }
    let checker = session.renderer();
    let mut sounding = Vec::new();
    let mut line = Vec::new();
    for (at, event) in part.events.iter().enumerate() {
        if part.texture == Texture::Alone && at > 0 {
            return Err(Error::InvalidEvent { at });
        }
        let (start, gain_db, weight) = match event {
            Event::Note(note) => (note.start, note.gain_db, note.weight),
            Event::Chord(_) if part.texture == Texture::Line => {
                return Err(Error::InvalidEvent { at });
            }
            Event::Chord(chord) => (chord.start, chord.gain_db, chord.weight),
        };
        if start.0 < 0 {
            return Err(Error::InvalidStart { start, at });
        }
        check_gain(gain_db, Some(at))?;
        if !(0.0..=1.0).contains(&weight) {
            return Err(Error::InvalidWeight { weight, at });
        }
        let seed = |pitches: &[Pitch]| match part.variation {
            _ if !uses_seed(instrument.kind()) => 0,
            Variation::Same => part.seed,
            Variation::PerSound => sound_seed(part.seed, start, pitches),
        };
        let gain = from_db(gain_db);
        let fade = match part.texture {
            Texture::Strums => STROKE_FADE,
            _ => release(instrument.kind()),
        };
        match event {
            Event::Note(note) => {
                let onset = onset(instrument, note.join)?;
                let hz = session.hz(note.pitch, at)?;
                let seed = seed(&[note.pitch]);
                let sound = if part.texture == Texture::Strums {
                    stroke(
                        instrument,
                        &PartChord::new(vec![note.pitch], start, note.length),
                        vec![hz],
                        seed,
                    )
                } else {
                    Sound::Note(
                        Note::new(instrument.clone(), hz, note.length)
                            .seed(seed)
                            .onset(onset),
                    )
                };
                checker.check_event(&sound).map_err(|e| at_event(e, at))?;
                if part.texture == Texture::Line {
                    line.push(LineEvent {
                        at,
                        hz,
                        start,
                        length: note.length,
                        join: note.join,
                        seed,
                        gain,
                    });
                    continue;
                }
                sounding.push(Sounding {
                    sound,
                    start,
                    held: note.length,
                    gain,
                    fade,
                });
            }
            Event::Chord(chord) => {
                let hz = chord
                    .pitches
                    .iter()
                    .map(|&pitch| session.hz(pitch, at))
                    .collect::<Result<Vec<_>, _>>()?;
                let seed = seed(&chord.pitches);
                if instrument.supports(Capability::Chord) {
                    let sound = stroke(instrument, chord, hz, seed);
                    checker.check_event(&sound).map_err(|e| at_event(e, at))?;
                    if chord.pitches.is_empty() {
                        continue;
                    }
                    sounding.push(Sounding {
                        sound,
                        start,
                        held: chord.length,
                        gain,
                        fade,
                    });
                } else {
                    let notes = block(&checker, instrument, chord, &hz, seed, at)?;
                    sounding.extend(notes.into_iter().map(|(offset, share, sound)| Sounding {
                        sound,
                        start: Micros(start.0.saturating_add(offset.0)),
                        held: Micros(chord.length.0 - offset.0),
                        gain: share * gain,
                        fade,
                    }));
                }
            }
        }
    }
    let line = line::in_order(line)?;
    if let Instrument::Flute(flute) = instrument {
        check_flute(flute)?;
    }
    check_gain(part.gain_db, None)?;
    let part_gain = from_db(part.gain_db);
    sounding.sort_by_key(|s| s.start);
    let rate = session.sample_rate();
    let fade_out = part.fade_out_at.map(|at| PartFade {
        from: sample_at(at, rate),
        over: sample_at(PART_FADE, rate),
    });
    // Where the part ends, in samples and in time.
    let cut = part.fade_out_at.zip(fade_out).map(|(at, fade)| {
        (
            fade.from + fade.over,
            Micros(at.0.max(0).saturating_add(PART_FADE.0)),
        )
    });
    let kind = instrument.kind();
    let mut placed = Vec::new();
    if part.texture == Texture::Line {
        for (layer, mut p) in line::plan(instrument, &line, part_gain, rate, cut) {
            if let Some((end, _)) = cut {
                if p.at >= end {
                    continue;
                }
                p.count = p
                    .count
                    .min(usize::try_from(end - p.at).unwrap_or(usize::MAX));
                p.fade_out = p.fade_out.min(p.count);
            }
            placed.push((layer, p));
        }
        placed.sort_by_key(|(_, p)| p.at);
    }
    for s in sounding {
        let at = sample_at(s.start, rate);
        let held = match cut {
            Some((end, _)) if at >= end => continue,
            Some((_, ends)) => s.held.min(Micros(ends.0 - s.start.0)),
            None => s.held,
        };
        // A note held into the longest layer's coda sounds to the layer's
        // end, faded by its coda alone.
        let capped = held.0.saturating_add(coda(kind).0) > MAX_LAYER.0;
        let mut count = if capped {
            u64::MAX
        } else {
            sample_at(Micros(s.start.0.saturating_add(held.0)), rate) - at
        };
        if let Some((end, _)) = cut {
            count = count.min(end - at);
        }
        let layer = Layer::new(with_length(s.sound, render_length(kind, held)), rate);
        let count = usize::try_from(count).unwrap_or(usize::MAX);
        let fade_out = if capped {
            0
        } else {
            usize::try_from(sample_at(s.fade, rate)).unwrap_or(usize::MAX)
        };
        placed.push((
            layer,
            Placement {
                layer: 0,
                at,
                skip: Skip::At(0),
                count,
                gain: s.gain * part_gain,
                level: 1.0,
                glides: Vec::new(),
                fade_out: fade_out.min(count),
            },
        ));
    }
    Ok(gather(rate, placed, fade_out))
}

/// The plan of `placed`, each a layer and a placement of it (its `layer`
/// field aside), in order: each id one layer, in the order of its first
/// use, rendered as long as its longest use needs.
fn gather(rate: u32, placed: Vec<(Layer, Placement)>, fade_out: Option<PartFade>) -> Plan {
    let mut layers: Vec<Layer> = Vec::new();
    let mut found: BTreeMap<LayerId, usize> = BTreeMap::new();
    let mut placements = Vec::new();
    for (layer, placement) in placed {
        let index = match found.get(layer.id()) {
            Some(&index) => {
                let length = sound_length(layers[index].sound()).max(sound_length(layer.sound()));
                layers[index] = layers[index].clone().lengthened(length);
                index
            }
            None => {
                found.insert(layer.id().clone(), layers.len());
                layers.push(layer);
                layers.len() - 1
            }
        };
        placements.push(Placement {
            layer: index,
            ..placement
        });
    }
    for p in &mut placements {
        p.count = p.count.min(layers[p.layer].samples());
        p.fade_out = p.fade_out.min(p.count);
    }
    Plan::new(rate, layers, placements, fade_out)
}

fn sound_length(sound: &Sound) -> Micros {
    match sound {
        Sound::Note(note) => note.length,
        Sound::Chord(chord) => chord.length,
        _ => unreachable!("a layer is a note or a chord"),
    }
}

/// `sound` rendered for `length`; a chord at least until its last note
/// starts.
fn with_length(sound: Sound, length: Micros) -> Sound {
    match sound {
        Sound::Note(note) => Sound::Note(Note { length, ..note }),
        Sound::Chord(chord) => {
            let offsets = match &chord.spread {
                Spread::Offsets(offsets) => offsets.clone(),
                Spread::Natural => Chord::natural_offsets(
                    &chord.instrument,
                    &chord.hz,
                    chord.direction,
                    chord.seed,
                )
                .unwrap_or_default(),
            };
            let last = offsets.iter().max().map_or(0, |offset| offset.0 + 1);
            Sound::Chord(Chord {
                length: Micros(length.0.max(last)),
                ..chord
            })
        }
        _ => unreachable!("a layer is a note or a chord"),
    }
}

/// A chord of `instrument` at `hz` as level 1 plays it, held `chord.length`.
fn stroke(instrument: &Instrument, chord: &PartChord, hz: Vec<f64>, seed: u64) -> Sound {
    let mut sound = Chord::new(instrument.clone(), hz, chord.length)
        .direction(chord.direction)
        .spread(chord.spread.clone())
        .seed(seed);
    if let Some(accent) = &chord.accent {
        sound = sound.accent(accent.clone());
    }
    Sound::Chord(sound)
}

/// A chord on an instrument without level-1 chords, as notes struck at
/// once (or at the offsets of [`Spread::Offsets`]), each held to the chord's
/// end; the accent's boost on every note equal in pitch to the accented
/// one. Checked as a level-1 chord is: its pitches, its length, its
/// accent, its spread.
fn block(
    checker: &Renderer,
    instrument: &Instrument,
    chord: &PartChord,
    hz: &[f64],
    seed: u64,
    at: usize,
) -> Result<Vec<(Micros, f64, Sound)>, Error> {
    let note =
        |hz: f64, length: Micros| Sound::Note(Note::new(instrument.clone(), hz, length).seed(seed));
    for &hz in hz {
        checker
            .check_event(&note(hz, Micros(1)))
            .map_err(|e| at_event(e, at))?;
    }
    check_length(chord.length).map_err(|e| at_event(e, at))?;
    let boosted = match &chord.accent {
        Some(accent) if accent.index >= hz.len() => {
            return Err(Error::AccentOutOfRange {
                index: accent.index,
                notes: hz.len(),
            });
        }
        Some(accent) if !accent.boost_db.is_finite() || accent.boost_db > MAX_BOOST_DB => {
            return Err(Error::InvalidBoost {
                boost_db: accent.boost_db,
            });
        }
        Some(accent) => Some((hz[accent.index], from_db(accent.boost_db))),
        None => None,
    };
    let offsets = match &chord.spread {
        Spread::Natural => vec![Micros(0); hz.len()],
        Spread::Offsets(offsets) => {
            let wrong = Error::InvalidSpread { at: Some(at) };
            if offsets.len() != hz.len()
                || offsets.iter().any(|&o| o.0 < 0 || o >= chord.length)
                || !offsets.contains(&Micros(0))
            {
                return Err(wrong);
            }
            offsets.clone()
        }
    };
    Ok(hz
        .iter()
        .zip(offsets)
        .map(|(&hz, offset)| {
            let share = match boosted {
                Some((exact, boost)) if exact == hz => boost,
                _ => 1.0,
            };
            (offset, share, note(hz, Micros(chord.length.0 - offset.0)))
        })
        .collect())
}

/// The onset a note alone starts with by `join`: its own for
/// [`Join::Auto`], the join's onset on an instrument of tongued onsets
/// (the flute, the clarinet); a slur, which needs a note before it, on none.
fn onset(instrument: &Instrument, join: Join) -> Result<Onset, Error> {
    let what = match join {
        Join::Auto => return Ok(Onset::Natural),
        Join::Onset(onset) if instrument.supports(Capability::Tongued) => return Ok(onset),
        Join::Slur => Capability::Slur,
        Join::Onset(Onset::Tongued { .. }) => Capability::Tongued,
        Join::Onset(Onset::Natural) => Capability::Run,
    };
    Err(unsupported(instrument, what))
}

fn check_gain(gain_db: f64, at: Option<usize>) -> Result<(), Error> {
    if !gain_db.is_finite() || gain_db > MAX_BOOST_DB {
        return Err(Error::InvalidGain { gain_db, at });
    }
    Ok(())
}

/// `error` of level 1 with its `at` naming the event at `at`.
fn at_event(error: Error, at: usize) -> Error {
    let at = Some(at);
    match error {
        Error::InvalidPitch { hz, .. } => Error::InvalidPitch { hz, at },
        Error::InvalidLength { length, .. } => Error::InvalidLength { length, at },
        Error::InvalidOnset {
            attack_fraction, ..
        } => Error::InvalidOnset {
            attack_fraction,
            at,
        },
        Error::InvalidSpread { .. } => Error::InvalidSpread { at },
        error => error,
    }
}

fn unsupported(instrument: &Instrument, what: Capability) -> Error {
    Error::Unsupported {
        instrument: instrument.kind(),
        what,
    }
}

/// The seed of a sound of [`Variation::PerSound`]: the part's seed, the
/// sound's start and its pitches, mixed by SplitMix64.
fn sound_seed(seed: u64, start: Micros, pitches: &[Pitch]) -> u64 {
    let mut hash = mix(seed ^ start.0 as u64);
    for pitch in pitches {
        let (key, cents) = match *pitch {
            Pitch::Key(key) => (u64::from(key), 0),
            Pitch::Exact { key, cents } => (u64::from(key) | 1 << 8, cents.to_bits()),
        };
        hash = mix(mix(hash ^ key) ^ cents);
    }
    hash
}

fn mix(z: u64) -> u64 {
    let z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
