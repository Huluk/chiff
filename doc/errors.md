# Errors

Rendering returns `Result<_, chiff::Error>`: a sound that breaks a rule
is refused whole, before anything is rendered, never with a panic. This
page lists every variant: when it occurs, what its fields hold, an
example, and its code in the [C interface](c-interface.md#error-codes).
The variants' rustdoc and `Display` text say the same in short; the
message wording is for people and may change.

`Error` is `#[non_exhaustive]` and implements `std::error::Error` and
`Display`. Where a variant has `at`, it is the index of the step of a
run or the note of a chord at fault (its place in `steps` or `hz` as
given), `None` for a single note and for a run too long in all
(`InvalidSpread` also gives `None` for a chord's offsets as a whole,
`InvalidEmphasis` for a chord's values not one per note, `InvalidVowel`
for the voice's own vowel, within a run too).

## Order of checks

A sound is checked in a fixed order, and the first rule it breaks is the
error returned:

1. The instrument plays this kind of sound (`Unsupported`); on the
   organ, after its stops and registration (step 3).
2. The instrument's options: a flute's vibrato (`InvalidVibrato`); a
   harpsichord's registration (`InvalidRegistration`); a
   voice's, as in step 4.
3. The organ: its stops given (`MissingData`), then its registration
   (`InvalidRegistration`), then whether it plays the sound (a hit or a
   run of `OrganTouch::Articulated` is `Unsupported`),
   then the note, chord or run as below: a note's tongued onset
   (`Unsupported { .., Tongued }`) before its pitch, a run's slur or
   tongued step after that step's pitch and length
   (`Unsupported { .., Slur }` or `{ .., Tongued }`).
4. The voice: a chord or hit is `Unsupported` (step 1); its vibrato
   (`InvalidVibrato`), its singer (`InvalidSinger`), its vowel
   (`InvalidVowel`: formants given outside the box, then formants not
   rising as sung), its `approach_for` below 0 (`InvalidApproach`);
   then a note as below: a tongued onset (`Unsupported { .., Tongued }`),
   its pitch, its length; or a run: each step's phone in turn (for now a
   hum, or a vowel while the voice hums, is `Unsupported { .., Phone }`,
   another vowel `InvalidVowel` with `at`), then the run as below.
5. A note: a tongued onset is supported (`Unsupported { .., Tongued }`),
   then its pitch, its key, its length, its attack fraction, its emphasis
   (`InvalidEmphasis`, then `Unsupported { .., Emphasis }`).
6. A chord: each pitch in the order of `hz`, then its length, its
   accent (index, then boost), its emphasis (one per note, each in
   range, then supported), its spread.
7. A run: each step in turn, a note's pitch, its key, its length, its phone
   off a voice (`Unsupported { .., Phone }`), then its onset
   (`InvalidOnset`) or slur (`Unsupported { .., Slur }`), a rest's
   length; then the whole run's length, above 60 s an `InvalidLength`
   with `at: None`.
8. A hit: nothing more; it has no pitch or length to check.

`Part::track` checks a track and its session in this order
([the planner](planner.md)):

1. The session: its A4 (`InvalidA4`), its tuning (`InvalidTuning`);
   its rate is checked by `Session::new` (`InvalidSampleRate`).
2. The track's style on its instrument (`Unsupported`), before the
   events, which mean nothing without it; then a voice's options, as
   in step 4 above; then a harmony's tempo
   factor (`InvalidTempoFactor`).
3. Each event by its place in `events`: whether the style takes it
   (`InvalidEvent`), its start, gain and weight, its keys
   (`InvalidKey`), the level-1 checks of the sound it plays (of a
   natural onset where its join is not supported), their `at` naming
   the event, then what the planner cannot do with it
   (`Unsupported`): a note's join, a harmony's chord with an accent,
   a falling direction or offsets.
   What is wrong in the input comes first, then the data missing, then
   what is not supported. Then in a melody the notes by start, one
   starting before the one before it ends (`InvalidEvent`).
4. The track as a whole: the instrument's options (`InvalidVibrato`),
   then the track's own gain (`InvalidGain` with `at: None`).

## InvalidSampleRate

`InvalidSampleRate(rate)`: `Renderer::new` or `Session::new` with a
rate outside 8 000 to 192 000 Hz; or, within it, `Timeline::add` of a part
at another rate than the timeline's, `rate` the part's. Examples:
`Renderer::new(4000)`; a timeline at 44 100 Hz given a track of a session
at 48 000 Hz. C: `CHIFF_ERROR_INVALID_SAMPLE_RATE` (6).

## InvalidPitch

`InvalidPitch { hz, at }`: a pitch that is not finite, below 1 Hz, or
not below the highest pitch the instrument renders at the sample rate
(at most half the sample rate; see
[the table](instruments/README.md#highest-pitch)). `hz` is the pitch
given.

Examples at 48 000 Hz: `{ hz: 30000.0, at: None }`, a plain-tone note of
30 000 Hz; `{ hz: 10800.0, at: Some(1) }`, a harp chord's second note at
10 800 Hz. C: `CHIFF_ERROR_INVALID_PITCH` (7).

## InvalidLength

`InvalidLength { length, at }`: a length of 0 or less, or a note, a chord
or a run in all above 60 s. `length` is the length given.
Example: `{ length: Micros(0), at: Some(3) }`, a run's fourth step of
0 µs. C: `CHIFF_ERROR_INVALID_LENGTH` (8).

## InvalidOnset

`InvalidOnset { attack_fraction, at }`: a tongued onset whose
`attack_fraction` is not in (0, 1] ([onsets](articulation.md#onsets)).
Example: `Onset::Tongued { attack_fraction: 0.0 }`. C:
`CHIFF_ERROR_INVALID_ONSET` (9).

## AccentOutOfRange

`AccentOutOfRange { index, notes }`: an accent on a note the chord does
not have; `index` is the accent's, `notes` the chord's count. Examples:
`{ index: 5, notes: 3 }`, an accent on the sixth note of a three-note
chord; `{ index: 0, notes: 0 }`, an accent on a chord of no pitches. C:
`CHIFF_ERROR_ACCENT_OUT_OF_RANGE` (10).

## InvalidBoost

`InvalidBoost { boost_db }`: an accent's boost that is not finite, or
above 48 dB ([accents](articulation.md#accents)). Examples:
`Accent::new(0, f64::NAN)`, `Accent::new(0, 60.0)`. C:
`CHIFF_ERROR_INVALID_BOOST` (15).

## InvalidVibrato

`InvalidVibrato { vibrato }`: a flute's vibrato, a share of the one
recorded (`Flute::vibrato`), or a voice's, a share of its singer's
depth (`Voice::vibrato`), that is not from 0 to 1, NaN included.
Examples: `Flute::default().vibrato(1.5)`, `.vibrato(-0.1)`,
`.vibrato(f64::NAN)`. C: `CHIFF_ERROR_INVALID_VIBRATO` (16).

## InvalidSinger

`InvalidSinger { field }`: a voice's singer with a field outside the
box the voice is tested over (given with each field of `Singer`);
`field` names the first such field. Example:
`{ field: "breath" }`, `Voice::new(Singer::male().breath(4.0))`. C:
`CHIFF_ERROR_INVALID_SINGER` (18).

## InvalidVowel

`InvalidVowel { at }`: a voice's vowel whose formants given
(`VowelFormants`) lie outside 50 Hz to 10 kHz, or whose F1, F2 and F3
at the singer's formant and F2 scales do not rise by more than the
±3 % they wander by as sung (see `Singer::f2_scale`); `at: None` for
the voice's own vowel, `Some(i)` for the vowel of a run's step
(`StepNote::phone`). Examples: `VowelFormants::new(500.0, 20_000.0)`;
`VowelFormants::new(500.0, 1500.0).f3(1500.0)`; a woman's classical
`Vowel::I` at `f2_scale` 1.2. C: `CHIFF_ERROR_INVALID_VOWEL` (19).

What is refused depends on the singer, as every phone is judged as the
singer sings it, before F1 is raised to follow a high note, so a vowel
let through can still end with F1 above F2 on high notes (a woman's
classical `Vowel::U` and `Vowel::O` at `f2_scale` 0.7 from about C5).

## InvalidApproach

`InvalidApproach { approach }`: a voice's `approach_for` below 0;
`approach` is the length given. Example: `{ approach: Micros(-1) }`,
`Voice::new(Singer::male()).approach_for(Micros(-1))`. C:
`CHIFF_ERROR_INVALID_APPROACH` (20).

## InvalidSpread

`InvalidSpread { at }`: a chord whose notes would not all start within
it ([direction and spread](articulation.md#direction-and-spread)).

- `at: Some(i)`: the first note, in the order of `hz`, whose offset is
  negative or at or after the chord's length: an offset of
  `Spread::Offsets`, or of the roll `Spread::Natural` plays (a chord too
  short for its roll).
- `at: None`: offsets not one per note, or none of them 0.

Examples of `Some(2)`: offsets 0, 20, −10 ms; offsets 0, 20, 500 ms in a
chord 500 ms long; a harp chord of 220, 330 and 440 Hz rolled naturally
(rising), 60 ms long, whose third string would start at 67 ms. Examples
of `None`: two offsets for a three-note chord; offsets 10, 20, 30 ms
(none at 0); any offsets on a chord of no pitches. In a track, `at` is
the event's place, whichever of these it is. C:
`CHIFF_ERROR_INVALID_SPREAD` (11).

## InvalidEmphasis

`InvalidEmphasis { at }`: an [emphasis](articulation.md#emphasis) not
from −1 to 1, NaN included, or a chord's not one per note.

- `at: Some(i)`: the first note of a chord, in the order of `hz`, whose
  emphasis is out of range.
- `at: None`: a single note's; or a chord's values not one per note.

Examples: `None` for `Note::emphasis(1.5)` and for two values on a
three-note chord; `Some(2)` for 0, 0.5, 2 on one. In a track, `at` is the
event's place, whichever of these it is. C:
`CHIFF_ERROR_INVALID_EMPHASIS` (33).

## InvalidRegistration

`InvalidRegistration`: an organ or a harpsichord drawing no stops
([organ](instruments/organ.md),
[harpsichord](instruments/harpsichord.md)). Examples:
`Organ::default().registration(Registration::new(&[]))`,
`Harpsichord::default().registration(HarpsichordRegistration::new(&[]))`. C:
`CHIFF_ERROR_INVALID_REGISTRATION` (17).

## MissingData

`MissingData(set)`: the sound needs measured data (`set`, a `DataSet`)
that the renderer does not hold
([measured data](concepts.md#measured-data)). `DataSet::Organ`: an
organ sound on a renderer without the organ's stops of `chiff-organ`
(`Data::organ`). C: `CHIFF_ERROR_MISSING_DATA` (12).

## Unsupported

`Unsupported { instrument, what }`: the instrument cannot do this, or
this build does not render it. `instrument` is the `InstrumentKind`,
`what` the `Capability` asked for:

- `Note`: a note on an instrument this build does not render, or on
  the percussion (claves, metronome);
- `Run`: a run on an instrument without runs, e.g. the piano;
- `Chord`: a chord on an instrument without chords, e.g. the flute;
- `Tongued`: a tongued onset on an instrument without one, e.g. a
  guitar or an organ note;
- `Slur`: a slur on an instrument without slurs, e.g. the organ, or onto
  the same pitch, after a rest or on the first note of a run
  ([slurs](articulation.md#slurs-and-attacks));
- `Hit`: a hit or a track of `Style::Hits` on a pitched instrument, e.g.
  the piano, and `Hit::length_of` of one;
- `Phone`: a phone on a run's step (`StepNote::phone`) or a track's
  note (`TrackNote::phone`) of an instrument other than the voice, and
  for now `Phone::Hum` on a voice's step, or a vowel on a step of a
  voice that hums; in a melody the same but for a phone that is the
  voice's own;
- `Emphasis`: a valid emphasis other than 0 on an instrument without one,
  for now any but the piano and the guitar
  ([emphasis](articulation.md#emphasis));
- `Release`: a `Sound::Release` on the claves or the metronome, which
  hold no note.

- `Harmony`: a track of that style on the claves, the metronome or
  the voice; a chord event in it with an accent, a falling direction or
  explicit offsets;
- `Chord`: also a chord event in a track of `Style::Single` on the
  voice;
- `Run`: also a run on an organ of `OrganTouch::Articulated`;
- `Strums`: a track of strums on any instrument but the harp and the
  guitar, e.g. the piano;
- in a track, `Slur`, `Tongued` and `Run` for a note's join other than
  `Join::Auto` (`Join::Onset(Onset::Natural)` gives `Run`, but on the
  organ, which plays it as `Auto`); a track on the claves or
  the metronome of a style but `Hits` gives its style's: `Note` (for `Single`),
  `Strums`, `Melody` or `Harmony`.

`Instrument::supports` tells beforehand, except for the two on a voice's
step or note (`supports(Capability::Phone)` is true for the voice). C:
`CHIFF_ERROR_UNSUPPORTED` (13).

## InvalidKey

`InvalidKey { key, at }`: a note's key above 127 (`Note::key`,
`StepNote::key`; unstable): `at: None` for a note, `Some(i)` for the
run's step at `i`. In planning, also a key no tuning tunes (below).
Example: `Note::new(Instrument::Organ(Organ::default()), 440.0,
Micros(1000)).key(128)`. C: `CHIFF_ERROR_INVALID_KEY` (21), for a JSON
key outside 0 to 127 refused when the request is read.

## Errors of planning

In the C interface: `CHIFF_ERROR_INVALID_A4` (22) to
`CHIFF_ERROR_INVALID_EVENT` (27), `CHIFF_ERROR_INVALID_TEMPO_FACTOR`
(30), and `InvalidKey`'s 21.

- `InvalidA4(hz)`: the session's A4, or the one given to
  `TuningTable::hz` or `TuningTable::cents`, outside 220 to 880 Hz
  (historical pitches included).
- `InvalidKey { key, at }`: a key above 127, one a Scala keyboard
  map leaves out, or one the table tunes to no finite Hz above 0 (a
  Scala scale of huge cents); `at: None` from `TuningTable::hz` and
  `TuningTable::cents`.
- `InvalidTuning { line, what }`: a Scala text `TuningTable::scala`
  cannot read, at its `line` from 1 (the line after the last where
  something is missing); an offset of `TuningTable::twelve` not finite,
  at its place (1 for C). `what` says what is wrong, for people, e.g.
  `"scl: not a pitch"`, `"kbm: reference key not mapped"`.
- `InvalidStart { start, at }`: an event starting before 0.
- `InvalidGain { gain_db, at }`: an event's gain (`at: Some`) or the
  track's (`None`) not finite or above 48 dB.
- `InvalidWeight { weight, at }`: a metric weight outside 0 to 1.
- `InvalidEvent { at }`: an event the style does not take: a second
  event in `Single`; a chord in a melody; a note of a melody that
  starts before the one before it (by start) ends; a hit in any style but
  `Hits`, or anything else in that one.
- `InvalidTempoFactor { tempo_factor }`: a harmony's
  `Track::tempo_factor` not finite or not above 0.

## Errors of the timeline

In the C interface `CHIFF_ERROR_INVALID_AUDIO` (32), `CHIFF_ERROR_INVALID_PAN`
(37), `CHIFF_ERROR_INVALID_STEREO` (38) and the codes of the others.

- `InvalidAudio { at }`: from `Part::audio`, the sample at `at` is NaN or
  an infinity.
- From `Timeline::add`, `at` the number of parts added before:
  `InvalidSampleRate` ([above](#invalidsamplerate)), `InvalidStart` for a
  part starting before 0, `InvalidGain` for a gain not finite or above
  48 dB, `InvalidPan { pan, at }` for a pan not in −1..=1.
- `InvalidStereo { level_db, delay }`: from `Timeline::stereo`, a level not in
  0 to 48 dB or a delay not in 0 to 10 ms.

## Errors of a tune

`chords` of `chiff::arrange` ([chords for a tune](planner.md#chords-for-a-tune))
returns its own `TuneError`, the first it finds, in this order. In the C
interface all are `CHIFF_ERROR_INVALID_TUNE` (34), with a message that says which.
The longest tune is 100 000 quarter notes; `at` is a place in the list named.

- `Quarter { quarter }`: not a multiple of 4 from 4 to 2^20.
- `Note { at }`: a note before tick 0 or before the end of the one before it, of
  a length below 0, or past the longest tune.
- `End { end }`: before the end of the last note, or past the longest tune.
- `Downbeat { downbeat }`: further from tick 0 than the longest tune.
- `MetreChange { at }`: before tick 0 or the change before it, or past the
  longest tune.
- `Caesura { at }`: a start or a length below 0 or past the longest tune.

The last three are not looked at for chant. A metre whose bar is not in whole
ticks is no error: the first then counts as 4/4, a change as none.

## Errors of a hand

`left_hand`, `right_hand`, `right_hand_in`, `harmonize` and `guess_key` of `chiff::arrange` ([left
hand](planner.md#left-hand)) return its `HandError`. In the C interface all are
`CHIFF_ERROR_INVALID_HAND` (36), with a message that says which hand and why,
also for a track that asks for one. `at` is a place among the track's events.

- `Instrument`: a hand on another instrument than the piano, the harpsichord,
  the organ and the harp; `right_hand` on another than the piano.
  The chords and the key are found for any.
- `Style`: neither a melody nor a harmony; for a right hand also a harmony
  without a lead.
- `LowerHand { at }`: a note of the lower hand, which the track then has
  already.
- `Event { at }`: a hit, or a note or a chord that starts before 0 or has no
  length.
- `Bars`: not as `Bars` says: fewer than two starts, one before 0 or not after
  the one before it, beats not 1 to 16, a division not 1 to 4; to find chords
  or a key in, also more than 100 000 quarter notes.
- `NoNotes`: from `guess_key` alone, no note in the bars.

A track without a note or a chord in the bars is no error; it stays as it is.
