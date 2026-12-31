use crate::error::Error;
use crate::instrument::cello::passage::Passage;
use crate::instrument::{Capability, Instrument, PalmMute, Phone};
use crate::renderer::check_emphases;
use crate::time::Micros;

/// What a [`crate::Renderer`] renders.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Sound {
    /// One note.
    Note(Note),
    /// Notes one after another, joined or not (flute, clarinet, organ,
    /// voice, cello, guitar).
    Run(Run),
    /// Notes at once as one gesture (guitar strum, harp roll, keys struck
    /// together on the piano, the harpsichord and the organ).
    Chord(Chord),
    /// One hit of a percussion instrument (claves, metronome).
    Hit(Hit),
    /// What sounds of a note from its length on, when it is let go there:
    /// its strings damped, its jacks or its action falling back, its breath
    /// or its pipes stopping. The end of [`Sound::Note`] by itself, from
    /// [`crate::Samples::held`] on, sample for sample: it follows the same
    /// note held longer without a crossfade. On every instrument but the
    /// percussion, at most [`crate::MAX_RELEASE`] long; its loudness is what
    /// is left of the note's, not note loudness.
    Release(Note),
}

impl Sound {
    pub(crate) fn instrument(&self) -> &Instrument {
        match self {
            Sound::Note(note) | Sound::Release(note) => &note.instrument,
            Sound::Chord(chord) => &chord.instrument,
            Sound::Run(run) => &run.instrument,
            Sound::Hit(hit) => &hit.instrument,
        }
    }

    /// The palm on the strings.
    pub(crate) fn palm_mute(&self) -> PalmMute {
        match self {
            Sound::Note(note) | Sound::Release(note) => note.palm_mute,
            Sound::Chord(chord) => chord.palm_mute,
            Sound::Run(run) => run.palm_mute,
            Sound::Hit(_) => PalmMute::OFF,
        }
    }
}

/// One note.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub instrument: Instrument,
    pub hz: f64,
    /// How long the note is held: its key down, its string left to ring,
    /// its breath blown. Up to there it sounds the same however long it is
    /// held, but on a voice and a cello; its release follows, on every instrument (`doc/concepts.md`,
    /// "A note's length"), so its samples are longer
    /// ([`crate::Samples::held`]).
    pub length: Micros,
    pub seed: u64,
    pub onset: Onset,
    /// The written key pressed, a MIDI note number (60 is C4), whatever
    /// pitch it is tuned to, in a Scala tuning too; `None`: the compass's
    /// edges and the ranks' break-back read the key nearest `hz` on the
    /// A4 = 440 Hz scale, the reeds' levels its place on that scale,
    /// fractions included. Only the organ reads it, for what its
    /// builder chose by key: its compass's edges, its ranks' break-back and
    /// its reeds' levels ([`crate::Organ`]); its pitch and the rest of its
    /// voicing follow `hz`, which the key is not checked against. Other
    /// instruments ignore it. A key above 127 is [`Error::InvalidKey`].
    /// **Unstable**: what it changes may change in any release until
    /// Tontreffer sends it.
    pub key: Option<u8>,
    /// How strongly the note is played, heard in its timbre alone: from −1,
    /// the instrument's own pianissimo, over 0, the sound as it is, taken
    /// as mezzo-forte, to 1, its own fortissimo. It never changes the
    /// loudness: a caller that wants a stressed note louder too adds gain
    /// of its own. Outside −1 to 1, or NaN, it is
    /// [`Error::InvalidEmphasis`]; any but 0 on an instrument without it
    /// ([`Capability::Emphasis`]), for now all but the piano,
    /// the guitar, the harp, the flute and the clarinet, is [`Error::Unsupported`].
    pub emphasis: f64,
    /// How firmly the palm rests on the strings, by default not at all. Any but
    /// [`PalmMute::OFF`] on an instrument without it ([`Capability::PalmMute`]),
    /// all but the guitar, is [`Error::Unsupported`].
    pub palm_mute: PalmMute,
}

impl Note {
    /// A note of `instrument` at `hz`, `length` long, of seed 0 and the
    /// instrument's own attack.
    pub fn new(instrument: Instrument, hz: f64, length: Micros) -> Note {
        Note {
            instrument,
            hz,
            length,
            seed: 0,
            onset: Onset::Natural,
            key: None,
            emphasis: 0.0,
            palm_mute: PalmMute::OFF,
        }
    }

    pub fn seed(self, seed: u64) -> Note {
        Note { seed, ..self }
    }

    pub fn onset(self, onset: Onset) -> Note {
        Note { onset, ..self }
    }

    /// From −1 to 1, [`Note::emphasis`].
    pub fn emphasis(self, emphasis: f64) -> Note {
        Note { emphasis, ..self }
    }

    /// Played with the palm on the strings, [`Note::palm_mute`].
    pub fn palm_mute(self, palm_mute: PalmMute) -> Note {
        Note { palm_mute, ..self }
    }

    /// The note played on `key`, [`Note::key`].
    pub fn key(self, key: u8) -> Note {
        Note {
            key: Some(key),
            ..self
        }
    }
}

/// How a note starts.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Onset {
    /// The instrument's own attack, as an isolated note starts.
    Natural,
    /// A tongued, lighter attack (flute, clarinet): it rises in this
    /// fraction of the instrument's own attack time, 0 < fraction ≤ 1.
    /// Smaller is quicker; 1 is the same as `Natural`.
    Tongued { attack_fraction: f64 },
}

/// Notes one after another (flute, clarinet, cello, organ, voice, guitar),
/// as long as its steps together, and past that by the release of its last
/// note. A run of
/// rests only is silence of its length; a run of
/// no steps is silence of length 0 (no samples).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub instrument: Instrument,
    pub steps: Vec<Step>,
    pub seed: u64,
    /// The part of a melody of the cello that it plays, for the planner.
    pub(crate) passage: Option<Passage>,
    /// The emphasis of each note of a string of the guitar slurred in a track,
    /// which is as loud as its first note alone; empty: a run as such.
    pub(crate) emphases: Vec<f64>,
    /// The palm on that string.
    pub(crate) palm_mute: PalmMute,
}

impl Run {
    /// A run of `steps` on `instrument`, of seed 0.
    pub fn new(instrument: Instrument, steps: Vec<Step>) -> Run {
        Run {
            instrument,
            steps,
            seed: 0,
            passage: None,
            emphases: Vec::new(),
            palm_mute: PalmMute::OFF,
        }
    }

    pub fn seed(self, seed: u64) -> Run {
        Run { seed, ..self }
    }
}

/// A step of a run.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Note(StepNote),
    /// Silence; the only way a gap between notes is written.
    Rest(Micros),
}

/// A note of a run, sounding from its start to the next step's start,
/// before a rest and as the last its release after that.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct StepNote {
    pub hz: f64,
    pub length: Micros,
    pub join: Join,
    /// A voice's phone on this note, a vowel gliding there from the one
    /// before as the pitch does; `None`: the voice's own. For now the
    /// voice takes no hum on a step, nor a vowel while it hums:
    /// [`Error::Unsupported`] `{ .., Phone }`, as is `Some` on any
    /// other instrument.
    pub phone: Option<Phone>,
    /// As [`Note::key`].
    pub key: Option<u8>,
}

impl Step {
    /// A note joined as [`Join::Auto`] chooses.
    pub fn note(hz: f64, length: Micros) -> Step {
        Step::joined(hz, length, Join::Auto)
    }

    pub fn joined(hz: f64, length: Micros, join: Join) -> Step {
        Step::Note(StepNote {
            hz,
            length,
            join,
            phone: None,
            key: None,
        })
    }

    /// A voice's note sung on `phone`, e.g. a [`crate::Vowel`].
    pub fn sung(hz: f64, length: Micros, join: Join, phone: impl Into<Phone>) -> Step {
        Step::Note(StepNote {
            hz,
            length,
            join,
            phone: Some(phone.into()),
            key: None,
        })
    }

    pub fn rest(length: Micros) -> Step {
        Step::Rest(length)
    }

    /// A note played on `key`, [`StepNote::key`]. On a rest it does
    /// nothing: the rest stays a rest, with no key.
    pub fn key(self, key: u8) -> Step {
        match self {
            Step::Note(note) => Step::Note(StepNote {
                key: Some(key),
                ..note
            }),
            rest => rest,
        }
    }
}

/// How a note of a run starts after the step before.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Join {
    /// Chosen from the pitches, lengths and rests.
    Auto,
    /// No new attack: crossfades from the note right before (another
    /// pitch, no rest between); on the guitar a hammer-on or a pull-off.
    Slur,
    /// A new attack of this kind.
    Onset(Onset),
}

/// Notes at once as one gesture: the guitar's strum, the harp's roll, the
/// keys of the piano, the harpsichord or the organ struck together. As loud
/// as one note, however many it has; let go together at its length, their
/// release following ([`Note::length`]). A chord of no pitches is silence of
/// its length; an accent or offsets on it are still checked against its (no) notes.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Chord {
    pub instrument: Instrument,
    pub hz: Vec<f64>,
    pub length: Micros,
    pub accent: Option<Accent>,
    pub direction: Direction,
    pub spread: Spread,
    pub seed: u64,
    /// The emphasis of each note ([`Note::emphasis`]), one per note in the
    /// order of `hz` as given; empty: 0 for every note. It changes a note's
    /// timbre, and neither its balance against the others, which is the
    /// accent's, nor when it starts.
    pub emphasis: Vec<f64>,
    /// How firmly the palm rests on all the strings struck, by default not
    /// at all. Any but [`PalmMute::OFF`] on an instrument without it ([`Capability::PalmMute`]),
    /// all but the guitar, is [`Error::Unsupported`].
    pub palm_mute: PalmMute,
    /// The written key of each of `hz`, as [`Note::key`], given by the
    /// planner; empty: none.
    pub(crate) keys: Vec<u8>,
}

impl Chord {
    /// Guitar (strummed), harp (rolled), or piano, harpsichord or organ
    /// (struck together); the length runs from the first note's start.
    /// `hz` in any order: the notes sound by pitch, equal pitches in their
    /// order in `hz` in a rising roll, in reverse in a falling one; the
    /// accent's index and the offsets of
    /// [`Spread::Offsets`] name notes by their place in `hz` and travel
    /// with their pitch.
    pub fn new(instrument: Instrument, hz: Vec<f64>, length: Micros) -> Chord {
        Chord {
            instrument,
            hz,
            length,
            accent: None,
            direction: Direction::Rising,
            spread: Spread::Natural,
            seed: 0,
            emphasis: Vec::new(),
            palm_mute: PalmMute::OFF,
            keys: Vec::new(),
        }
    }

    pub fn accent(self, accent: Accent) -> Chord {
        Chord {
            accent: Some(accent),
            ..self
        }
    }

    pub fn direction(self, direction: Direction) -> Chord {
        Chord { direction, ..self }
    }

    pub fn spread(self, spread: Spread) -> Chord {
        Chord { spread, ..self }
    }

    pub fn seed(self, seed: u64) -> Chord {
        Chord { seed, ..self }
    }

    /// One per note, or none, [`Chord::emphasis`].
    pub fn emphasis(self, emphasis: Vec<f64>) -> Chord {
        Chord { emphasis, ..self }
    }

    /// Struck with the palm on the strings, [`Chord::palm_mute`].
    pub fn palm_mute(self, palm_mute: PalmMute) -> Chord {
        Chord { palm_mute, ..self }
    }

    /// The offsets [`Spread::Natural`] plays for these notes, direction,
    /// emphases (one per note, or none, [`Chord::emphasis`]) and seed,
    /// exactly: one per note in the order of `hz` as given, each
    /// timed by its note's place in pitch order; a start for a caller's
    /// own [`Spread::Offsets`]. Emphases are refused as those of a chord
    /// are.
    pub fn natural_offsets(
        instrument: &Instrument,
        hz: &[f64],
        direction: Direction,
        emphasis: &[f64],
        seed: u64,
    ) -> Result<Vec<Micros>, Error> {
        if instrument.supports(Capability::Chord) {
            check_emphases(instrument, emphasis, hz.len())?;
        }
        match instrument {
            Instrument::Harp(_) => Ok(crate::instrument::harp::natural_offsets(
                hz, direction, seed,
            )),
            Instrument::Guitar(guitar) => {
                let mean = emphasis.iter().sum::<f64>() / emphasis.len().max(1) as f64;
                Ok(crate::instrument::guitar::natural_offsets(
                    guitar, hz, direction, mean, seed,
                ))
            }
            Instrument::Piano(_) | Instrument::Harpsichord(_) | Instrument::Organ(_) => {
                Ok(vec![Micros(0); hz.len()])
            }
            _ => Err(Error::Unsupported {
                instrument: instrument.kind(),
                what: Capability::Chord,
            }),
        }
    }
}

/// One hit, rendered whole: as long as the instrument's hit
/// ([`Hit::length_of`]), at hit loudness: −30 LUFS over the 400 ms from
/// its start, an accented hit louder by the instrument's accent, peak at
/// most 0.89 (−1 dBFS).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub instrument: Instrument,
    pub strength: Strength,
    pub seed: u64,
}

impl Hit {
    /// A plain hit of `instrument`, of seed 0.
    pub fn new(instrument: Instrument) -> Hit {
        Hit {
            instrument,
            strength: Strength::Plain,
            seed: 0,
        }
    }

    pub fn strength(self, strength: Strength) -> Hit {
        Hit { strength, ..self }
    }

    pub fn seed(self, seed: u64) -> Hit {
        Hit { seed, ..self }
    }

    /// When a hit of `instrument` is heard to start, whatever its strength
    /// and seed: at once, at 0; `Unsupported { .., Hit }` for an instrument
    /// without hits. As [`crate::Renderer::attack_point`] of a note.
    pub fn attack_point_of(instrument: &Instrument) -> Result<Micros, Error> {
        Hit::length_of(instrument).map(|_| Micros(0))
    }

    /// How long a hit of `instrument` is, whatever its strength and seed;
    /// `Unsupported { .., Hit }` for an instrument without hits.
    pub fn length_of(instrument: &Instrument) -> Result<Micros, Error> {
        match instrument {
            Instrument::Claves(_) => Ok(crate::instrument::claves::LENGTH),
            Instrument::Metronome(_) => Ok(crate::instrument::metronome::LENGTH),
            _ => Err(Error::Unsupported {
                instrument: instrument.kind(),
                what: Capability::Hit,
            }),
        }
    }
}

/// How hard a hit is struck.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Strength {
    #[default]
    Plain,
    /// Struck harder: louder and brighter (the claves), or higher (the
    /// metronome).
    Accented,
}

/// The places of `hz` from the lowest pitch to the highest, equal pitches
/// in their order in `hz`.
pub(crate) fn pitch_order(hz: &[f64]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..hz.len()).collect();
    order.sort_by(|&a, &b| hz[a].total_cmp(&hz[b]));
    order
}

/// One note of a chord brought out: `hz[index]` (its place in `hz` as
/// given), `boost_db` louder; every note equal in pitch to it gets the
/// boost too. `boost_db` is finite and at most 48 dB
/// ([`Error::InvalidBoost`] otherwise); any finite cut is allowed, down
/// to silencing the note.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Accent {
    pub index: usize,
    pub boost_db: f64,
}

/// The largest accent boost in dB: four times the largest Tontreffer
/// offers (its chord help boost, 2 to 12 dB).
pub(crate) const MAX_BOOST_DB: f64 = 48.0;

impl Accent {
    pub fn new(index: usize, boost_db: f64) -> Accent {
        Accent { index, boost_db }
    }
}

/// The order [`Spread::Natural`] sounds the notes in, by pitch, on guitar
/// and harp alike: `Rising` from the lowest note (the guitar's
/// down-stroke, the harp's usual roll), `Falling` from the highest (an
/// up-stroke; on the harp the rising roll's timing mirrored).
/// Under [`Spread::Offsets`] it has no effect.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Rising,
    Falling,
}

/// When each note of a chord starts.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Spread {
    /// The instrument's own timing for the direction. Every note must
    /// start before the chord's length, as with `Offsets`: a chord too
    /// short for its roll is [`Error::InvalidSpread`] at the first note,
    /// in the order of `hz`, that would start at or after it
    /// ([`Chord::natural_offsets`] gives the starts).
    Natural,
    /// Each note's start, one per note in the order of the chord's `hz`
    /// as given (offset i is `hz[i]`'s, as the accent's index); the
    /// smallest 0, none negative, each less than the chord's length.
    Offsets(Vec<Micros>),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instrument::{
        Claves, Guitar, Harp, Harpsichord, InstrumentKind, Metronome, PlainTone, Vowel,
    };

    #[test]
    fn sets_options() {
        let plain_tone = Instrument::PlainTone(PlainTone::default());
        assert_eq!(
            Note::new(plain_tone.clone(), 440.0, Micros(1)).seed(3).seed,
            3
        );
        assert_eq!(Run::new(plain_tone.clone(), vec![]).seed(4).seed, 4);
        assert_eq!(
            Step::joined(440.0, Micros(1), Join::Slur),
            Step::Note(StepNote {
                hz: 440.0,
                length: Micros(1),
                join: Join::Slur,
                phone: None,
                key: None
            })
        );
        assert_eq!(
            Step::sung(440.0, Micros(1), Join::Auto, Vowel::O),
            Step::Note(StepNote {
                hz: 440.0,
                length: Micros(1),
                join: Join::Auto,
                phone: Some(Phone::Vowel(Vowel::O)),
                key: None
            })
        );
        assert_eq!(Step::rest(Micros(2)), Step::Rest(Micros(2)));
        assert_eq!(Step::rest(Micros(2)).key(70), Step::Rest(Micros(2)));
        let spread = Spread::Offsets(vec![Micros(0), Micros(5)]);
        let chord = Chord::new(plain_tone, vec![220.0, 330.0], Micros(1))
            .accent(Accent::new(1, 3.0))
            .direction(Direction::Falling)
            .spread(spread.clone())
            .seed(5);
        assert_eq!(
            (chord.accent, chord.direction, chord.spread, chord.seed),
            (
                Some(Accent {
                    index: 1,
                    boost_db: 3.0
                }),
                Direction::Falling,
                spread,
                5
            )
        );
    }

    #[test]
    fn sets_a_hit_and_gives_its_length() {
        let claves = Instrument::Claves(Claves::default());
        let hit = Hit::new(claves.clone());
        assert_eq!((hit.strength, hit.seed), (Strength::Plain, 0));
        let hit = hit.strength(Strength::Accented).seed(9);
        assert_eq!((hit.strength, hit.seed), (Strength::Accented, 9));
        assert_eq!(Hit::length_of(&claves), Ok(Micros(250_000)));
        assert_eq!(
            Hit::length_of(&Instrument::Metronome(Metronome::default())),
            Ok(Micros(30_000))
        );
        assert_eq!(
            Hit::length_of(&Instrument::Harp(Harp::default())),
            Err(Error::Unsupported {
                instrument: InstrumentKind::Harp,
                what: Capability::Hit
            })
        );
    }

    #[test]
    fn rolls_the_harp_naturally() {
        let harp = Instrument::Harp(Harp::default());
        let hz = [
            110.0, 220.0, 330.0, 440.0, 550.0, 660.0, 770.0, 880.0, 990.0,
        ];
        let ms = |ms: &[i64]| ms.iter().map(|&m| Micros(m * 1000)).collect::<Vec<_>>();
        let rising = ms(&[0, 39, 67, 110, 138, 178, 206, 247, 280]);
        let offsets =
            |hz: &[f64], direction| Chord::natural_offsets(&harp, hz, direction, &[], 0).unwrap();
        assert_eq!(offsets(&hz, Direction::Rising), rising);
        let falling: Vec<Micros> = rising.iter().rev().copied().collect();
        assert_eq!(offsets(&hz, Direction::Falling), falling);
        assert_eq!(offsets(&hz[..3], Direction::Falling), ms(&[67, 39, 0]));
        assert_eq!(offsets(&hz[..1], Direction::Rising), ms(&[0]));
        assert_eq!(offsets(&hz[..1], Direction::Falling), ms(&[0]));
        assert_eq!(
            offsets(&[330.0, 110.0, 220.0], Direction::Rising),
            ms(&[67, 0, 39])
        );
        assert_eq!(
            offsets(&[220.0, 110.0, 220.0], Direction::Falling),
            ms(&[39, 67, 0])
        );
        assert_eq!(
            Chord::natural_offsets(&harp, &[], Direction::Rising, &[], 0),
            Ok(vec![])
        );
        assert_eq!(
            Chord::natural_offsets(
                &Instrument::PlainTone(PlainTone::default()),
                &hz,
                Direction::Rising,
                &[],
                0
            ),
            Err(Error::Unsupported {
                instrument: InstrumentKind::PlainTone,
                what: Capability::Chord
            })
        );
    }

    #[test]
    fn refuses_offsets_for_emphases_no_chord_takes() {
        let offsets = |instrument: Instrument, emphasis: &[f64]| {
            let hz = [110.0, 220.0];
            Chord::natural_offsets(&instrument, &hz, Direction::Rising, emphasis, 0)
        };
        let guitar = || Instrument::Guitar(Guitar::default());
        assert!(offsets(guitar(), &[1.0, -1.0]).is_ok());
        for (emphasis, at) in [
            (&[0.5][..], None),
            (&[0.0, f64::NAN], Some(1)),
            (&[1.5, 0.0], Some(0)),
        ] {
            let error = Err(Error::InvalidEmphasis { at });
            assert_eq!(offsets(guitar(), emphasis), error);
        }
        assert_eq!(
            offsets(Instrument::Harpsichord(Harpsichord::default()), &[0.5, 0.0]),
            Err(Error::Unsupported {
                instrument: InstrumentKind::Harpsichord,
                what: Capability::Emphasis
            })
        );
    }
}
