// What chiff offers a caller: every public type, function and constant, without
// documentation or bodies. An overview to read, not compiled; how things work
// is in rustdoc.
//
// Written from the source, not by hand. After a change to the interface:
//
//     CHIFF_WRITE_INTERFACE=1 cargo test -p chiff-check --test interface
//
// Left out: attributes, among them `#[non_exhaustive]`, which nearly every type
// has; the values of a type's constants; the traits Debug, Display, Error,
// Clone, Copy, PartialEq, Eq, PartialOrd, Ord and Hash; and what is outside
// semver (the features `tuning` and `testing`, hidden items).

// ===== chiff =====

// renderer.rs

#[derive(Default)]
pub struct Data {
    pub organ: Option<&'static OrganStops>,
}
impl Data {
    pub fn organ(self, stops: &'static OrganStops) -> Data;
}

pub struct Samples {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
    pub held: usize,
}

pub const MAX_RELEASE: Micros = Micros(2_000_000);

pub const MAX_NOTE: Micros = Micros(60_000_000);

pub struct Renderer {
    // private fields
}
impl Renderer {
    pub fn new(sample_rate: u32) -> Result<Renderer, Error>;
    pub fn with_data(self, data: Data) -> Renderer;
    pub fn sample_rate(&self) -> u32;
    pub fn render(&mut self, sound: &Sound) -> Result<Samples, Error>;
    pub fn render_into(
        &mut self,
        sound: &Sound,
        out: &mut Vec<f32>,
    ) -> Result<usize, Error>;
}

// sound.rs

pub enum Sound {
    Note(Note),
    Run(Run),
    Chord(Chord),
    Hit(Hit),
    Release(Note),
}

pub struct Note {
    pub instrument: Instrument,
    pub hz: f64,
    pub length: Micros,
    pub seed: u64,
    pub onset: Onset,
    pub key: Option<u8>,
    pub emphasis: f64,
}
impl Note {
    pub fn new(instrument: Instrument, hz: f64, length: Micros) -> Note;
    pub fn seed(self, seed: u64) -> Note;
    pub fn onset(self, onset: Onset) -> Note;
    pub fn emphasis(self, emphasis: f64) -> Note;
    pub fn key(self, key: u8) -> Note;
}

pub enum Onset {
    Natural,
    Tongued { attack_fraction: f64 },
}

pub struct Run {
    pub instrument: Instrument,
    pub steps: Vec<Step>,
    pub seed: u64,
}
impl Run {
    pub fn new(instrument: Instrument, steps: Vec<Step>) -> Run;
    pub fn seed(self, seed: u64) -> Run;
}

pub enum Step {
    Note(StepNote),
    Rest(Micros),
}
impl Step {
    pub fn note(hz: f64, length: Micros) -> Step;
    pub fn joined(hz: f64, length: Micros, join: Join) -> Step;
    pub fn sung(hz: f64, length: Micros, join: Join, phone: impl Into<Phone>) -> Step;
    pub fn rest(length: Micros) -> Step;
    pub fn key(self, key: u8) -> Step;
}

pub struct StepNote {
    pub hz: f64,
    pub length: Micros,
    pub join: Join,
    pub phone: Option<Phone>,
    pub key: Option<u8>,
}

pub enum Join {
    Auto,
    Slur,
    Onset(Onset),
}

pub struct Chord {
    pub instrument: Instrument,
    pub hz: Vec<f64>,
    pub length: Micros,
    pub accent: Option<Accent>,
    pub direction: Direction,
    pub spread: Spread,
    pub seed: u64,
    pub emphasis: Vec<f64>,
    // and private fields
}
impl Chord {
    pub fn new(instrument: Instrument, hz: Vec<f64>, length: Micros) -> Chord;
    pub fn accent(self, accent: Accent) -> Chord;
    pub fn direction(self, direction: Direction) -> Chord;
    pub fn spread(self, spread: Spread) -> Chord;
    pub fn seed(self, seed: u64) -> Chord;
    pub fn emphasis(self, emphasis: Vec<f64>) -> Chord;
    pub fn natural_offsets(
        instrument: &Instrument,
        hz: &[f64],
        direction: Direction,
        emphasis: &[f64],
        seed: u64,
    ) -> Result<Vec<Micros>, Error>;
}

pub struct Hit {
    pub instrument: Instrument,
    pub strength: Strength,
    pub seed: u64,
}
impl Hit {
    pub fn new(instrument: Instrument) -> Hit;
    pub fn strength(self, strength: Strength) -> Hit;
    pub fn seed(self, seed: u64) -> Hit;
    pub fn length_of(instrument: &Instrument) -> Result<Micros, Error>;
}

#[derive(Default)]
pub enum Strength {
    #[default]
    Plain,
    Accented,
}

pub struct Accent {
    pub index: usize,
    pub boost_db: f64,
}
impl Accent {
    pub fn new(index: usize, boost_db: f64) -> Accent;
}

pub enum Direction {
    Rising,
    Falling,
}

pub enum Spread {
    Natural,
    Offsets(Vec<Micros>),
}

// instrument.rs

pub enum Instrument {
    PlainTone(PlainTone),
    Piano(Piano),
    Harp(Harp),
    Harpsichord(Harpsichord),
    Guitar(Guitar),
    Flute(Flute),
    Clarinet(Clarinet),
    Organ(Organ),
    Claves(Claves),
    Metronome(Metronome),
    Voice(Voice),
}
impl Instrument {
    pub fn kind(&self) -> InstrumentKind;
    pub fn supports(&self, what: Capability) -> bool;
}

pub enum InstrumentKind {
    PlainTone,
    Piano,
    Harp,
    Harpsichord,
    Guitar,
    Flute,
    Clarinet,
    Organ,
    Claves,
    Metronome,
    Voice,
}

pub enum Capability {
    Note,
    Run,
    Chord,
    Tongued,
    Slur,
    Hit,
    Phone,
    Melody,
    Harmony,
    Strums,
    Release,
    Emphasis,
}

#[derive(Default)]
pub struct PlainTone {}

#[derive(Default)]
pub struct Piano {
    pub kind: PianoKind,
    pub pedal: PianoPedal,
}
impl Piano {
    pub fn kind(self, kind: PianoKind) -> Piano;
    pub fn pedal(self, pedal: PianoPedal) -> Piano;
}

#[derive(Default)]
pub enum PianoKind {
    #[default]
    Grand,
    Upright,
}

#[derive(Default)]
pub enum PianoPedal {
    #[default]
    Up,
    Down,
}

#[derive(Default)]
pub struct Harp {
    pub kind: HarpKind,
}
impl Harp {
    pub fn kind(self, kind: HarpKind) -> Harp;
}

#[derive(Default)]
pub enum HarpKind {
    #[default]
    Concert,
    Folk,
}

#[derive(Default)]
pub struct Clarinet {
    pub sound: ClarinetSound,
}
impl Clarinet {
    pub fn sound(self, sound: ClarinetSound) -> Clarinet;
}

#[derive(Default)]
pub enum ClarinetSound {
    #[default]
    Blend,
    Only(ClarinetKind),
}

pub enum ClarinetKind {
    Bass,
    BFlat,
}
impl ClarinetKind {
    pub fn range(self) -> RangeInclusive<u8>;
}

#[derive(Default)]
pub struct Claves {}

#[derive(Default)]
pub struct Metronome {}

pub struct Flute {
    pub sound: FluteSound,
    pub vibrato: f64,
}
impl Flute {
    pub fn sound(self, sound: FluteSound) -> Flute;
    pub fn vibrato(self, share: f64) -> Flute;
}
impl Default for Flute;

#[derive(Default)]
pub enum FluteSound {
    #[default]
    Blend,
    Only(FluteKind),
}

pub enum FluteKind {
    Bass,
    Alto,
    Concert,
    Piccolo,
}
impl FluteKind {
    pub fn range(self) -> RangeInclusive<u8>;
}

#[derive(Default)]
pub struct Guitar {
    pub kind: GuitarKind,
    pub attack: Option<GuitarAttack>,
}
impl Guitar {
    pub fn kind(self, kind: GuitarKind) -> Guitar;
    pub fn attack(self, attack: GuitarAttack) -> Guitar;
}

#[derive(Default)]
pub enum GuitarKind {
    ArchTop,
    #[default]
    FlatTop,
    Classical,
}

pub enum GuitarAttack {
    Pick,
    Finger,
}

pub fn revision(instrument: InstrumentKind) -> u32;

// instrument/harpsichord/stops.rs

#[derive(Default)]
pub struct Harpsichord {
    pub registration: HarpsichordRegistration,
}
impl Harpsichord {
    pub fn registration(self, registration: HarpsichordRegistration) -> Harpsichord;
}

pub enum HarpsichordStop {
    Back8,
    Front8,
    Choir4,
    Lute8,
}
impl HarpsichordStop {
    pub const ALL: &[HarpsichordStop];
    pub fn footage(self) -> f64;
}

pub struct HarpsichordRegistration {
    // private fields
}
impl HarpsichordRegistration {
    pub const SINGLE: HarpsichordRegistration;
    pub const DOUBLE: HarpsichordRegistration;
    pub const FULL: HarpsichordRegistration;
    pub const LUTE: HarpsichordRegistration;
    pub const PRESETS: &[HarpsichordRegistration];
    pub fn new(stops: &[HarpsichordStop]) -> HarpsichordRegistration;
    pub fn with(self, stop: HarpsichordStop) -> HarpsichordRegistration;
    pub fn without(self, stop: HarpsichordStop) -> HarpsichordRegistration;
    pub fn contains(self, stop: HarpsichordStop) -> bool;
    pub fn stops(self) -> impl Iterator<Item = HarpsichordStop>;
    pub fn is_empty(self) -> bool;
}
impl Default for HarpsichordRegistration;

// instrument/organ/mod.rs

#[derive(Default)]
pub struct Organ {
    pub registration: Registration,
    pub touch: OrganTouch,
}
impl Organ {
    pub const COMPASS: RangeInclusive<u8>;
    pub fn registration(self, registration: Registration) -> Organ;
    pub fn touch(self, touch: OrganTouch) -> Organ;
}

#[derive(Default)]
pub enum OrganTouch {
    #[default]
    Legato,
    Detached,
    Articulated,
}

pub enum OrganStop {
    Gedackt8,
    Principal8,
    Octave4,
    Quint2_2_3,
    Superoctave2,
    MixtureIV,
    Trumpet8,
    Oboe8,
}
impl OrganStop {
    pub const ALL: &[OrganStop];
    pub fn footage(self) -> f64;
    pub fn is_reed(self) -> bool;
}

pub struct Registration {
    // private fields
}
impl Registration {
    pub const SOFT: Registration;
    pub const LIGHT: Registration;
    pub const BRIGHT: Registration;
    pub const PLENUM: Registration;
    pub const TRUMPET: Registration;
    pub const OBOE: Registration;
    pub const PRESETS: &[Registration];
    pub fn new(stops: &[OrganStop]) -> Registration;
    pub fn with(self, stop: OrganStop) -> Registration;
    pub fn without(self, stop: OrganStop) -> Registration;
    pub fn contains(self, stop: OrganStop) -> bool;
    pub fn stops(self) -> impl Iterator<Item = OrganStop>;
    pub fn is_empty(self) -> bool;
}
impl Default for Registration;

// instrument/organ/data.rs

pub struct OrganStops {
    // private fields
}
impl OrganStops {
    pub fn credits(&self) -> &'static [Credit];
}

pub struct Credit {
    pub work: &'static str,
    pub by: &'static str,
    pub licence: &'static str,
    pub url: &'static str,
    pub used_for: &'static str,
}

// instrument/voice/mod.rs

pub struct Voice {
    pub singer: Singer,
    pub phone: Phone,
    pub vowel_set: VowelSet,
    pub vibrato: f64,
    pub blend: VoiceBlend,
    pub approach_for: Option<Micros>,
    // and private fields
}
impl Voice {
    pub fn new(singer: Singer) -> Voice;
    pub fn singer(self, singer: Singer) -> Voice;
    pub fn phone(self, phone: impl Into<Phone>) -> Voice;
    pub fn vowel_set(self, vowel_set: VowelSet) -> Voice;
    pub fn vibrato(self, share: f64) -> Voice;
    pub fn blend(self, blend: VoiceBlend) -> Voice;
    pub fn approach_for(self, length: Micros) -> Voice;
}

pub struct Singer {
    pub formant_scale: f64,
    pub f2_scale: f64,
    pub tilt_db: f64,
    pub breath: f64,
    pub vibrato_rate: f64,
    pub vibrato_depth: f64,
    pub attack: Micros,
    // and private fields
}
impl Singer {
    pub fn male() -> Singer;
    pub fn female() -> Singer;
    pub fn persona(self, seed: u64) -> Singer;
    pub fn compass(&self) -> RangeInclusive<u8>;
    pub fn formant_scale(self, formant_scale: f64) -> Singer;
    pub fn f2_scale(self, f2_scale: f64) -> Singer;
    pub fn tilt_db(self, tilt_db: f64) -> Singer;
    pub fn breath(self, breath: f64) -> Singer;
    pub fn vibrato_rate(self, hz: f64) -> Singer;
    pub fn vibrato_depth(self, cents: f64) -> Singer;
    pub fn attack(self, attack: Micros) -> Singer;
}

pub enum VoiceType {
    Bass,
    Baritone,
    Tenor,
    Alto,
    Mezzo,
    Soprano,
}
impl VoiceType {
    pub const ALL: [VoiceType; 6];
    pub fn singer(self) -> Singer;
    pub fn range(self) -> RangeInclusive<u8>;
}

pub enum Phone {
    Vowel(Vowel),
    Hum,
}
impl From<Vowel> for Phone;

pub enum Vowel {
    A,
    E,
    I,
    O,
    U,
    Formants(VowelFormants),
}

pub struct VowelFormants {
    pub f1: f64,
    pub f2: f64,
    pub f3: Option<f64>,
}
impl VowelFormants {
    pub fn new(f1: f64, f2: f64) -> VowelFormants;
    pub fn f3(self, hz: f64) -> VowelFormants;
}

#[derive(Default)]
pub enum VowelSet {
    Classical,
    #[default]
    Contemporary,
}

#[derive(Default)]
pub enum VoiceBlend {
    #[default]
    Alone,
    Lead,
    Among,
}

// time.rs

#[derive(Default)]
pub struct Micros(pub i64);
impl Micros {
    pub fn from_millis(ms: i64) -> Micros;
    pub fn from_secs_f64(s: f64) -> Result<Micros, NotFinite>;
}
impl TryFrom<Micros> for Duration {
    type Error = TryFromIntError;
}
impl TryFrom<Duration> for Micros {
    type Error = TryFromIntError;
}

pub struct NotFinite;

// timeline/mod.rs

pub struct Timeline {
    // private fields
}
impl Timeline {
    pub fn new(sample_rate: u32) -> Result<Timeline, Error>;
    pub fn sharing(other: &Timeline) -> Timeline;
    pub fn unlimited(self) -> Timeline;
    pub fn stereo(self, stereo: Stereo) -> Result<Timeline, Error>;
    pub fn add(&mut self, part: Part) -> Result<(), Error>;
    pub fn render_next(&self, from: u64) -> Result<bool, Error>;
    pub fn ready(&self, from: u64) -> u64;
    pub fn estimate(&self) -> f64;
    pub fn measure(&self) -> Option<Loudness>;
    pub fn channels(&self) -> usize;
    pub fn sample_rate(&self) -> u32;
    pub fn sample_at(&self, time: Micros) -> u64;
    pub fn samples(&self) -> u64;
    pub fn held(&self) -> u64;
    pub fn mixer(&self) -> Mixer;
    pub fn peak(&self) -> f32;
}

pub struct Loudness {
    pub loudest: f64,
    pub peak: f64,
}

// timeline/mixer.rs

pub struct Mixer {
    // private fields
}
impl Mixer {
    pub fn seek(&mut self, sample: u64);
    pub fn sample_rate(&self) -> u32;
    pub fn channels(&self) -> usize;
    pub fn samples(&self) -> u64;
    pub fn position(&self) -> u64;
    pub fn fill(&mut self, out: &mut [f32]) -> usize;
}

// timeline/part.rs

pub struct Part {
    // private fields
}
impl Part {
    pub fn track(session: &Session, track: &Track) -> Result<Part, Error>;
    pub fn audio(
        samples: impl Into<Arc<[f32]>>,
        sample_rate: u32,
    ) -> Result<Part, Error>;
    pub fn at(self, start: Micros) -> Part;
    pub fn gain_db(self, gain_db: f64) -> Part;
    pub fn pan(self, pan: f64) -> Part;
    pub fn start(&self) -> Micros;
    pub fn gain(&self) -> f64;
    pub fn samples(&self) -> u64;
    pub fn held(&self) -> u64;
    pub fn sample_rate(&self) -> u32;
}

// timeline/stereo.rs

pub struct Stereo {
    pub level_db: f64,
    pub delay: Micros,
}
impl Stereo {
    pub fn level_db(self, level_db: f64) -> Stereo;
    pub fn delay(self, delay: Micros) -> Stereo;
}
impl Default for Stereo;

// plan/hands.rs

pub fn split_hands(track: Track) -> Track;

// plan/ornaments.rs

pub enum Ornament {
    Trill,
    Mordent,
    Turn,
    Cut,
    Strike,
    Roll,
}

pub fn play_ornaments(
    track: Track,
    ornaments: &[(usize, Ornament)],
    scale: Option<[bool; 12]>,
) -> Track;

// plan/session.rs

pub struct Session {
    // private fields
}
impl Session {
    pub fn new(sample_rate: u32) -> Result<Session, Error>;
    pub fn a4(self, hz: f64) -> Session;
    pub fn tuning(self, tuning: Tuning) -> Session;
    pub fn with_data(self, data: Data) -> Session;
    pub fn sample_rate(&self) -> u32;
    pub fn a4_hz(&self) -> f64;
    pub fn renderer(&self) -> Renderer;
}

// plan/track.rs

pub enum Pitch {
    Key(u8),
    Exact { key: u8, cents: f64 },
}

pub struct Track {
    pub instrument: Instrument,
    pub style: Style,
    pub events: Vec<Event>,
    pub seed: u64,
    pub variation: Variation,
    pub gain_db: f64,
    pub tempo_factor: f64,
    pub sections: Vec<Micros>,
    pub fade_out_at: Option<Micros>,
    pub note_end: NoteEnd,
    pub pedal: Vec<(Micros, Micros)>,
}
impl Track {
    pub fn new(instrument: Instrument, style: Style, events: Vec<Event>) -> Track;
    pub fn seed(self, seed: u64) -> Track;
    pub fn variation(self, variation: Variation) -> Track;
    pub fn gain_db(self, gain_db: f64) -> Track;
    pub fn tempo_factor(self, tempo_factor: f64) -> Track;
    pub fn sections(self, starts: Vec<Micros>) -> Track;
    pub fn fade_out_at(self, at: Micros) -> Track;
    pub fn note_end(self, note_end: NoteEnd) -> Track;
    pub fn pedal(self, pedal: Vec<(Micros, Micros)>) -> Track;
}

#[derive(Default)]
pub enum NoteEnd {
    Fade,
    #[default]
    Release,
}

pub enum Style {
    Single,
    Melody,
    Harmony(Lead),
    Strums,
    Hits,
}

pub enum Lead {
    Highest,
    Given(Vec<(Micros, Pitch)>),
    None,
    Equal,
}

#[derive(Default)]
pub enum Hand {
    #[default]
    Upper,
    Lower,
}

pub enum Event {
    Note(TrackNote),
    Chord(TrackChord),
    Hit(TrackHit),
}

pub struct TrackNote {
    pub pitch: Pitch,
    pub start: Micros,
    pub length: Micros,
    pub gain_db: f64,
    pub weight: Option<f64>,
    pub join: Join,
    pub phone: Option<Phone>,
    pub hand: Hand,
    pub emphasis: f64,
}
impl TrackNote {
    pub fn new(pitch: Pitch, start: Micros, length: Micros) -> TrackNote;
    pub fn gain_db(self, gain_db: f64) -> TrackNote;
    pub fn weight(self, weight: f64) -> TrackNote;
    pub fn join(self, join: Join) -> TrackNote;
    pub fn phone(self, phone: impl Into<Phone>) -> TrackNote;
    pub fn hand(self, hand: Hand) -> TrackNote;
    pub fn emphasis(self, emphasis: f64) -> TrackNote;
}

pub struct TrackChord {
    pub pitches: Vec<Pitch>,
    pub start: Micros,
    pub length: Micros,
    pub gain_db: f64,
    pub weight: Option<f64>,
    pub accent: Option<Accent>,
    pub direction: Direction,
    pub spread: Spread,
    pub emphasis: Vec<f64>,
}
impl TrackChord {
    pub fn new(pitches: Vec<Pitch>, start: Micros, length: Micros) -> TrackChord;
    pub fn gain_db(self, gain_db: f64) -> TrackChord;
    pub fn weight(self, weight: f64) -> TrackChord;
    pub fn accent(self, accent: Accent) -> TrackChord;
    pub fn direction(self, direction: Direction) -> TrackChord;
    pub fn spread(self, spread: Spread) -> TrackChord;
    pub fn emphasis(self, emphasis: Vec<f64>) -> TrackChord;
}

pub struct TrackHit {
    pub start: Micros,
    pub strength: Strength,
    pub gain_db: f64,
}
impl TrackHit {
    pub fn new(start: Micros) -> TrackHit;
    pub fn strength(self, strength: Strength) -> TrackHit;
    pub fn gain_db(self, gain_db: f64) -> TrackHit;
}

#[derive(Default)]
pub enum Variation {
    #[default]
    Same,
    PerSound,
}

// plan/tuning.rs

pub enum Tuning {
    Table(TuningTable),
}

pub struct TuningTable {
    // private fields
}
impl TuningTable {
    pub fn equal() -> TuningTable;
    pub fn twelve(offsets: [f64; 12]) -> TuningTable;
    pub fn scala(scl: &str, kbm: Option<&str>) -> Result<TuningTable, Error>;
    pub fn hz(&self, key: u8, a4_hz: f64) -> Result<f64, Error>;
    pub fn cents(&self, key: u8, a4_hz: f64) -> Result<f64, Error>;
}

// error.rs

pub enum Error {
    InvalidSampleRate(u32),
    InvalidPitch { hz: f64, at: Option<usize> },
    InvalidLength { length: Micros, at: Option<usize> },
    InvalidOnset { attack_fraction: f64, at: Option<usize> },
    AccentOutOfRange { index: usize, notes: usize },
    InvalidBoost { boost_db: f64 },
    InvalidVibrato { vibrato: f64 },
    InvalidSinger { field: &'static str },
    InvalidVowel { at: Option<usize> },
    InvalidApproach { approach: Micros },
    InvalidSpread { at: Option<usize> },
    InvalidRegistration,
    InvalidEmphasis { at: Option<usize> },
    MissingData(DataSet),
    Unsupported { instrument: InstrumentKind, what: Capability },
    InvalidA4(f64),
    InvalidKey { key: u8, at: Option<usize> },
    InvalidTuning { line: usize, what: &'static str },
    InvalidStart { start: Micros, at: usize },
    InvalidGain { gain_db: f64, at: Option<usize> },
    InvalidWeight { weight: f64, at: usize },
    InvalidEvent { at: usize },
    InvalidTempoFactor { tempo_factor: f64 },
    InvalidAudio { at: usize },
    InvalidPan { pan: f64, at: usize },
    InvalidStereo { level_db: f64, delay: Micros },
}

pub enum DataSet {
    Organ,
}

// ===== chiff::arrange =====
// With the feature `arrange`.

// arrange/bars.rs

pub struct Bars {
    pub starts: Vec<Micros>,
    pub beats: u8,
    pub division: u8,
}
impl Bars {
    pub fn new(starts: Vec<Micros>, beats: u8) -> Bars;
    pub fn division(self, division: u8) -> Bars;
}

// arrange/chords.rs

pub fn chords(tune: &Tune, key: Key) -> Result<Vec<(i64, Chord)>, TuneError>;

// arrange/downbeat.rs

pub fn downbeat(tune: &Tune) -> Result<i64, TuneError>;

// arrange/guess_key.rs

pub fn guess_key(track: &Track, bars: &Bars) -> Result<Key, HandError>;

// arrange/hands.rs

pub enum HandError {
    Instrument,
    Style,
    LowerHand { at: usize },
    Event { at: usize },
    Bars,
    NoNotes,
}
impl HandError {
    pub fn event(self) -> Option<usize>;
}

// arrange/harmonize.rs

pub fn harmonize(track: &Track, bars: &Bars, key: Key) -> Result<Harmony, HandError>;

// arrange/harmony.rs

pub struct Key {
    pub tonic: u8,
    pub mode: Mode,
}
impl Key {
    pub fn new(tonic: u8, mode: Mode) -> Key;
    pub fn scale(self) -> [bool; 12];
}

pub enum Mode {
    Major,
    Minor,
    Dorian,
    Mixolydian,
}

pub struct Chord {
    pub root: u8,
    pub kind: ChordKind,
}
impl Chord {
    pub fn new(root: u8, kind: ChordKind) -> Chord;
}

pub enum ChordKind {
    Major,
    Minor,
    Seventh,
    MinorSeventh,
    MajorSeventh,
    Diminished,
    Sixth,
    MinorSixth,
    HalfDiminished,
    SeventhFlatFive,
}

pub struct Harmony {
    pub key: Key,
    pub chords: Vec<(Micros, Chord)>,
}
impl Harmony {
    pub fn new(key: Key, chords: Vec<(Micros, Chord)>) -> Harmony;
}

// arrange/left_hand.rs

#[derive(Default)]
pub enum Figure {
    #[default]
    Broken,
    BassAndChords,
    Held,
    Hymn,
    MovingBass,
    OpenFifths,
}
impl Figure {
    pub fn usual(instrument: &Instrument) -> Figure;
}

pub fn left_hand(
    track: Track,
    bars: &Bars,
    figure: Figure,
    harmony: &Harmony,
) -> Result<Track, HandError>;

// arrange/metre.rs

pub struct Metre {
    pub beats: u32,
    pub unit: u32,
}
impl Metre {
    pub fn new(beats: u32, unit: u32) -> Metre;
}
impl Default for Metre;

// arrange/ornaments.rs

#[derive(Default)]
pub enum OrnamentStyle {
    #[default]
    Classical,
    Folk,
}
impl OrnamentStyle {
    pub fn usual(instrument: &Instrument) -> OrnamentStyle;
}

pub fn ornaments(
    track: &Track,
    bars: &Bars,
    style: OrnamentStyle,
    amount: f64,
) -> Vec<(usize, Ornament)>;

// arrange/right_hand.rs

pub fn right_hand(
    track: Track,
    bars: &Bars,
    amount: f64,
    harmony: &Harmony,
) -> Result<Track, HandError>;

// arrange/tune.rs

pub struct Tune {
    pub notes: Vec<TuneNote>,
    pub quarter: i64,
    pub end: Option<i64>,
    pub metre: Metre,
    pub downbeat: i64,
    pub metre_changes: Vec<(i64, Metre)>,
    pub caesuras: Vec<(i64, i64)>,
    pub chant: Option<Chant>,
}
impl Tune {
    pub fn new(notes: Vec<TuneNote>, quarter: i64) -> Tune;
    pub fn end(self, end: i64) -> Tune;
    pub fn metre(self, metre: Metre) -> Tune;
    pub fn downbeat(self, downbeat: i64) -> Tune;
    pub fn metre_changes(self, metre_changes: Vec<(i64, Metre)>) -> Tune;
    pub fn caesuras(self, caesuras: Vec<(i64, i64)>) -> Tune;
    pub fn chant(self, chant: Chant) -> Tune;
}

pub enum TuneError {
    Quarter { quarter: i64 },
    Note { at: usize },
    End { end: i64 },
    Downbeat { downbeat: i64 },
    MetreChange { at: usize },
    Caesura { at: usize },
}

pub struct TuneNote {
    pub key: u8,
    pub start: i64,
    pub length: i64,
    pub phrase_end: bool,
}
impl TuneNote {
    pub fn new(key: u8, start: i64, length: i64) -> TuneNote;
    pub fn phrase_end(self) -> TuneNote;
}

#[derive(Default)]
pub struct Chant {
    pub neumes: Option<Vec<i64>>,
}
impl Chant {
    pub fn neumes(self, neumes: Vec<i64>) -> Chant;
}

// ===== chiff::improvise =====

// improvise/expression.rs

pub fn emphasis_for(gain_db: f64) -> f64;

pub fn expression(track: Track, strength: f64) -> Track;

// improvise/rubato.rs

#[derive(Default)]
pub struct Rubato {
    // private fields
}
impl Rubato {
    pub fn at(&self, time: Micros) -> Micros;
    pub fn apply(&self, track: Track) -> Track;
}

pub struct RubatoStyle {
    pub strength: f64,
    pub slow_ending: bool,
    pub melody_lead: Option<Micros>,
}
impl RubatoStyle {
    pub fn new(strength: f64) -> RubatoStyle;
    pub fn slow_ending(self, slow_ending: bool) -> RubatoStyle;
    pub fn melody_lead(self, melody_lead: Micros) -> RubatoStyle;
}
impl From<f64> for RubatoStyle;

pub fn rubato(track: &Track, style: impl Into<RubatoStyle>) -> Rubato;
