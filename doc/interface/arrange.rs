// chiff::arrange, with the feature `arrange`
//
// What this module offers a caller: every public type, function and constant,
// without documentation or bodies. An overview to read, not compiled; how
// things work is in rustdoc.
//
// Written from the source, not by hand. After a change to the interface:
//
//     CHIFF_WRITE_INTERFACE=1 cargo test -p chiff-check --test interface
//
// Left out: attributes, among them `#[non_exhaustive]`, which nearly every type
// has; the values of a type's constants; the traits Debug, Display, Error,
// Clone, Copy, PartialEq, Eq, PartialOrd, Ord and Hash; and what is outside
// semver (the features `tuning` and `testing`, hidden items).

// arrange/mod.rs

pub fn left_hand(
    track: Track,
    bars: &Bars,
    figure: Figure,
    harmony: &Harmony,
) -> Result<Track, HandError>;

pub fn right_hand(
    track: Track,
    bars: &Bars,
    figure: RightFigure,
    harmony: &Harmony,
) -> Result<Track, HandError>;

pub fn fingerstyle(
    track: Track,
    bars: &Bars,
    harmony: &Harmony,
) -> Result<Track, HandError>;

pub fn ornaments(
    track: &Track,
    bars: &Bars,
    style: OrnamentStyle,
    amount: f64,
    harmony: Option<&Harmony>,
) -> Vec<(usize, Ornament)>;

pub fn track_chords(
    track: &Track,
    bars: &Bars,
    key: Key,
) -> Result<Vec<(Micros, Chord)>, HandError>;

pub fn track_key(track: &Track, bars: &Bars) -> Result<Option<Key>, HandError>;

pub fn key(tune: &Tune) -> Result<Option<Key>, TuneError>;

pub fn chords(tune: &Tune, key: Key) -> Result<Vec<(i64, Chord)>, TuneError>;

pub fn voicings(chords: &[Chord]) -> Vec<Vec<u8>>;

pub fn downbeat(tune: &Tune) -> Result<i64, TuneError>;

pub fn strums(
    tune: &Tune,
    chords: &[(i64, Chord)],
    strumming: &Strumming,
) -> Result<Vec<Strum>, TuneError>;

pub fn grip(chord: Chord, tuning: &TuningTable) -> Vec<u8>;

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

// arrange/error.rs

pub enum HandError {
    Instrument,
    Style,
    LowerHand { at: usize },
    Event { at: usize },
    Bars,
}
impl HandError {
    pub fn event(self) -> Option<usize>;
}

pub enum TuneError {
    Quarter { quarter: i64 },
    Note { at: usize },
    End { end: i64 },
    Signature { signature: i8 },
    Downbeat { downbeat: i64 },
    MetreChange { at: usize },
    Caesura { at: usize },
    From { from: i64 },
}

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
    pub bass: Option<u8>,
}
impl Chord {
    pub fn new(root: u8, kind: ChordKind) -> Chord;
    pub fn bass(self, bass: u8) -> Chord;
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
    SuspendedSecond,
    SuspendedFourth,
    AddedNinth,
    Augmented,
    DiminishedSeventh,
    Ninth,
    MinorNinth,
    MajorNinth,
}

pub struct Harmony {
    pub key: Key,
    pub chords: Vec<(Micros, Chord)>,
}
impl Harmony {
    pub fn new(key: Key, chords: Vec<(Micros, Chord)>) -> Harmony;
}

// arrange/strum_styles.rs

#[derive(Default)]
pub enum StrumStyle {
    #[default]
    Folk,
    Jig,
    Calm,
    BassAndStrum,
    Rock,
    BossaNova,
    Habanera,
}

// arrange/strums.rs

pub struct Strum {
    pub keys: Vec<u8>,
    pub start: i64,
    pub length: i64,
    pub direction: Direction,
    pub gain_db: f64,
    pub emphasis: f64,
    pub palm_mute: PalmMute,
    pub spread: Spread,
}
impl Strum {
    pub fn track_chord(&self, start: Micros, length: Micros) -> TrackChord;
}

pub struct Strumming {
    pub from: i64,
    pub tuning: TuningTable,
    pub style: StrumStyle,
}
impl Strumming {
    pub fn from(self, from: i64) -> Strumming;
    pub fn tuning(self, tuning: TuningTable) -> Strumming;
    pub fn style(self, style: StrumStyle) -> Strumming;
}
impl Default for Strumming;

// arrange/style.rs

#[derive(Default)]
pub enum Figure {
    #[default]
    Broken,
    BassAndChords,
    Held,
    Hymn,
    MovingBass,
    OpenFifths,
    OpenChords,
    Rising,
    StrongAndWeak,
}
impl Figure {
    pub fn usual(instrument: &Instrument) -> Figure;
}

pub enum RightFigure {
    Fuller { amount: f64 },
    SecondVoice,
    MovingVoice,
    Suspensions,
    LuteStyle,
}
impl RightFigure {
    pub fn usual(instrument: &Instrument) -> RightFigure;
}

#[derive(Default)]
pub enum OrnamentStyle {
    #[default]
    Classical,
    Folk,
    Galant,
    Hymn,
    Coloured,
    Harp,
    Harpsichord,
}
impl OrnamentStyle {
    pub fn usual(instrument: &Instrument) -> OrnamentStyle;
}

// arrange/tune.rs

pub struct Tune {
    pub notes: Vec<TuneNote>,
    pub quarter: i64,
    pub end: Option<i64>,
    pub signature: Option<i8>,
    pub metre: Metre,
    pub downbeat: i64,
    pub metre_changes: Vec<(i64, Metre)>,
    pub caesuras: Vec<(i64, i64)>,
    pub chant: Option<Chant>,
}
impl Tune {
    pub fn new(notes: Vec<TuneNote>, quarter: i64) -> Tune;
    pub fn end(self, end: i64) -> Tune;
    pub fn signature(self, signature: i8) -> Tune;
    pub fn metre(self, metre: Metre) -> Tune;
    pub fn downbeat(self, downbeat: i64) -> Tune;
    pub fn metre_changes(self, metre_changes: Vec<(i64, Metre)>) -> Tune;
    pub fn caesuras(self, caesuras: Vec<(i64, i64)>) -> Tune;
    pub fn chant(self, chant: Chant) -> Tune;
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

pub struct Metre {
    pub beats: u32,
    pub unit: u32,
}
impl Metre {
    pub fn new(beats: u32, unit: u32) -> Metre;
}
impl Default for Metre;
