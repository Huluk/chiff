//! The clips a plan needs (rendered level-1 sounds), and their ids.

use core::fmt::Write;

use crate::chord::let_go_samples;
use crate::error::Error;
use crate::instrument::cello::pizzicato;
use crate::instrument::{
    CelloTechnique, ClarinetKind, ClarinetSound, FluteKind, FluteSound, GuitarAttack, GuitarKind,
    HarpKind, HarpsichordRegistration, Instrument, InstrumentKind, Organ, PalmMute, PianoKind,
    PianoPedal, Swell, revision,
};
use crate::instrument::{cello, flute, guitar, harp, harpsichord, piano, voice};
use crate::plan::legato::{Legato, LegatoKind, Step};
use crate::renderer::{Renderer, Samples};
use crate::sound::{Chord, Direction, Hit, Join, Note, Onset, Sound, Spread, Strength};
use crate::synth::render_rate;
use crate::time::{Micros, sample_from, samples_for};

/// A clip is a rendered sound (not clipping, the distortion): one level-1
/// sound a plan needs, rendered whole at its level-1 loudness, as long as
/// the plan's longest use of it needs: its placements cut and fade it
/// where each note ends.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    id: ClipId,
    content: Content,
    part: Part,
    sample_rate: u32,
    samples: usize,
}

/// What a clip renders.
#[derive(Debug, Clone, PartialEq)]
enum Content {
    Sound(Sound),
    Legato(Legato),
}

/// What a clip holds of its sound.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    Whole,
    /// The start alone of a tongued note.
    Start,
    /// What sounds of a chord let go after so many samples.
    LetGo(usize),
    /// Some strings of a guitar's strum, a bit each, the lowest string's the
    /// lowest: held, or what sounds of them let go after so many samples.
    Strings(u8, Option<usize>),
}

impl Clip {
    /// `sound` at `sample_rate`, its length the one to render.
    pub(crate) fn new(sound: Sound, sample_rate: u32) -> Clip {
        Clip::of(sound, Part::Whole, sample_rate)
    }

    /// `legato` at `sample_rate`.
    pub(crate) fn legato(legato: Legato, sample_rate: u32) -> Clip {
        Clip {
            id: ClipId::of_legato(&legato, sample_rate),
            samples: legato_samples(&legato, sample_rate),
            content: Content::Legato(legato),
            part: Part::Whole,
            sample_rate,
        }
    }

    /// The start alone of `note`, a tongued note of the flute or the
    /// clarinet, rendered for its length with no release, to go on as the
    /// note of its own attack.
    pub(crate) fn start(note: Note, sample_rate: u32) -> Clip {
        Clip::of(Sound::Note(note), Part::Start, sample_rate)
    }

    /// Those `strings` of `chord`, a guitar's, a bit each, the lowest string's
    /// the lowest, as they sound in it: at the start of the chord, and as loud.
    pub(crate) fn strings(chord: Chord, strings: u8, sample_rate: u32) -> Clip {
        Clip::of(
            Sound::Chord(chord),
            Part::Strings(strings, None),
            sample_rate,
        )
    }

    /// The release of this clip of a chord, let go after `held` samples, as loud
    /// as the chord rendered for its length.
    pub(crate) fn let_go(&self, held: usize) -> Clip {
        let part = match self.part {
            Part::Strings(strings, _) => Part::Strings(strings, Some(held)),
            _ => Part::LetGo(held),
        };
        let sound = self.sound().expect("a chord");
        Clip::of(sound.clone(), part, self.sample_rate)
    }

    /// The Hz of the notes of `chord`, its sound, that it holds.
    pub(crate) fn hz_of(&self, chord: &Chord) -> Vec<f64> {
        match (self.part, &chord.instrument) {
            (Part::Strings(strings, _), Instrument::Guitar(guitar)) => {
                let on = guitar::strings_at(guitar, &chord.hz);
                let held = chord.hz.iter().zip(on);
                held.filter(|&(_, on)| strings & (1 << on) != 0)
                    .map(|(&hz, _)| hz)
                    .collect()
            }
            _ => chord.hz.clone(),
        }
    }

    fn of(sound: Sound, part: Part, sample_rate: u32) -> Clip {
        let samples = match (&sound, part) {
            (Sound::Note(note), Part::Start) => {
                samples_for(note.length, sample_rate).max(0) as usize
            }
            (Sound::Chord(chord), Part::LetGo(_) | Part::Strings(_, Some(_))) => {
                let_go_samples(chord, sample_rate)
            }
            (sound, _) => rendered_samples(sound, sample_rate),
        };
        Clip {
            id: ClipId::of(&sound, part, sample_rate),
            content: Content::Sound(sound),
            part,
            sample_rate,
            samples,
        }
    }

    /// What its samples depend on, its length aside but on the voice and the cello.
    pub fn id(&self) -> &ClipId {
        &self.id
    }

    /// How many samples it renders to.
    pub fn samples(&self) -> usize {
        self.samples
    }

    /// The rate it renders at: its plan's.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// The sound it renders; none where it is a [`Legato`].
    pub(crate) fn sound(&self) -> Option<&Sound> {
        match &self.content {
            Content::Sound(sound) => Some(sound),
            Content::Legato(_) => None,
        }
    }

    pub(crate) fn as_legato(&self) -> Option<&Legato> {
        match &self.content {
            Content::Sound(_) => None,
            Content::Legato(legato) => Some(legato),
        }
    }

    /// The palm on the strings.
    pub(crate) fn palm_mute(&self) -> PalmMute {
        match &self.content {
            Content::Sound(sound) => sound.palm_mute(),
            Content::Legato(legato) => match legato.kind {
                LegatoKind::Slurred { palm, .. } => palm,
                _ => PalmMute::OFF,
            },
        }
    }

    /// The piano's pedal, up on the other instruments.
    pub(crate) fn pedal(&self) -> PianoPedal {
        self.sound().map_or(PianoPedal::UP, Sound::pedal)
    }

    /// Whether a longer render of its id starts as it, up to its coda
    /// (`doc/dev/planner.md`, "Longer renders of an id").
    pub(crate) fn starts_alike(&self) -> bool {
        let kind = match self.sound() {
            Some(Sound::Note(note)) if note.hz >= 65.0 => note.instrument.kind(),
            Some(Sound::Chord(chord)) if chord.spread == Spread::Natural => chord.instrument.kind(),
            _ => return false,
        };
        matches!(self.part, Part::Whole | Part::Strings(_, None))
            && matches!(
                kind,
                InstrumentKind::Piano
                    | InstrumentKind::Harpsichord
                    | InstrumentKind::Harp
                    | InstrumentKind::Guitar
                    | InstrumentKind::PluckedCello
                    | InstrumentKind::Flute
            )
    }

    /// This clip at least `length` long, rendered for that.
    pub(crate) fn lengthened(self, length: Micros) -> Clip {
        let sound = match self.content {
            Content::Sound(sound) => sound,
            // As long as its id says.
            Content::Legato(_) => return self,
        };
        let sound = match sound {
            Sound::Note(note) if note.length < length => {
                Sound::Note(crate::Note { length, ..note })
            }
            Sound::Chord(chord) if chord.length < length => Sound::Chord(Chord { length, ..chord }),
            // A release and a hit are as long as their instrument's.
            sound => sound,
        };
        Clip::of(sound, self.part, self.sample_rate)
    }
}

/// What a clip's samples depend on, and nothing else, but its length
/// (on the voice and the cello, whose every sample depends on its length,
/// its length too; for a release, how long its note was held) and, on the organ, its
/// data: for the same data given to one
/// session, equal ids give equal samples, bit for bit, within one chiff
/// build and target, up to where the shorter of two clips of an id fades
/// out (see [`crate::Session`]). In ASCII, of letters, digits, `-` and `_`, two
/// ids never alike. The id of a chord or a voice's line grows with its
/// notes, a voice's with what sets its singer apart, and may be longer
/// than the 255 bytes many file systems take for a file's name: a caller
/// naming files by ids shortens long ones, by a hash, say. An organ's id
/// does not hold the organ data its session was given
/// ([`crate::Session::with_data`]): clips of one id rendered with other
/// data differ.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClipId(String);

impl ClipId {
    /// The id as text.
    #[cfg(any(test, feature = "testing"))]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The mark of the id's format, raised when it changes.
const ID_FORMAT: &str = "k1";

impl ClipId {
    /// The id of `sound` at `sample_rate`: the format, the instrument and its
    /// options, its revision, the rate, the kind of sound, the Hz's bits,
    /// how long a note let go was held, a note's tongued onset (none at a
    /// fraction of 1, as `Natural`) and whether it is the start alone, an organ note's key (clamped to the
    /// compass, as the organ reads it), a chord's accent,
    /// direction and spread, the emphasis of a note or of each of a chord's
    /// where any is not 0, which of its strings alone,
    /// on the organ its keys, let go how many samples it was held, a hit's strength, the palm
    /// on the strings where there is one, the swell box where not open, and the seed where the model uses it; fields
    /// apart by `-`, which no field holds.
    fn of(sound: &Sound, part: Part, sample_rate: u32) -> ClipId {
        let instrument = sound.instrument();
        let mut id = begun(instrument, sound.pedal(), sample_rate);
        let seed = match sound {
            Sound::Note(note) => {
                let _ = write!(id, "-n-{:016x}", note.hz.to_bits());
                if let Onset::Tongued { attack_fraction } = note.onset
                    && attack_fraction != 1.0
                {
                    let _ = write!(id, "-t{:016x}", attack_fraction.to_bits());
                }
                emphasis(&mut id, &[note.emphasis]);
                if part == Part::Start {
                    id.push_str("-start");
                }
                if instrument.kind() == InstrumentKind::Organ
                    && let Some(key) = note.key
                {
                    let (low, high) = (*Organ::COMPASS.start(), *Organ::COMPASS.end());
                    let _ = write!(id, "-k{}", key.clamp(low, high));
                }
                if matches!(
                    instrument.kind(),
                    InstrumentKind::Voice | InstrumentKind::Cello
                ) {
                    let _ = write!(id, "-l{}", note.length.0);
                }
                note.seed
            }
            Sound::Release(note) => {
                let _ = write!(id, "-rel-{:016x}-l{}", note.hz.to_bits(), note.length.0);
                emphasis(&mut id, &[note.emphasis]);
                note.seed
            }
            Sound::Chord(chord) => {
                match part {
                    Part::LetGo(held) | Part::Strings(_, Some(held)) => {
                        let _ = write!(id, "-crel{held}-");
                    }
                    _ => id.push_str("-c-"),
                }
                bits(&mut id, chord.hz.iter().map(|hz| hz.to_bits()));
                match &chord.accent {
                    Some(accent) => {
                        let _ = write!(id, "-a{}_{:016x}", accent.index, accent.boost_db.to_bits());
                    }
                    None => id.push_str("-a"),
                }
                id.push_str(match chord.direction {
                    Direction::Rising => "-up",
                    Direction::Falling => "-down",
                });
                match &chord.spread {
                    Spread::Natural => id.push_str("-nat"),
                    Spread::Offsets(offsets) => {
                        id.push_str("-o");
                        for (i, offset) in offsets.iter().enumerate() {
                            let _ = write!(id, "{}{}", if i == 0 { "" } else { "_" }, offset.0);
                        }
                    }
                }
                emphasis(&mut id, &chord.emphasis);
                if let Part::Strings(strings, _) = part {
                    let _ = write!(id, "-only{strings:02x}");
                }
                if instrument.kind() == InstrumentKind::Organ {
                    let (low, high) = (*Organ::COMPASS.start(), *Organ::COMPASS.end());
                    for (i, key) in chord.keys.iter().enumerate() {
                        let mark = if i == 0 { "-k" } else { "_" };
                        let _ = write!(id, "{mark}{}", (*key).clamp(low, high));
                    }
                }
                chord.seed
            }
            Sound::Hit(hit) => {
                id.push_str(match hit.strength {
                    Strength::Plain => "-hit",
                    Strength::Accented => "-hit-acc",
                });
                hit.seed
            }
        };
        write_palm(&mut id, sound.palm_mute());
        // An open swell box leaves the ids they had before there was one.
        if sound.swell() != Swell::OPEN {
            let _ = write!(id, "-swell{}", sound.swell().open());
        }
        if uses_seed(instrument.kind()) {
            let _ = write!(id, "-s{seed}");
        }
        ClipId(id)
    }

    /// The id of `legato` at `sample_rate`: as of a sound, then its notes, how the
    /// bow or the string takes each, and what its kind adds.
    fn of_legato(legato: &Legato, sample_rate: u32) -> ClipId {
        let mut id = begun(&legato.instrument, PianoPedal::UP, sample_rate);
        id.push_str("-line");
        for step in &legato.steps {
            let note = match step {
                Step::Note(note) => note,
                Step::Rest(length) => {
                    let _ = write!(id, "-rest{}", length.0);
                    continue;
                }
            };
            let _ = write!(id, "-{:016x}_{}", note.hz.to_bits(), note.length.0);
            // Of a voice's line they are in how it is parted.
            if let LegatoKind::Bowed(_) = legato.kind {
                match note.join {
                    Join::Auto => {}
                    Join::Slur => id.push_str("_slur"),
                    Join::Onset(Onset::Natural) => id.push_str("_t"),
                    Join::Onset(Onset::Tongued { attack_fraction }) => {
                        let _ = write!(id, "_t{:016x}", attack_fraction.to_bits());
                    }
                }
            }
            if let Some(phone) = note.phone {
                let _ = write!(id, "_{}", voice::phone_id(phone));
            }
        }
        match &legato.kind {
            LegatoKind::Sung { release } if *release != voice::GLIDE => {
                let _ = write!(id, "_r{}", release.0);
            }
            LegatoKind::Sung { .. } => {}
            LegatoKind::Bowed(passage) => passage.write_id(&mut id),
            LegatoKind::Slurred { emphases, palm } => {
                emphasis(&mut id, emphases);
                write_palm(&mut id, *palm);
            }
        }
        let _ = write!(id, "-s{}", legato.seed);
        ClipId(id)
    }
}

/// Unmuted sounds keep the ids they had before there was a palm.
fn write_palm(id: &mut String, palm: PalmMute) {
    match palm.firmness() {
        0 => {}
        firmness => {
            let _ = write!(id, "-palm{firmness}");
        }
    }
}

/// The start of an id: the format, the instrument and its options, a piano's with
/// its pedal, its revision and the rate.
fn begun(instrument: &Instrument, pedal: PianoPedal, sample_rate: u32) -> String {
    format!(
        "{ID_FORMAT}-{}-r{}-{sample_rate}",
        name(instrument, pedal),
        revision(instrument.kind())
    )
}

/// The field of `emphases`, none where all are 0, so that sounds without
/// emphasis keep the ids they had before there was one.
fn emphasis(id: &mut String, emphases: &[f64]) {
    if emphases.iter().any(|&e| e != 0.0) {
        id.push_str("-e");
        // 0 and −0 are one emphasis.
        bits(id, emphases.iter().map(|e| (e + 0.0).to_bits()));
    }
}

fn bits(id: &mut String, bits: impl Iterator<Item = u64>) {
    for (i, bits) in bits.enumerate() {
        let _ = write!(id, "{}{bits:016x}", if i == 0 { "" } else { "_" });
    }
}

/// The instrument and its options as an id's field, a piano's with its `pedal`.
fn name(instrument: &Instrument, pedal: PianoPedal) -> String {
    match instrument {
        Instrument::PlainTone(_) => "plain_tone".into(),
        Instrument::Piano(piano) => format!(
            "piano{}{}{}{}",
            match piano.kind {
                PianoKind::Grand => "",
                PianoKind::Upright => "_upright",
            },
            if pedal.is_down() || pedal.is_between() {
                "_pedal"
            } else {
                ""
            },
            if pedal.is_between() {
                pedal.depth().to_string()
            } else {
                String::new()
            },
            // Only the strings that ring along with the pedal down are tuned
            // apart from the note.
            match &piano.strung {
                Some(strung) if pedal.is_down() || pedal.is_between() => {
                    format!("_strung{:016x}", strung.mark())
                }
                _ => String::new(),
            }
        ),
        Instrument::Harp(harp) => match harp.kind {
            HarpKind::Concert => "harp",
            HarpKind::Folk => "harp_folk",
        }
        .into(),
        Instrument::Harpsichord(harpsichord) => {
            if harpsichord.registration == HarpsichordRegistration::default() {
                "harpsichord".into()
            } else {
                format!("harpsichord_{:02x}", harpsichord.registration.bits())
            }
        }
        Instrument::Guitar(guitar) => format!(
            "guitar_{}{}{}",
            match guitar.kind {
                GuitarKind::ArchTop => "arch_top",
                GuitarKind::FlatTop => "flat_top",
                GuitarKind::Classical => "classical",
            },
            match guitar.attack {
                None => "",
                Some(GuitarAttack::Pick) => "_pick",
                Some(GuitarAttack::Finger) => "_finger",
            },
            strung(guitar.strung)
        ),
        Instrument::Flute(flute) => format!(
            "flute_{}_v{:016x}",
            match flute.sound {
                FluteSound::Blend => "blend",
                FluteSound::Only(FluteKind::Bass) => "bass",
                FluteSound::Only(FluteKind::Alto) => "alto",
                FluteSound::Only(FluteKind::Concert) => "concert",
                FluteSound::Only(FluteKind::Piccolo) => "piccolo",
            },
            flute.vibrato.to_bits()
        ),
        Instrument::Clarinet(clarinet) => match clarinet.sound {
            ClarinetSound::Blend => "clarinet",
            ClarinetSound::Only(ClarinetKind::Bass) => "clarinet_bass",
            ClarinetSound::Only(ClarinetKind::BFlat) => "clarinet_b_flat",
        }
        .into(),
        Instrument::Cello(cello) => format!(
            "cello_{}{:016x}{}",
            match cello.technique {
                CelloTechnique::Bowed => "",
                CelloTechnique::Pizzicato => "pizz_",
            },
            cello.vibrato.to_bits(),
            strung(cello.strung)
        ),
        Instrument::Organ(organ) => {
            format!("organ_{:02x}", organ.registration.bits())
        }
        Instrument::Voice(voice) => voice::id_of(voice),
        Instrument::Claves(_) => "claves".into(),
        Instrument::Metronome(_) => "metronome".into(),
    }
}

/// The tuning of the open strings in an id: none at A4 = 440 Hz.
fn strung(semitones: f64) -> String {
    if semitones == 0.0 {
        String::new()
    } else {
        format!("_strung{:016x}", semitones.to_bits())
    }
}

/// Whether the model's sound depends on the seed.
pub(crate) fn uses_seed(kind: InstrumentKind) -> bool {
    !matches!(kind, InstrumentKind::PlainTone | InstrumentKind::Metronome)
}

/// How many samples `sound` renders to at `sample_rate`: the struck and
/// plucked strings rendered at half an even rate from 32 kHz have twice
/// the samples of their length there; the flute's breath sounds past it.
fn rendered_samples(sound: &Sound, sample_rate: u32) -> usize {
    let (kind, length) = match sound {
        Sound::Note(Note {
            instrument: Instrument::Voice(voice),
            length,
            seed,
            ..
        }) => return voice::note_samples(voice, *length, *seed as i64, sample_rate),
        Sound::Note(note) => (note.instrument.kind(), note.length),
        Sound::Chord(chord) => (chord.instrument.kind(), chord.length),
        Sound::Release(note) => {
            let length = match note.instrument {
                Instrument::Guitar(_) => guitar::RELEASE,
                Instrument::Harp(_) => harp::RELEASE,
                Instrument::Cello(_) => pizzicato::RELEASE,
                Instrument::Piano(_) => piano::release_length(note.hz, note.pedal),
                _ => harpsichord::release::length(note.hz),
            };
            return samples_for(length, sample_rate).max(0) as usize;
        }
        Sound::Hit(hit) => (
            hit.instrument.kind(),
            Hit::length_of(&hit.instrument).unwrap_or(Micros(0)),
        ),
    };
    held_samples(kind, length, sample_rate)
}

/// How many samples a note or a chord of `kind` held `length` renders to at
/// `sample_rate`.
pub(crate) fn held_samples(kind: InstrumentKind, length: Micros, sample_rate: u32) -> usize {
    let samples = match kind {
        InstrumentKind::Piano
        | InstrumentKind::Harp
        | InstrumentKind::Harpsichord
        | InstrumentKind::Guitar
        | InstrumentKind::PluckedCello => {
            let rate = render_rate(sample_rate);
            samples_for(length, rate) * i64::from(sample_rate / rate)
        }
        InstrumentKind::Flute => {
            samples_for(length, sample_rate) + samples_for(flute::TAIL, sample_rate)
        }
        _ => samples_for(length, sample_rate),
    };
    samples.max(0) as usize
}

/// How many samples `legato` renders to at `sample_rate`.
fn legato_samples(legato: &Legato, sample_rate: u32) -> usize {
    match (&legato.instrument, &legato.kind) {
        (Instrument::Cello(cello), LegatoKind::Bowed(passage)) => {
            cello::passage::extent(cello, legato, passage, sample_rate).1
        }
        (Instrument::Voice(voice), LegatoKind::Sung { .. }) => {
            let ahead = voice::attack_point(voice, legato.seed as i64);
            let lead_in = -sample_from(Micros(-ahead.0), sample_rate);
            let length = lead_in + samples_for(legato.length(), sample_rate);
            length.max(0) as usize + voice::tail(voice, sample_rate)
        }
        (Instrument::Guitar(_), LegatoKind::Slurred { .. }) => {
            let length = Micros(legato.length().0 + guitar::RELEASE.0);
            samples_for(length, sample_rate).max(0) as usize
        }
        _ => unreachable!("{:?} has its own kind", legato.instrument.kind()),
    }
}

/// What the level of `sound` depends on: a note of at least
/// [`crate::plan::MIN_CLIP`], the release of one, or a chord. A note and its
/// release have the same.
pub(crate) fn level_key(sound: &Sound, sample_rate: u32) -> String {
    match sound {
        Sound::Release(note) => ClipId::of(&Sound::Note(note.clone()), Part::Whole, sample_rate).0,
        Sound::Chord(chord) => {
            let id = ClipId::of(sound, Part::Whole, sample_rate).0;
            format!("{id}-l{}", chord.length.0)
        }
        _ => ClipId::of(sound, Part::Whole, sample_rate).0,
    }
}

impl Renderer {
    /// `clip` rendered, `clip.samples()` long, held for all of them (none
    /// of a release): its placements let it go;
    /// [`Error::InvalidSampleRate`] (of this renderer) if its rate is not the
    /// plan's.
    pub(crate) fn render_clip(&mut self, clip: &Clip) -> Result<Samples, Error> {
        if clip.sample_rate != self.sample_rate() {
            return Err(Error::InvalidSampleRate(self.sample_rate()));
        }
        let sound = match &clip.content {
            Content::Sound(sound) => sound,
            Content::Legato(legato) => {
                let mut samples = Vec::new();
                let lead_in = self.render_legato(legato, &mut samples);
                return Ok(Samples {
                    sample_rate: clip.sample_rate,
                    held: samples.len(),
                    lead_in,
                    samples,
                });
            }
        };
        match (sound, clip.part) {
            (Sound::Note(note), Part::Start) => self.render_start(note),
            (Sound::Chord(chord), Part::LetGo(held)) => Ok(Samples {
                sample_rate: clip.sample_rate,
                samples: self.render_keys_let_go(chord, held)?,
                held: 0,
                lead_in: 0,
            }),
            (Sound::Chord(chord), Part::Strings(strings, let_go)) => {
                let samples = self.render_strings(chord, strings, let_go)?;
                Ok(Samples {
                    sample_rate: clip.sample_rate,
                    held: match let_go {
                        Some(_) => 0,
                        None => samples.len(),
                    },
                    lead_in: 0,
                    samples,
                })
            }
            (sound, _) => {
                let mut samples = Vec::new();
                self.render_clip_into(sound, &mut samples)?;
                Ok(Samples {
                    sample_rate: clip.sample_rate,
                    held: match sound {
                        Sound::Release(_) => 0,
                        _ => samples.len(),
                    },
                    lead_in: 0,
                    samples,
                })
            }
        }
    }
}
