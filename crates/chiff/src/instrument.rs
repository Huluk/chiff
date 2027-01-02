use core::ops::RangeInclusive;

use crate::math::note_of;
use crate::pitch::{A4_KEY, Key, KeyTuning};
use crate::time::Micros;

pub use guitar::PalmMute;
pub use harpsichord::{Harpsichord, HarpsichordRegistration, HarpsichordStop};
pub use organ::{Credit, Organ, OrganStop, OrganStops, OrganTouch, Registration, Swell};
pub use voice::{Phone, Singer, Voice, VoiceBlend, VoiceType, Vowel, VowelFormants, VowelSet};

pub(crate) mod cello;
pub(crate) mod clarinet;
pub(crate) mod claves;
pub(crate) mod flute;
pub(crate) mod guitar;
pub(crate) mod harp;
pub(crate) mod harpsichord;
pub(crate) mod metronome;
pub(crate) mod organ;
pub(crate) mod piano;
pub(crate) mod plain_tone;
pub(crate) mod voice;

/// What plays a sound, with its options.
///
/// Each pitched instrument renders pitches up to its own limit, listed in
/// `doc/instruments/README.md`; a pitch beyond it is
/// [`crate::Error::InvalidPitch`]. The percussion (claves, metronome)
/// plays hits, without a pitch.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum Instrument {
    /// A plain tone: six harmonics falling as 1/n.
    PlainTone(PlainTone),
    Piano(Piano),
    Harp(Harp),
    Harpsichord(Harpsichord),
    Guitar(Guitar),
    Flute(Flute),
    Clarinet(Clarinet),
    /// The cello, bowed or plucked; new, its sound may still change.
    Cello(Cello),
    /// The organ, from the stops of a data package.
    Organ(Organ),
    /// Two hardwood sticks struck together.
    Claves(Claves),
    /// A metronome's click.
    Metronome(Metronome),
    /// A singing voice; unstable, see [`Voice`].
    Voice(Voice),
}

/// An [`Instrument`] without its options; but the cello plucked is a kind of its own.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InstrumentKind {
    PlainTone,
    Piano,
    Harp,
    Harpsichord,
    Guitar,
    Flute,
    Clarinet,
    /// The cello bowed.
    Cello,
    Organ,
    Claves,
    Metronome,
    Voice,
    /// The cello plucked, [`CelloTechnique::Pizzicato`]: it ends its notes and plays
    /// chords as strings do, and its sound changes apart from the bowed one's.
    PluckedCello,
}

/// What a sound may ask of an instrument: a note, a way of playing
/// notes, or a hit.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
    /// A single note, [`crate::Sound::Note`]. The percussion plays none.
    Note,
    /// Notes at once as one gesture, [`crate::Sound::Chord`].
    Chord,
    /// A tongued onset, [`crate::Onset::Tongued`].
    Tongued,
    /// A note of a track joined to the one before without an attack,
    /// [`crate::Join::Slur`].
    Slur,
    /// A hit of a percussion instrument, [`crate::Sound::Hit`], or a
    /// track of them, `Style::Hits`.
    Hit,
    /// A phone of its own on a note of a track, [`crate::TrackNote::phone`].
    /// The voice supports it, but refuses a hum ([`crate::Phone::Hum`])
    /// there for now, and a vowel there while it hums, as
    /// [`crate::Error::Unsupported`] with this capability.
    Phone,
    /// A track of notes one after another, `Style::Melody`.
    Melody,
    /// A track of notes grouped into chords under a lead,
    /// `Style::Harmony`.
    Harmony,
    /// A track of chords as strokes, `Style::Strums`.
    Strums,
    /// The release of a note let go, [`crate::Sound::Release`], which every
    /// instrument that holds a note has; the percussion does not.
    Release,
    /// Notes played stronger or gentler in timbre, [`crate::Note::emphasis`],
    /// and each note of a chord, [`crate::Chord::emphasis`]. The piano, the
    /// guitar, the harp, the flute, the clarinet and the plucked cello have it.
    Emphasis,
    /// A palm resting on the strings, [`crate::Note::palm_mute`], also of a
    /// chord and in a track. The guitar has it.
    PalmMute,
    /// A swell box that closes, [`crate::Note::swell`], also of a chord and in a
    /// track. The organ has it.
    Swell,
    /// A sustaining pedal, [`crate::Note::pedal`], also of a chord. The piano has
    /// it. A track's ([`crate::Track::pedal`]) is taken by every instrument.
    Pedal,
    /// Played live, each note as long as its key happens to be down
    /// ([`crate::Live`]). The bowed cello and the voice start a note otherwise when
    /// it is held longer, and the percussion holds none.
    Live,
}

/// The plain tone. No options yet.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlainTone {}

/// The piano, by default a grand, or an upright. A note is held for its
/// length, the key down; then its damper falls, the string gone within 300 ms,
/// in the bass 400 ms (keys above D♯6 have none and ring on, fading out over
/// 2 s).
/// The seed varies the knock of its action.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Piano {
    pub kind: PianoKind,
    /// How its strings are tuned, given by the planner; none: in equal
    /// temperament at A4 = 440 Hz.
    pub(crate) strung: Option<KeyTuning>,
}

impl Piano {
    pub fn kind(self, kind: PianoKind) -> Piano {
        Piano { kind, ..self }
    }
}

/// The piano's build.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum PianoKind {
    #[default]
    Grand,
    /// Shorter strings, those of the bass stiffer: less depth and a duller
    /// bass and middle, its overtones gone sooner, and a wooden case that rings
    /// along with every strike.
    Upright,
}

/// How far down the piano's sustaining pedal is, from 0 %, up, the default, to 100 %,
/// down.
///
/// Halfway the dampers only brush the strings: once its key is up, a note goes on,
/// softer, low notes for longer than high ones. At up to a quarter the pedal sounds
/// as up, and from three quarters on as down.
///
/// ```
/// use chiff::{Instrument, Micros, Note, Piano, PianoPedal};
///
/// let piano = Instrument::Piano(Piano::default());
/// let note = Note::new(piano, 261.63, Micros::from_millis(900));
/// assert_eq!(note.pedal, PianoPedal::UP);
/// let ringing = note.pedal(PianoPedal::percent(50));
/// assert_eq!(ringing.pedal.depth(), 50);
/// ```
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct PianoPedal {
    depth: u8,
}

impl PianoPedal {
    /// Up, the default: the other strings stay damped.
    pub const UP: PianoPedal = PianoPedal::percent(0);
    /// All the way down, all dampers raised: the other strings ring along softly,
    /// and the low partials of a note last longer.
    pub const DOWN: PianoPedal = PianoPedal::percent(100);

    /// `depth` per cent, 0 to 100; more counts as 100.
    pub const fn percent(depth: u8) -> PianoPedal {
        PianoPedal {
            depth: if depth > 100 { 100 } else { depth },
        }
    }

    /// How far down it is, 0 to 100.
    pub const fn depth(self) -> u8 {
        self.depth
    }

    /// Whether the dampers are clear of the strings: measured at three quarters,
    /// where a grand sounds as with its pedal all the way down.
    pub(crate) const fn is_down(self) -> bool {
        self.depth >= 75
    }

    /// Whether the dampers brush the strings. That they damp fully up to a quarter
    /// is a guess.
    pub(crate) const fn is_between(self) -> bool {
        self.depth > 25 && !self.is_down()
    }
}

impl core::fmt::Debug for PianoPedal {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "PianoPedal::percent({})", self.depth)
    }
}

/// The harp, by default a concert harp, or a folk harp. Its rolls can be
/// long, about 35 ms a string: the last of n starts (n − 1) × 35 ms after
/// the first, give or take 5 ms (280 ms for 9 notes); leave room for the
/// roll in the chord's length.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Harp {
    pub kind: HarpKind,
}

impl Harp {
    pub fn kind(self, kind: HarpKind) -> Harp {
        Harp { kind }
    }
}

/// The harp's build.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum HarpKind {
    #[default]
    Concert,
    /// A small harp, with strings of its own and less depth in the bass.
    Folk,
}

/// The clarinet, its breath heard with it: by default a B♭ clarinet, a
/// bass clarinet below D3; or the bass or the B♭ clarinet alone. A note is
/// blown for its length, its tone and breath fading out over 60 ms after; so
/// is a note of a melody before a rest and its last. The others fade out over
/// 50 ms up to where the next begins, or, before a slurred note, over the slur's
/// crossfade, which ends after that note starts: 20 ms below A4 and 50 ms
/// from A4, on the bass clarinet alone from A3.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Clarinet {
    /// Which kinds play the notes: by default [`ClarinetSound::Blend`],
    /// the B♭ clarinet and below D3 the bass clarinet;
    /// [`ClarinetSound::Only`] plays every note by one kind, whatever its
    /// pitch. [`ClarinetKind::range`] gives each kind's range as fitted.
    pub sound: ClarinetSound,
}

impl Clarinet {
    /// The notes played as `sound` says: [`ClarinetSound::Blend`], the
    /// default, by the B♭ clarinet and below D3 the bass clarinet;
    /// `ClarinetSound::Only(kind)` plays every note by `kind` alone, also
    /// outside its range as fitted ([`ClarinetKind::range`]).
    pub fn sound(self, sound: ClarinetSound) -> Clarinet {
        Clarinet { sound }
    }
}

/// The cello, by default bowed. A note is bowed for its length and rings on for 600 ms
/// once the bow has left; so is a note of a melody before a rest and its last. A
/// note of a melody slurred to the one before stays on its bow; any other turns
/// the bow. In a harmony it plays two notes at once, on two of its four strings.
/// Plucked ([`CelloTechnique::Pizzicato`]), a note dies away by itself and is
/// stopped at its end.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Cello {
    /// How deep it vibrates, as a share of a cellist's usual vibrato, from 0
    /// (straight) to 1 (the default); see [`Cello::vibrato`].
    pub vibrato: f64,
    /// How its strings are played, by default with the bow.
    pub technique: CelloTechnique,
    /// How far its open strings are tuned above those at A4 = 440 Hz, in
    /// semitones, given by the planner.
    pub(crate) strung: f64,
}

impl Default for Cello {
    fn default() -> Cello {
        Cello {
            vibrato: 1.0,
            technique: CelloTechnique::default(),
            strung: 0.0,
        }
    }
}

impl Cello {
    /// The notes played with `share` of the usual vibrato, from 0 to 1: at 1
    /// ±11 cents on the lowest notes to ±17 from A4 up, at 5.7 Hz, setting in
    /// 120 ms after a note starts. The open C string does not swing. A share
    /// outside 0..=1, or NaN, is refused when rendering
    /// ([`Error::InvalidVibrato`](crate::Error::InvalidVibrato)). Plucked, the cello
    /// does not vibrate yet.
    pub fn vibrato(self, share: f64) -> Cello {
        Cello {
            vibrato: share,
            ..self
        }
    }

    /// The notes bowed or plucked.
    pub fn technique(self, technique: CelloTechnique) -> Cello {
        Cello { technique, ..self }
    }
}

/// How the strings of a cello are played.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum CelloTechnique {
    /// With the bow (arco).
    #[default]
    Bowed,
    /// Plucked with a finger (pizz.). It plays single notes, chords, melodies,
    /// harmonies and live, each softer or stronger by its emphasis; it does not slur.
    Pizzicato,
}

/// Which kinds of clarinet play the notes.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ClarinetSound {
    /// The B♭ clarinet from D3 up, the bass clarinet up to G♯2, blended
    /// between.
    #[default]
    Blend,
    /// Every note played by this kind alone, whatever its pitch.
    Only(ClarinetKind),
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClarinetKind {
    Bass,
    BFlat,
}

impl ClarinetKind {
    /// The kind's playing range as fitted, from its lowest to its highest
    /// note as it sounds, as MIDI note numbers (60 is C4, 69 is A4 =
    /// 440 Hz): the range of the recordings it was fitted to (University
    /// of Iowa, mf): the bass clarinet C♯2 to A♯5, the B♭ clarinet D3 to
    /// B6. A caller choosing a kind per note can test its pitch against
    /// these.
    pub fn range(self) -> RangeInclusive<u8> {
        match self {
            ClarinetKind::Bass => Key::Cs2.midi()..=Key::As5.midi(),
            ClarinetKind::BFlat => Key::D3.midi()..=Key::B6.midi(),
        }
    }
}

/// The claves. No options yet. A hit is 250 ms long. The seed varies
/// the stick's noise; seed 0, the default, is Tontreffer's hit.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Claves {}

/// The metronome: a 30 ms click of one partial at 1.6 kHz, its accent a
/// major third higher. No options yet; no random part, so the seed has
/// no effect.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Metronome {}

/// The flute: the bass, alto and concert flute and the piccolo, by
/// default with the vibrato they were recorded with. A note is blown for
/// its length, its tone fading out over 80 ms after and its breath over
/// 150 ms; so is a note of a melody before a rest and its last. The others fade
/// out over 50 ms up to where the next begins, or, before a slurred note, over the slur's crossfade of 70 to 110 ms, which ends after that
/// note starts.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Flute {
    /// Which kinds play the notes: by default [`FluteSound::Blend`], the
    /// kinds blended by pitch as fitted; [`FluteSound::Only`] plays every
    /// note by one kind, whatever its pitch. [`FluteKind::range`] gives
    /// each kind's range as fitted.
    pub sound: FluteSound,
    /// How deep the flute vibrates, as a share of the vibrato recorded,
    /// from 0 (straight) to 1 (as recorded, the default); see
    /// [`Flute::vibrato`].
    pub vibrato: f64,
}

impl Default for Flute {
    fn default() -> Flute {
        Flute {
            sound: FluteSound::default(),
            vibrato: 1.0,
        }
    }
}

impl Flute {
    /// The notes played as `sound` says: [`FluteSound::Blend`], the
    /// default, blends the kinds by pitch as fitted;
    /// `FluteSound::Only(kind)` plays every note by `kind` alone,
    /// also outside its range as fitted ([`FluteKind::range`]).
    pub fn sound(self, sound: FluteSound) -> Flute {
        Flute { sound, ..self }
    }

    /// The notes played with `share` of the vibrato recorded, from 0 to
    /// 1: 1, the default, is as the recordings play it, ±12.5 cents at
    /// 4.7 Hz on the concert flute, ±17 at 4.5–4.6 Hz on the bass and
    /// alto flute, ±5.6 at 5.3 Hz on the piccolo; a share swings as deep
    /// times `share`, at the same rate; 0 plays straight. Tontreffer's
    /// light and medium vibrato are 15/70 and 40/70. A share outside
    /// 0..=1, or NaN, is refused when rendering
    /// ([`Error::InvalidVibrato`](crate::Error::InvalidVibrato)).
    ///
    /// A note's vibrato sets in 300 ms after it starts and grows over
    /// 300 ms more, so a note shorter than 300 ms does not swing; every
    /// note of a melody starts its own. A slurred note is read from its
    /// layer past its held attack, so its clock is already running when
    /// it is heard: it sets in sooner, by the part skipped, and a short
    /// one can swing a little. The harmonics and the breath swell with
    /// the pitch; the breath is louder and wanders more the deeper the
    /// vibrato, also in a note too short to swing.
    pub fn vibrato(self, share: f64) -> Flute {
        Flute {
            vibrato: share,
            ..self
        }
    }
}

/// Which kinds of flute play the notes.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FluteSound {
    /// The kinds blended by pitch, as fitted.
    #[default]
    Blend,
    /// Every note played by this kind alone, whatever its pitch.
    Only(FluteKind),
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FluteKind {
    Bass,
    Alto,
    Concert,
    Piccolo,
}

impl FluteKind {
    /// The kind's playing range as fitted, from its lowest to its highest
    /// note as MIDI note numbers (60 is C4, 69 is A4 = 440 Hz): the range
    /// of the recordings it was fitted to (Tontreffer's `FluteKind.range`, `lib/synth/flute.dart`):
    /// the bass flute C3 to B4 and the alto G3 to B4 (University of Iowa),
    /// the concert flute B3 to B6 (Iowa), the piccolo D5 to A♯7 sounding
    /// (good-sounds). A caller choosing a kind per note can test its
    /// pitch against these.
    pub fn range(self) -> RangeInclusive<u8> {
        match self {
            FluteKind::Bass => Key::C3.midi()..=Key::B4.midi(),
            FluteKind::Alto => Key::G3.midi()..=Key::B4.midi(),
            FluteKind::Concert => Key::B3.midi()..=Key::B6.midi(),
            FluteKind::Piccolo => Key::D5.midi()..=Key::As7.midi(),
        }
    }
}

/// The guitar: a western flat-top (the default), an archtop or a classical
/// one, plucked by a pick or a finger: by default (no `attack`) a note
/// alone with a finger, a strum with a pick on steel strings and a finger
/// on nylon. The string slips off the finger 8 ms into a note, off the pick
/// 2 ms, so a note shorter than that is silent. A strum with a pick crosses
/// six strings in 44 ms, with the thumb in 100 ms, an up-stroke a fifth
/// faster; seeds other than 0 vary each stroke. Leave room for it in the
/// chord's length.
///
/// Fitted to recordings, which are not part of chiff: the flat-top and the
/// classical guitar to Meta's steel and nylon guitar (CC0), the latter with
/// the guitar of the University of Iowa Musical Instrument Samples and
/// Mores' measurements of 65 bodies (CC BY 4.0); the archtop to Shinyguitar
/// (Karoryfer, CC0); the strums to GuitarSet (CC BY 4.0) and NoiseCollector
/// (Freesound, CC BY 3.0). See CREDITS.md.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Guitar {
    pub kind: GuitarKind,
    /// How the strings are struck; by default none: a note alone with a
    /// finger, a strum with a pick on steel, a finger on nylon.
    pub attack: Option<GuitarAttack>,
    /// How far its open strings are tuned above those at A4 = 440 Hz, in
    /// semitones, given by the planner.
    pub(crate) strung: f64,
}

impl Guitar {
    pub fn kind(self, kind: GuitarKind) -> Guitar {
        Guitar { kind, ..self }
    }

    pub fn attack(self, attack: GuitarAttack) -> Guitar {
        Guitar {
            attack: Some(attack),
            ..self
        }
    }
}

/// The guitar's build and strings.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum GuitarKind {
    /// Steel strings, the lower ones dull, on an arched top: short of
    /// depth, its middle strong.
    ArchTop,
    /// Steel strings on a flat top, the western guitar.
    #[default]
    FlatTop,
    /// Nylon strings on a flat top.
    Classical,
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GuitarAttack {
    Pick,
    Finger,
}

/// How a note sounds on once it is let go. Its release starts where its
/// length ends, on every instrument (`doc/concepts.md`, "A note's length").
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Closing {
    /// In a release of the instrument's own, as recorded, rendered apart:
    /// what still sounds is damped, partial by partial.
    Apart,
    /// Its tone sounds on and fades out over this long, as its model does at
    /// the end of a note.
    Own(Micros),
    /// As [`Closing::Own`], but faded out by the caller, in a longer render:
    /// the level of its model hangs on the length rendered.
    Cut(Micros),
}

impl Closing {
    /// How long the tone sounding on fades out; `None` for a release apart.
    pub(crate) fn fades(self) -> Option<Micros> {
        match self {
            Closing::Apart => None,
            Closing::Own(over) | Closing::Cut(over) => Some(over),
        }
    }
}

impl InstrumentKind {
    /// How its notes end; `None` for the percussion, which is not held.
    pub(crate) fn closing(self) -> Option<Closing> {
        match self {
            InstrumentKind::Piano
            | InstrumentKind::Harp
            | InstrumentKind::Harpsichord
            | InstrumentKind::Guitar
            | InstrumentKind::PluckedCello => Some(Closing::Apart),
            InstrumentKind::PlainTone => Some(Closing::Own(plain_tone::RELEASE)),
            InstrumentKind::Flute => Some(Closing::Own(flute::RELEASE)),
            InstrumentKind::Clarinet => Some(Closing::Own(clarinet::RELEASE)),
            InstrumentKind::Cello => Some(Closing::Own(cello::RELEASE)),
            InstrumentKind::Voice => Some(Closing::Own(voice::RELEASE)),
            InstrumentKind::Organ => Some(Closing::Cut(organ::run::RINGS_ON)),
            InstrumentKind::Claves | InstrumentKind::Metronome => None,
        }
    }
}

impl Instrument {
    /// This instrument, the open strings of a guitar or a cello tuned to A4
    /// at `a4_hz`.
    pub(crate) fn strung_to(self, a4_hz: f64) -> Instrument {
        let strung = note_of(a4_hz) - f64::from(A4_KEY);
        match self {
            Instrument::Guitar(guitar) => Instrument::Guitar(Guitar { strung, ..guitar }),
            Instrument::Cello(cello) => Instrument::Cello(Cello { strung, ..cello }),
            other => other,
        }
    }

    /// This instrument without its options.
    pub fn kind(&self) -> InstrumentKind {
        match self {
            Instrument::PlainTone(_) => InstrumentKind::PlainTone,
            Instrument::Piano(_) => InstrumentKind::Piano,
            Instrument::Harp(_) => InstrumentKind::Harp,
            Instrument::Harpsichord(_) => InstrumentKind::Harpsichord,
            Instrument::Guitar(_) => InstrumentKind::Guitar,
            Instrument::Flute(_) => InstrumentKind::Flute,
            Instrument::Clarinet(_) => InstrumentKind::Clarinet,
            Instrument::Cello(cello) => match cello.technique {
                CelloTechnique::Bowed => InstrumentKind::Cello,
                CelloTechnique::Pizzicato => InstrumentKind::PluckedCello,
            },
            Instrument::Organ(_) => InstrumentKind::Organ,
            Instrument::Claves(_) => InstrumentKind::Claves,
            Instrument::Metronome(_) => InstrumentKind::Metronome,
            Instrument::Voice(_) => InstrumentKind::Voice,
        }
    }

    /// Whether this build renders `what` on this instrument. An
    /// instrument not ported yet supports nothing.
    pub fn supports(&self, what: Capability) -> bool {
        if what == Capability::Release {
            return self.kind().closing().is_some();
        }
        matches!(
            (self.kind(), what),
            (
                InstrumentKind::PlainTone
                    | InstrumentKind::Piano
                    | InstrumentKind::Harpsichord
                    | InstrumentKind::PluckedCello,
                Capability::Note | Capability::Melody | Capability::Harmony
            ) | (
                InstrumentKind::Piano | InstrumentKind::Harpsichord | InstrumentKind::PluckedCello,
                Capability::Chord
            ) | (
                InstrumentKind::Piano
                    | InstrumentKind::Guitar
                    | InstrumentKind::Harp
                    | InstrumentKind::Flute
                    | InstrumentKind::Clarinet
                    | InstrumentKind::PluckedCello,
                Capability::Emphasis
            ) | (
                InstrumentKind::Harp | InstrumentKind::Guitar,
                Capability::Note
                    | Capability::Chord
                    | Capability::Strums
                    | Capability::Melody
                    | Capability::Harmony
            ) | (
                InstrumentKind::Guitar,
                Capability::Slur | Capability::PalmMute
            ) | (InstrumentKind::Piano, Capability::Pedal)
                | (
                    InstrumentKind::Flute | InstrumentKind::Clarinet,
                    Capability::Note
                        | Capability::Tongued
                        | Capability::Slur
                        | Capability::Melody
                        | Capability::Harmony
                )
                | (
                    InstrumentKind::Cello,
                    Capability::Note
                        | Capability::Tongued
                        | Capability::Slur
                        | Capability::Melody
                        | Capability::Harmony
                )
                | (
                    InstrumentKind::Voice,
                    Capability::Note | Capability::Slur | Capability::Phone | Capability::Melody
                )
                | (
                    InstrumentKind::Organ,
                    Capability::Note
                        | Capability::Chord
                        | Capability::Melody
                        | Capability::Harmony
                        | Capability::Swell
                )
                | (
                    InstrumentKind::Claves | InstrumentKind::Metronome,
                    Capability::Hit
                )
                | (
                    InstrumentKind::PlainTone
                        | InstrumentKind::Piano
                        | InstrumentKind::Harp
                        | InstrumentKind::Harpsichord
                        | InstrumentKind::Guitar
                        | InstrumentKind::Flute
                        | InstrumentKind::Clarinet
                        | InstrumentKind::Organ
                        | InstrumentKind::PluckedCello,
                    Capability::Live
                )
        )
    }
}

/// Revision of each model: raised whenever its output changes, so that
/// sounds kept by a caller are keyed by it. 0 for a model this build does
/// not render yet.
pub fn revision(instrument: InstrumentKind) -> u32 {
    match instrument {
        InstrumentKind::Claves | InstrumentKind::Metronome => 1,
        InstrumentKind::PluckedCello => 3,
        InstrumentKind::PlainTone => 3,
        InstrumentKind::Cello => 5,
        InstrumentKind::Piano | InstrumentKind::Clarinet => 7,
        InstrumentKind::Flute | InstrumentKind::Harpsichord => 8,
        InstrumentKind::Guitar => 9,
        InstrumentKind::Harp | InstrumentKind::Organ => 10,
        InstrumentKind::Voice => 11,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_every_instrument() {
        let all = [
            (
                Instrument::PlainTone(PlainTone::default()),
                InstrumentKind::PlainTone,
            ),
            (Instrument::Piano(Piano::default()), InstrumentKind::Piano),
            (Instrument::Harp(Harp::default()), InstrumentKind::Harp),
            (
                Instrument::Harpsichord(Harpsichord::default()),
                InstrumentKind::Harpsichord,
            ),
            (
                Instrument::Guitar(Guitar::default()),
                InstrumentKind::Guitar,
            ),
            (Instrument::Flute(Flute::default()), InstrumentKind::Flute),
            (
                Instrument::Clarinet(Clarinet::default()),
                InstrumentKind::Clarinet,
            ),
            (Instrument::Cello(Cello::default()), InstrumentKind::Cello),
            (
                Instrument::Cello(Cello::default().technique(CelloTechnique::Pizzicato)),
                InstrumentKind::PluckedCello,
            ),
            (Instrument::Organ(Organ::default()), InstrumentKind::Organ),
            (
                Instrument::Claves(Claves::default()),
                InstrumentKind::Claves,
            ),
            (
                Instrument::Metronome(Metronome::default()),
                InstrumentKind::Metronome,
            ),
            (
                Instrument::Voice(Voice::new(Singer::female())),
                InstrumentKind::Voice,
            ),
        ];
        let capabilities = [
            Capability::Note,
            Capability::Chord,
            Capability::Tongued,
            Capability::Slur,
            Capability::Hit,
            Capability::Phone,
            Capability::Melody,
            Capability::Harmony,
            Capability::Strums,
            Capability::Release,
            Capability::Emphasis,
            Capability::PalmMute,
            Capability::Swell,
            Capability::Pedal,
            Capability::Live,
        ];
        for (instrument, kind) in all {
            assert_eq!(instrument.kind(), kind);
            let percussion = matches!(kind, InstrumentKind::Claves | InstrumentKind::Metronome);
            let wind = matches!(kind, InstrumentKind::Flute | InstrumentKind::Clarinet);
            let (harp, guitar) = (kind == InstrumentKind::Harp, kind == InstrumentKind::Guitar);
            let piano = kind == InstrumentKind::Piano;
            let cello = kind == InstrumentKind::Cello;
            let pizzicato = kind == InstrumentKind::PluckedCello;
            let (organ, voice) = (kind == InstrumentKind::Organ, kind == InstrumentKind::Voice);
            let keyboard = matches!(kind, InstrumentKind::Piano | InstrumentKind::Harpsichord);
            let raised = match kind {
                InstrumentKind::PluckedCello => 3,
                InstrumentKind::PlainTone => 3,
                InstrumentKind::Cello => 5,
                InstrumentKind::Piano | InstrumentKind::Clarinet => 7,
                InstrumentKind::Flute | InstrumentKind::Harpsichord => 8,
                InstrumentKind::Guitar => 9,
                InstrumentKind::Harp | InstrumentKind::Organ => 10,
                InstrumentKind::Voice => 11,
                _ => 1,
            };
            assert_eq!(revision(kind), raised, "{kind:?}");
            for what in capabilities {
                let supported = match what {
                    Capability::Note => !percussion,
                    Capability::Chord => harp || guitar || organ || keyboard || pizzicato,
                    Capability::Strums => harp || guitar,
                    Capability::Emphasis => piano || guitar || harp || wind || pizzicato,
                    Capability::PalmMute => guitar,
                    Capability::Swell => organ,
                    Capability::Pedal => piano,
                    Capability::Melody => !percussion,
                    Capability::Harmony => !percussion && !voice,
                    Capability::Tongued => wind || cello,
                    Capability::Slur => wind || voice || cello || guitar,
                    Capability::Hit => percussion,
                    Capability::Phone => voice,
                    Capability::Release => !percussion,
                    Capability::Live => !percussion && !voice && !cello,
                };
                assert_eq!(instrument.supports(what), supported, "{kind:?} {what:?}");
            }
        }
    }

    #[test]
    fn gives_the_flute_kinds_ranges_as_fitted() {
        assert_eq!(FluteKind::Bass.range(), 48..=71);
        assert_eq!(FluteKind::Alto.range(), 55..=71);
        assert_eq!(FluteKind::Concert.range(), 59..=95);
        assert_eq!(FluteKind::Piccolo.range(), 74..=106);
    }

    #[test]
    fn gives_the_clarinet_kinds_ranges_as_fitted() {
        assert_eq!(ClarinetKind::Bass.range(), 37..=82);
        assert_eq!(ClarinetKind::BFlat.range(), 50..=95);
    }

    #[test]
    fn sets_options() {
        assert_eq!(Clarinet::default().sound, ClarinetSound::Blend);
        let bass = ClarinetSound::Only(ClarinetKind::Bass);
        assert_eq!(Clarinet::default().sound(bass).sound, bass);
        assert_eq!(
            (Flute::default().sound, Flute::default().vibrato),
            (FluteSound::Blend, 1.0)
        );
        let flute = Flute::default()
            .vibrato(0.5)
            .sound(FluteSound::Only(FluteKind::Alto));
        assert_eq!(
            (flute.sound, flute.vibrato),
            (FluteSound::Only(FluteKind::Alto), 0.5)
        );
        let guitar = Guitar::default()
            .attack(GuitarAttack::Finger)
            .kind(GuitarKind::Classical);
        assert_eq!(
            (guitar.kind, guitar.attack),
            (GuitarKind::Classical, Some(GuitarAttack::Finger))
        );
    }
}
