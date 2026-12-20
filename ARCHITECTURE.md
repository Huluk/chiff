# chiff: architecture

How chiff is built: its two levels, the public API of the first, how
notes are joined, and what lies inside. The first version is not
released yet; this describes what it is being built to.

## In short

- **Two public levels.** Level 1, *sounds*: one sound rendered whole by
  one instrument from a typed, instrument-specific configuration, an
  exact pitch in Hz, a length and a seed; a few instruments also join
  notes (a run of steps) or play a chord as one gesture. Level 2,
  *parts and timeline*: performers' notes over time, tuned by a table,
  planned into level-1 sounds with cache keys and mixed block by block
  on demand. Level 1 comes first; level 2 is built on top of it later.
- **First version**: strings and winds, plus the plain tone: piano,
  harp, harpsichord, guitar, flute, clarinet, plain tone. Organ, voices and
  percussion come in later versions.
- **Onsets are explicit**: every step of a run says whether it starts
  with a new attack or joins the one before without one; the default
  chooses by the steps' pitches, lengths and gaps (§3).
- **No tuning at level 1**: pitches are Hz.
- **Data passed in, never global**: measured data published in a
  package of its own (from the organ on, `chiff-organ`) is a value the
  caller hands to the renderer.
- **Deterministic**: bit for bit within one build and target, within
  2^-20 across targets (§2); times are integer microseconds; no I/O,
  threads or global state.

## 1. What chiff is

### Two levels
| | Level 1: sounds | Level 2: parts and timeline |
|---|---|---|
| Takes | an instrument configuration, Hz, length, seed; steps of a run or notes of a chord | performers, events in µs with MIDI keys, a tuning table, A4 |
| Gives | one sound at note loudness, f32, whole | the distinct sounds a part needs, each with a key; a mixer pulled block by block |
| State | a `Renderer` holds the sample rate, data references and work buffers | `Session` (sample rate, A4, tuning), immutable `Part`s, `Timeline` |
| When | first version | later |

- *Why level 1 first*: it holds the costly, instrument-specific
  synthesis; each sound can be checked on its own. Level 2 holds the
  rules of when notes start and end, built once the sounds under it
  are right.
- *Why runs at level 1*: a slurred wind note is shaped by the note
  before it; a caller with pitches and lengths alone (a CLI, Python)
  can ask for a slurred phrase without level 2.
- *Rejected: one note only at level 1*: slurs could not be asked for.
  *Rejected: level 2 only*: a caller with Hz and lengths would need a
  tuning table and MIDI numbers for one sound. *Rejected: a whole song
  as a unit*: it invites rendering a song ahead; level 2 renders only
  distinct sounds and mixes on demand.

### Why whole sounds
Every model sets its sound to a loudness measured over the whole sound
and shapes its fades by its length, so a sound is rendered whole before
its first sample is played. A live note-on/note-off mode would need a
new kind of model; not offered.

## 2. Public API (level 1)

Conventions, for every public type but `Micros` (a plain newtype whose
field is the value): `#[non_exhaustive]` (enums: new
variants; structs: new fields), so nothing is built by a struct literal
outside chiff; structs are built by a constructor taking what is
required plus chained setters for the rest, their fields public for
reading. All derive `Debug`, `Clone`, `PartialEq`; the enums without
fields also `Copy`, `Eq`, `Hash`. Version 0.x.

```rust
/// A time in whole microseconds. Copy, Eq, Ord, Hash, Debug.
pub struct Micros(pub i64);
impl Micros {
    pub fn from_millis(ms: i64) -> Micros;              // saturating
    /// Rounded to the nearest µs (halves away from 0), saturating at the
    /// ends of the range; NaN and the infinities fail, as Dart throws.
    pub fn from_secs_f64(s: f64) -> Result<Micros, NotFinite>;
}
/// A time given as NaN or an infinity. Error, Display.
pub struct NotFinite;
impl TryFrom<Micros> for core::time::Duration;         // negative fails
impl TryFrom<core::time::Duration> for Micros;         // fails above i64::MAX µs

/// Renders sounds at one sample rate. Holds its work buffers, so
/// rendering takes &mut self; clone one per thread (cheap: the buffers
/// are not copied).
pub struct Renderer { /* private */ }
impl Renderer {
    pub fn new(sample_rate: u32) -> Result<Renderer, Error>;   // 8_000..=192_000
    pub fn with_data(self, data: Data) -> Renderer;
    pub fn sample_rate(&self) -> u32;
    pub fn render(&mut self, sound: &Sound) -> Result<Samples, Error>;
    /// Appends the sound to out; returns how many samples it appended.
    /// On error, out is as before.
    pub fn render_into(&mut self, sound: &Sound, out: &mut Vec<f32>) -> Result<usize, Error>;
}

/// Measured data from data packages, compiled into them, so 'static.
/// Empty in the first version; each later package adds an optional
/// field and a setter (e.g. the organ's stops).
#[derive(Default)]
pub struct Data { /* private */ }

/// One mono sound at note loudness: −16 LUFS over its loudest 400 ms,
/// peak at most 0.89 (−1 dBFS). Level 1 has no dynamics: every sound
/// comes at this loudness, the caller applies its own gain. As long as
/// asked, longer by the instrument's breath tail where it has one (the
/// flute's 70 ms).
pub struct Samples { pub sample_rate: u32, pub samples: Vec<f32> }

pub enum Sound {
    Note(Note),     // one note
    Run(Run),       // notes one after another, joined or not (flute, clarinet)
    Chord(Chord),   // notes at once as one gesture (guitar strum, harp roll)
}

/// length: how long the note is held; see "A note's length" in §2.
pub struct Note { pub instrument: Instrument, pub hz: f64, pub length: Micros,
                  pub seed: u64, pub onset: Onset }
impl Note {
    pub fn new(instrument: Instrument, hz: f64, length: Micros) -> Note;
    pub fn seed(self, seed: u64) -> Note;              // default 0
    pub fn onset(self, onset: Onset) -> Note;          // default Onset::Natural
}

pub enum Onset {
    /// The instrument's own attack, as an isolated note starts.
    Natural,
    /// A tongued, lighter attack (flute, clarinet): it rises in this
    /// fraction of the instrument's own attack time, 0 < fraction ≤ 1.
    /// Smaller is quicker; 1 is the same as Natural.
    Tongued { attack_fraction: f64 },
}

pub struct Run { pub instrument: Instrument, pub steps: Vec<Step>, pub seed: u64 }
impl Run {
    pub fn new(instrument: Instrument, steps: Vec<Step>) -> Run;   // flute or clarinet
    pub fn seed(self, seed: u64) -> Run;
}
pub enum Step {
    Note(StepNote),
    Rest(Micros),   // silence; the only way a gap between notes is written
}
pub struct StepNote { pub hz: f64, pub length: Micros, pub join: Join }
impl Step {
    /// A note sounding from its start to the next step's start.
    pub fn note(hz: f64, length: Micros) -> Step;      // join: Join::Auto
    pub fn joined(hz: f64, length: Micros, join: Join) -> Step;
    pub fn rest(length: Micros) -> Step;
}
pub enum Join {
    /// Chosen by the rule of §3 from the pitches, lengths and rests.
    Auto,
    /// No new attack: crossfades from the note right before (another
    /// pitch, no rest between).
    Slur,
    /// A new attack of this kind.
    Onset(Onset),
}

pub struct Chord { pub instrument: Instrument, pub hz: Vec<f64>, pub length: Micros,
                   pub accent: Option<Accent>, pub direction: Direction, pub spread: Spread,
                   pub seed: u64 }
impl Chord {
    /// Guitar (strummed) or harp (rolled); the length runs from the first
    /// string's start. hz in any order: the notes sound by pitch, equal
    /// pitches in their order in hz in a rising roll, in reverse in a
    /// falling one; the accent's index and the offsets of
    /// Spread::Offsets name notes by their place in hz and travel with
    /// their pitch.
    pub fn new(instrument: Instrument, hz: Vec<f64>, length: Micros) -> Chord;
    pub fn accent(self, accent: Accent) -> Chord;      // default none
    pub fn direction(self, direction: Direction) -> Chord; // default Rising
    pub fn spread(self, spread: Spread) -> Chord;      // default Spread::Natural
    pub fn seed(self, seed: u64) -> Chord;
    /// The offsets Spread::Natural plays for these notes, direction and
    /// seed, exactly: one per note in the order of hz as given, each
    /// timed by its note's place in pitch order; a start for a caller's
    /// own Spread::Offsets.
    pub fn natural_offsets(instrument: &Instrument, hz: &[f64], direction: Direction,
                           seed: u64) -> Result<Vec<Micros>, Error>;
}
/// One note of the chord brought out: hz[index] (its place in hz as
/// given), boost_db louder; every note equal in pitch to it gets the
/// boost too. boost_db finite and at most 48 dB; any finite cut allowed.
pub struct Accent { pub index: usize, pub boost_db: f64 }
impl Accent {
    pub fn new(index: usize, boost_db: f64) -> Accent;
}
/// The order Spread::Natural sounds the notes in, by pitch, on guitar
/// and harp alike: Rising from the lowest note (the guitar's
/// down-stroke, the harp's usual roll), Falling from the highest (an
/// up-stroke; on the harp the fitted rising roll's timing mirrored).
/// Under Spread::Offsets it has no effect.
pub enum Direction { Rising, Falling }
/// When each note of a chord starts.
pub enum Spread {
    /// The instrument's own timing for the direction: the guitar's
    /// down- and up-strokes as fitted, the harp's rising roll as fitted
    /// and its falling roll mirrored.
    /// Every note must start before the chord's length, as with Offsets:
    /// a chord too short for its roll is InvalidSpread at the first note,
    /// in the order of hz, that would start at or after it.
    Natural,
    /// Each note's start, one per note in the order of the chord's hz
    /// as given (offset i is hz[i]'s, as the accent's index); the
    /// smallest 0, none negative, each less than the chord's length.
    Offsets(Vec<Micros>),
}

pub enum Instrument {
    PlainTone(PlainTone),       // a plain tone: six harmonics falling as 1/n
    Piano(Piano),
    Harp(Harp),
    Harpsichord(Harpsichord),
    Guitar(Guitar),
    Flute(Flute),
    Clarinet(Clarinet),
}
// PlainTone, Piano, Harp, Harpsichord, Clarinet: no options yet; Default.
pub struct Flute { pub sound: FluteSound }          // Default: Blend; setter sound()
pub enum FluteSound {
    Blend,              // the default: the kinds blended by pitch, as fitted
    Only(FluteKind),    // every note played by this kind alone, whatever its pitch
}
pub enum FluteKind { Bass, Alto, Concert, Piccolo }
impl FluteKind {
    /// Lowest to highest note as MIDI note numbers (60 is C4, 69 is
    /// A4 = 440 Hz) of the recordings the kind was fitted to: bass C3–B4,
    /// alto G3–B4, concert B3–B6, piccolo D5–A♯7; for a caller choosing a
    /// kind per note.
    pub fn range(self) -> RangeInclusive<u8>;
}
pub struct Guitar { pub strings: GuitarStrings, pub attack: Option<GuitarAttack> }
// Default: Steel, None (pick on steel, finger on nylon); setters strings(), attack()
pub enum GuitarStrings { Steel, Nylon }
pub enum GuitarAttack { Pick, Finger }
impl Instrument {
    pub fn kind(&self) -> InstrumentKind;               // the variant without options
    pub fn supports(&self, what: Capability) -> bool;
}

/// Implements std::error::Error and Display. at: the step of a run or
/// the note of a chord at fault, None for a single note.
pub enum Error {
    InvalidSampleRate(u32),                        // outside 8 000..=192 000
    InvalidPitch { hz: f64, at: Option<usize> },   // not finite, < 1 Hz, ≥ the
                                                   // model's limit (≤ half
                                                   // the rate)
    InvalidLength { length: Micros, at: Option<usize> }, // ≤ 0, a note or chord
                                                   // above 20 s, a run above
                                                   // 60 s in all
    InvalidOnset { attack_fraction: f64, at: Option<usize> }, // not in (0, 1]
    AccentOutOfRange { index: usize, notes: usize },
    InvalidBoost { boost_db: f64 },                // not finite, or above 48 dB
    InvalidSpread { at: Option<usize> },           // at the first note whose
                                                   // offset (given, or the
                                                   // natural roll's) is negative
                                                   // or not before the length;
                                                   // None: not one per note, or
                                                   // none of them 0
    MissingData(DataSet),
    Unsupported { instrument: InstrumentKind, what: Capability },
}
pub enum DataSet {}         // none yet; the organ adds the first
pub enum Capability {
    Note,   // only during the port, while some instruments render nothing;
            // removed before the first release
    Run, Chord, Tongued, Slur,
}

/// Revision of each model: raised whenever its output changes, so that
/// sounds kept by a caller are keyed by it. 1 for every instrument once
/// ported; 0 until then, during the port only.
pub fn revision(instrument: InstrumentKind) -> u32;
```

The errors, one example each:
- `InvalidSampleRate(4000)`: `Renderer::new(4000)`.
- `InvalidPitch { hz: 30000.0, at: None }`: a note of 30 000 Hz at 48 000;
  `{ hz: 10800.0, at: Some(1) }`: a harp chord's second note at 10 800 Hz
  at 48 000.
- `InvalidLength { length: Micros(0), at: Some(3) }`: a run's fourth step of 0 µs.
- `InvalidOnset { attack_fraction: 0.0, .. }`: `Tongued { attack_fraction: 0.0 }`.
- `AccentOutOfRange { index: 5, notes: 3 }`: an accent on the sixth note
  of a three-note chord; `{ index: 0, notes: 0 }`: an accent on a chord
  of no pitches.
- `InvalidBoost { boost_db: f64::NAN }`: `Accent::new(0, f64::NAN)`;
  `{ boost_db: 60.0 }`: `Accent::new(0, 60.0)`.
- `InvalidSpread { at: Some(2) }`: offsets 0, 20, −10 ms, or 0, 20, 500
  ms in a chord 500 ms long, or a harp chord of 220, 330, 440 Hz rolled
  naturally (rising), 60 ms long: its third string would start at 67 ms;
  `{ at: None }`: two offsets for a
  three-note chord, or 10, 20, 30 ms (none at 0), or any offsets on a
  chord of no pitches.
- `MissingData(..)`: none in the first version; later, e.g., an organ
  stop asked for without the organ's data package.
- `Unsupported { Piano, Run }`: a run on the piano; `{ Flute, Chord }`: a
  chord on the flute; `{ Guitar, Tongued }`: a tongued onset on a guitar
  note; `{ Flute, Slur }`: a slur onto the same pitch.

Determinism:
- the same chiff build, target and input give the same samples, bit
  for bit;
- across targets (another OS or CPU), within 2^-20 (−120 dBFS) at
  every sample, as libm may differ by an ulp;
- across chiff versions nothing is promised; `revision(kind)` changes
  with a model's output and belongs in any cache key.
The seed varies a sound's random parts (breath, flutter, noise,
strum unevenness); they also depend on the pitch, so two pitches with
one seed still differ; a model without random parts ignores it. The
harp is one: its roll's unevenness is fixed by place, and the rustle of
its strings depends on the pitch alone.

Highest pitch: each model states, in its instrument's rustdoc, the
pitch from which it cannot render at a given sample rate, at most half
the sample rate; a pitch at or above it is `InvalidPitch`, never a
panic. The renderer's pitch check has one arm per instrument, each
giving its model's limit. The plain tone renders below half the sample
rate. The harp renders below 0.45 of the rate it renders at (half the
sample rate for even rates from 32 kHz, else the sample rate), as its
strings keep no partial above that: below 9 922.5 Hz at 44.1 kHz,
10 800 Hz at 48 kHz. Tontreffer throws there. An instrument not ported
yet is held to half the sample rate until its model states its limit.

Design choices:
- **Hz, not MIDI**; where a model's fitted values depend on the note
  (the flute's blend of kinds, the strings' fitted curves), they are
  read at the Hz's place on an equal-tempered scale with A4 = 440 Hz,
  fractions included, so a sound depends on its Hz alone.
- **Tongued attack as a fraction of the instrument's own attack time**:
  the quantity the models use and that was measured.
- **Silence is a sound**: a run of rests only and a chord of no pitches
  render silence of their length, and a run of no steps silence of
  length 0 (no samples), so a caller needs no case of its own for them;
  an accent or offsets on a chord of no pitches still fail.
- **A note's length is how long it is held** (owner): its key down,
  its string left to ring, its breath blown. The sound rings past it by
  the instrument's release where it has one, and the samples are longer
  by that tail. Only the flute's breath has one; every other
  instrument ends at the length, its sound faded out within it (ported
  instruments as rendered, the others as Tontreffer renders them):

  | Instrument | At the end of its length |
  |---|---|
  | Plain tone | ends at the length: a 20 ms raised-cosine fade within it |
  | Harp | ends at the length (one sample short where the count at half the rate is odd): the ringing strings faded over 80 ms within it |
  | Guitar | ends at the length, as the harp: 80 ms fade within it |
  | Piano | ends at the length: the ringing strings faded over 80 ms within it |
  | Harpsichord | ends at the length: 80 ms fade within it |
  | Clarinet | ends at the length: 60 ms fade within it, its breath too |
  | Flute | the tone ends at the length, faded over 80 ms within it; its breath fades from there to 70 ms past the length, so its samples are 70 ms longer |
- **Runs only on flute and clarinet**; **chords only as the guitar's
  strum and the harp's roll**. Every piano, harp, harpsichord, guitar
  and plain-tone note starts with its own attack; how such notes join
  (overlap, repeats) is when the one before ends: level 2.
- **Accent boost at most 48 dB** (proposed, for the owner to confirm):
  four times the largest boost Tontreffer offers, its chord help boost
  of 2 to 12 dB (default 6); its percussion accents are 3 to 5 dB. The
  sound comes at note loudness, so a boost only shifts the balance: at
  48 dB the other notes lie that far below the accented one, inaudible
  beside it, and a larger value is a caller's mistake rather than a
  balance. Below, any finite value is allowed: a cut, down to silencing
  the note (a chord of that pitch alone is then silence). This also
  keeps the gain finite (it overflowed above about 6165 dB).
- **No dynamics at level 1**: sounds come at note loudness; a later
  version may add `Note::dynamic(..)` for dynamics that change timbre.
- **Kept out of the public API**: the organ, voices and percussion
  (later versions); rendering only the start of a long tongued note (a
  caching detail); the wobble bass.
- **No per-instrument compile features for now**: one small library,
  and a feature matrix to test for little size gain; additive,
  default-on features can be added later without breaking anyone.

## 3. Onsets in a run

A note of a run either starts with an attack or takes over from the
note before without one:

| | Attack (`Onset`) | No attack (`Slur`) |
|---|---|---|
| What it sounds like | the note speaks anew; tongued, it rises quicker and lighter than an isolated note | the note before fades out as this one fades in, crossfades fitted per register, at most 0.4 of either note |
| `Join::Auto` chooses it | the first note; after a rest longer than 15 ms; a repeated pitch; where neither note is shorter than 120 ms | another pitch, no rest or one of at most 15 ms between, and one of the two notes shorter than 120 ms |

Gaps exist only as `Rest` steps: a note sounds until the next step
starts. `Auto`'s tongued fraction: a note following another closely
(no rest, or rests shorter than 250 ms in all, and not slurred) rises
in 0.3 or 0.45 of the flute's own attack time (clarinet 0.4); a note
starting a phrase (the first, or after rests of 250 ms or more) in 0.3,
0.55 or the whole (clarinet 0.4, 0.63, 1): of these, the one nearest
half the note's length divided by the attack time, on a log scale. An
explicit `Slur` or `Onset(..)` on a step overrides `Auto`; a slur onto the
same pitch, after a rest or on the first note is
`Unsupported { .., Slur }`.

## 4. Level 2: parts and timeline (planned)

- `Session`: sample rate, A4 and the current tuning table; `retune`
  between parts. Pitches as MIDI keys, or an exact MIDI number and cents
  for a pitch off the table.
- `Part`: one performer's events (start and length in µs, metric weight,
  strum stroke, emphasis) in one of four textures with their own rules
  for when notes start and end: one note or chord alone; a line (one
  note after another: repeats, overlaps, organ touch, rests, accents);
  voices (overlapping notes grouped into chords, melody over harmony,
  two hands); strums.
- `Part::layers()` lists the distinct level-1 sounds with stable keys;
  the caller renders or fetches them; `Part::mixer(layers)` is pulled by
  `fill(&mut [f32])` and never allocates. A `Timeline` adds parts at
  offsets and holds peaks to −1 dBFS by a 1 ms look-ahead rule, the same
  to the bit from any start.
- Mid-stream changes: sample rate or A4, a new session; tuning,
  `retune`; instrument or style, a new part; tempo stays with the caller
  (events in µs); dynamics per event, per part and per timeline entry.
- Rejected: times as f64 seconds (sample positions would depend on
  rounding); a cache inside chiff (state and I/O; callers keep layers
  by key).

### Later versions
Besides the organ, voices and percussion, a later version adds
*emphasis* to notes and to each note of a chord: a value from −1 to 1,
0 the sound as it is now, that changes the timbre (brightness,
sharpness of the attack, tightness of a strum) and never the level. It
stays separate from the chord's accent in dB, which is gain alone; a
caller that wants a stressed beat combines the two.

## 5. Inside

```rust
pub(crate) trait Model {
    fn render(&self, sound: &Sound, rate: u32, data: &Data, scratch: &mut Scratch,
              out: &mut Vec<f32>) -> Result<usize, Error>;
    fn attack(&self, hz: f64) -> Option<Micros>;   // for Auto's tongued fraction
}
```
- Internal trait, closed public `Instrument` enum: filters and the random
  generator do not become API; the trait is opened only for a real
  outside model.
- **Data passed, not global**: when the organ comes, its model is in
  `chiff` (MIT) and `chiff-organ` exports its measured stops as a value
  of a type defined in `chiff`, handed in through `Data`; asking for a
  stop without it is `MissingData`. `chiff` never depends on
  `chiff-organ`. Every later data package works the same way.
- Shared pieces: a seeded multiply-with-carry random generator, a
  `math` module (one wrapper per libm call, so a compiler rewrite can be
  blocked in one place), time (`samples_for` = µs × rate ÷ 10^6,
  truncated), biquad filters, loudness (K-weighted, gated), fades and
  finishing, noise, curves.
- Layout of `crates/chiff/src`: `instrument.rs` holds the public
  `Instrument`, `instrument/<name>/` each model with its fitted
  constants and its tests; `synth/` holds the engines (`additive`, `plucked`,
  `modal_string`, `filters`, `loudness`, `curve`). Code goes into
  `synth/` only once a second instrument uses it.
- Numbers: f64 for arithmetic, f32 at stated rounding points (each
  sound's samples, each mixer output); no fused multiply-add;
  insertion-ordered maps where order reaches the output.
- No I/O, no threads, no global or lazy state; callers render in
  parallel, one `Renderer` (and so one `Scratch`) each.

## 6. Fitted numbers

**Small tables as Rust constants, large data as files read by
`build.rs`.** A model's few fitted curves (the harp's strings: a dozen
points each) are `const` items in its source, each doc comment naming
the recordings it was fitted to. Large measured data (the organ's
stops) is a TSV under `crates/<crate>/data/` with shortest round-trip
decimal digits, headed by source, authors, licence, URL and the tool
that wrote it; `build.rs` turns it into `const` arrays. Formulas stay
code. Credits: every source of either kind has an entry in its crate's
`CREDITS.md`, naming the file it went into; `chiff::credits()`
(planned) returns them, the data files' headers collected by
`build.rs`, and a test checks `CREDITS.md` against them. Why: a dozen
points read best beside the model that uses them; for large data the
licence boundary is a folder (`chiff-organ/data/` is CC BY-SA 4.0),
fit tools in any language write a file and parsing is correctly
rounded. Rejected: reading files at run time (I/O).

## 7. Bindings and tests

- **C ABI** in `crates/chiff-c` (cdylib + staticlib): `chiff_render(json,
  rate, data*, out*)`, the `Sound` as JSON (serde only in this crate), f32
  out, header written by hand. It returns 0 or an error code, one per
  kind of `Error` and per failure of the C layer, numbered in `chiff.h`
  and fixed from the first release; `chiff_last_error(buf, cap)` copies
  the calling thread's last message into the caller's buffer and returns
  its whole length as `size_t` (a successful call leaves the message
  empty). The JSON is described below.
  `chiff` itself has no dependencies and no `unsafe`. Language bindings
  (Python, JS, a CLI) wrap the Rust API or the C ABI later.
- **Tests**: unit tests per shared piece; golden sounds per instrument
  compared at 2^-20 (−120 dBFS), as libm may differ by an ulp across
  platforms; `cargo fmt --check`, clippy, `cargo deny check licenses`.

The header `crates/chiff-c/include/chiff.h` is written by hand. A test
checks it against the Rust code: every error code the header defines is
in the Rust list under the same name and number, and every code in the
list is defined in the header. When the C surface grows, cbindgen can
write the header instead: run by hand, a dependency of no crate, with a
CI step that regenerates the header and fails on any difference from
the one checked in.

### The C request (JSON)

`chiff_render` reads one `Sound` as UTF-8 JSON: the Rust types of §2 in
serde's externally tagged form, every name in snake_case (fields and
enum variants alike). An enum value is an object of one key, the
variant, holding its content (`{"note": {...}}`); a variant without
content is a string (`"rising"`). Unknown fields, unknown variants and
duplicate fields are refused (`CHIFF_ERROR_BAD_JSON`); fields may come
in any order. Whether the C interface keeps JSON or moves to builder
functions (`chiff_note_new`, setters) is decided before `chiff-c` is
first released, and fixed from then on; until then it is
`publish = false`.

The grammar; `field?` may be left out and takes the default after
`=`; `| null` marks the fields that also take `null` for none:

```text
sound      = {"note": note} | {"run": run} | {"chord": chord}
note       = {"instrument": instrument, "hz": number, "length": micros,
              "seed"?: u64 = 0, "onset"?: onset = "natural"}
onset      = "natural" | {"tongued": {"attack_fraction": number}}
run        = {"instrument": instrument, "steps": [step, ...],
              "seed"?: u64 = 0}
step       = {"note": {"hz": number, "length": micros, "join"?: join = "auto"}}
           | {"rest": micros}
join       = "auto" | "slur" | {"onset": onset}
chord      = {"instrument": instrument, "hz": [number, ...], "length": micros,
              "accent"?: accent | null = null,
              "direction"?: direction = "rising",
              "spread"?: spread = "natural", "seed"?: u64 = 0}
accent     = {"index": u64, "boost_db": number}
direction  = "rising" | "falling"
spread     = "natural" | {"offsets": [micros, ...]}
instrument = {"plain_tone": {}} | {"piano": {}} | {"harp": {}}
           | {"harpsichord": {}} | {"clarinet": {}}
           | {"guitar": {"strings"?: strings = "steel",
                         "attack"?: attack | null = null}}
           | {"flute": {"sound"?: flute_sound = "blend"}}
strings    = "steel" | "nylon"
attack     = "pick" | "finger"
flute_sound = "blend" | {"only": flute_kind}
flute_kind = "bass" | "alto" | "concert" | "piccolo"
micros     = an integer: whole microseconds (i64)
number     = a JSON number, read to the nearest f64 (exact round trip)
u64        = an integer from 0 to 2^64 - 1
```

Grammar notes:

- The instrument key is `plain_tone`, as the Rust type `PlainTone`
  snake_cased.
- A flute without `"sound"` (`{"flute": {}}`) means `"blend"`. An
  explicit `"sound": null` is refused (`CHIFF_ERROR_BAD_JSON`): the
  field has no "none", so `flute_sound` is not marked `| null`.

Examples, one per kind of sound (a test parses them, so they stay in
step with `crates/chiff-c/src/request.rs`). A tongued flute note:

```json
{"note": {"instrument": {"flute": {"sound": {"only": "alto"}}}, "hz": 440.0,
          "length": 500000, "seed": 7,
          "onset": {"tongued": {"attack_fraction": 0.5}}}}
```

A clarinet run: a note, a rest, a slurred note, a note with a new
attack:

```json
{"run": {"instrument": {"clarinet": {}}, "seed": 1, "steps": [
  {"note": {"hz": 220.0, "length": 250000}},
  {"rest": 50000},
  {"note": {"hz": 246.94, "length": 250000, "join": "slur"}},
  {"note": {"hz": 261.63, "length": 500000,
            "join": {"onset": "natural"}}}]}}
```

A falling strum on nylon strings, the top note brought out, each
string's start given:

```json
{"chord": {"instrument": {"guitar": {"strings": "nylon", "attack": "finger"}},
           "hz": [98.0, 146.83, 196.0], "length": 2000000,
           "accent": {"index": 2, "boost_db": 3.0}, "direction": "falling",
           "spread": {"offsets": [40000, 20000, 0]}}}
```
