# C interface

`crates/chiff-c` builds chiff as a static and a dynamic library with the
header `crates/chiff-c/include/chiff.h`. A sound is passed as JSON; the
samples come back as f32 in a buffer chiff owns until it is freed.
`chiff` itself has no dependencies and no `unsafe`; serde and the C
layer live in this crate alone. The crate is `publish = false` until its
first release; the licences its libraries carry are in its
[README](../crates/chiff-c/README.md).

## Functions

- `int chiff_render(const char *json, uint32_t sample_rate, const
  ChiffData *data, ChiffSamples *out)`: renders the sound described by
  `json` at `sample_rate` into `out`. Returns `CHIFF_OK` (0) or an
  [error code](#error-codes). `data` is `NULL` or
  `chiff_organ_data()`, the organ's stops.
- `size_t chiff_last_error(char *buf, size_t cap)`: copies the calling
  thread's last error message into `buf` and returns the message's whole
  length.
- `void chiff_free(ChiffSamples *samples)`: frees what `chiff_render`
  put into `samples`.
- `const ChiffData *chiff_organ_data(void)`: the organ's stops of
  [`chiff-organ`](../crates/chiff-organ/README.md), static, never freed;
  `NULL` unless `chiff-c` is built with its cargo feature `organ`, off
  by default. The symbol is there in every build. Using it means
  crediting the sources and sharing the data under CC BY-SA 4.0
  ([its credits](../crates/chiff-organ/CREDITS.md)).
- [Sessions and tracks](#sessions-and-tracks): `chiff_session_new`,
  `chiff_session_free`.
- [Rubato](#rubato): `chiff_rubato_new`, `chiff_rubato_at`,
  `chiff_rubato_free`.
- [The timeline](#the-timeline): `chiff_audio_…`, `chiff_timeline_…` and `chiff_mixer_…`.
- [The arrangement](#the-arrangement): `chiff_arrange_left_hand`, `chiff_arrange_right_hand`,
  `chiff_arrange_ornaments`, `chiff_arrange_chords`, `chiff_arrange_downbeat`, `chiff_arrange_free`.
- [MIDI files](#midi-files): `chiff_midi_read`, `chiff_midi_free`.

## Ownership

- `json` is the caller's: NUL-terminated UTF-8, unchanged during the
  call, not kept after it.
- `out` is the caller's `ChiffSamples`; `chiff_render` overwrites it,
  without freeing what it held. On success it holds the samples, which
  chiff owns until the caller passes `out` to `chiff_free`; a sound of
  no samples is held as none (`samples` `NULL`, `len` 0). On failure
  it holds none.
- A `ChiffSamples` whose `samples` is `NULL` holds none, whatever `len`
  holds; chiff sets `len` to 0 wherever it sets `samples` to `NULL`.
  `chiff_free` sets it to hold none, does nothing for `NULL` or one that
  holds none (reading only its `samples` field), and must get exactly
  what a successful `chiff_render` put there, not freed since.
- `buf` is the caller's buffer of `cap` bytes. The message is copied
  NUL-terminated and cut to at most `cap - 1` bytes at a character
  boundary; nothing is written if `buf` is `NULL` or `cap` is 0. The
  message is cut where the result is `cap` or more: call with `NULL` and
  0 to learn the size to allocate (result + 1).
- Every `chiff_render` sets the calling thread's last message: empty on
  success. Its wording is for people and may change; the codes are the
  contract.

## Error codes

0 is success; every other value names one kind of failure: one per
variant of [`chiff::Error`](errors.md) and one per failure of the C
layer. The numbers are fixed from the first release: a value keeps its
meaning, new kinds get new numbers. **Unstable**: 18 to 20, the voice's
([unstable](instruments/voice.md) while it is still being tuned),
21, the key's, 22 to 32, level 2's, 33, the emphasis's, 34, the tune's, 35,
MIDI's, 36, a hand's, and 37 and 38, a pan's and stereo's, until 0.1; their
numbers are reserved, but what they refuse may change in
any release.

| Code | Name | Meaning |
|---|---|---|
| 0 | `CHIFF_OK` | success |
| 1 | `CHIFF_ERROR_NULL_ARGUMENT` | `json`, `out` or another pointer a call needs is `NULL`: a handle, `samples`, `chiff_timeline_peak`'s `peak` |
| 2 | `CHIFF_ERROR_INVALID_DATA` | `data` is neither `NULL` nor `chiff_organ_data()` (it is not read) |
| 3 | `CHIFF_ERROR_INVALID_UTF8` | `json` is not UTF-8 |
| 4 | `CHIFF_ERROR_BAD_JSON` | not JSON, or not a request of the [shape below](#the-request) |
| 5 | `CHIFF_ERROR_PANIC` | chiff panicked: a bug |
| 6 | `CHIFF_ERROR_INVALID_SAMPLE_RATE` | [`InvalidSampleRate`](errors.md#invalidsamplerate) |
| 7 | `CHIFF_ERROR_INVALID_PITCH` | [`InvalidPitch`](errors.md#invalidpitch) |
| 8 | `CHIFF_ERROR_INVALID_LENGTH` | [`InvalidLength`](errors.md#invalidlength) |
| 9 | `CHIFF_ERROR_INVALID_ONSET` | [`InvalidOnset`](errors.md#invalidonset) |
| 10 | `CHIFF_ERROR_ACCENT_OUT_OF_RANGE` | [`AccentOutOfRange`](errors.md#accentoutofrange) |
| 11 | `CHIFF_ERROR_INVALID_SPREAD` | [`InvalidSpread`](errors.md#invalidspread) |
| 12 | `CHIFF_ERROR_MISSING_DATA` | [`MissingData`](errors.md#missingdata) |
| 13 | `CHIFF_ERROR_UNSUPPORTED` | [`Unsupported`](errors.md#unsupported) |
| 14 | `CHIFF_ERROR_OTHER` | an error of a newer chiff that this interface has no code for |
| 15 | `CHIFF_ERROR_INVALID_BOOST` | [`InvalidBoost`](errors.md#invalidboost) |
| 16 | `CHIFF_ERROR_INVALID_VIBRATO` | [`InvalidVibrato`](errors.md#invalidvibrato) |
| 17 | `CHIFF_ERROR_INVALID_REGISTRATION` | [`InvalidRegistration`](errors.md#invalidregistration) |
| 18 | `CHIFF_ERROR_INVALID_SINGER` | [`InvalidSinger`](errors.md#invalidsinger) |
| 19 | `CHIFF_ERROR_INVALID_VOWEL` | [`InvalidVowel`](errors.md#invalidvowel) |
| 20 | `CHIFF_ERROR_INVALID_APPROACH` | [`InvalidApproach`](errors.md#invalidapproach) |
| 21 | `CHIFF_ERROR_INVALID_KEY` | [`InvalidKey`](errors.md#invalidkey) |
| 22 | `CHIFF_ERROR_INVALID_A4` | `InvalidA4` ([planning](errors.md#errors-of-planning)) |
| 23 | `CHIFF_ERROR_INVALID_TUNING` | `InvalidTuning` |
| 24 | `CHIFF_ERROR_INVALID_START` | `InvalidStart` |
| 25 | `CHIFF_ERROR_INVALID_GAIN` | `InvalidGain` |
| 26 | `CHIFF_ERROR_INVALID_WEIGHT` | `InvalidWeight` |
| 27 | `CHIFF_ERROR_INVALID_EVENT` | `InvalidEvent` |
| 30 | `CHIFF_ERROR_INVALID_TEMPO_FACTOR` | `InvalidTempoFactor` |
| 32 | `CHIFF_ERROR_INVALID_AUDIO` | `InvalidAudio` |
| 33 | `CHIFF_ERROR_INVALID_EMPHASIS` | [`InvalidEmphasis`](errors.md#invalidemphasis) |
| 34 | `CHIFF_ERROR_INVALID_TUNE` | [`TuneError`](errors.md#errors-of-a-tune) of `chiff::arrange` |
| 35 | `CHIFF_ERROR_INVALID_MIDI` | no [MIDI file](#midi-files) of format 0 or 1, or a broken one |
| 36 | `CHIFF_ERROR_INVALID_HAND` | [`HandError`](errors.md#errors-of-a-hand) of `chiff::arrange` |
| 37 | `CHIFF_ERROR_INVALID_PAN` | [`InvalidPan`](errors.md#errors-of-the-timeline) |
| 38 | `CHIFF_ERROR_INVALID_STEREO` | [`InvalidStereo`](errors.md#errors-of-the-timeline) |

28, 29 and 31 are not used: they stood for errors of plans, which are gone.

The mapping from `chiff::Error` to codes lives in `crates/chiff-json`, which
the JavaScript interface shares; `chiff` knows nothing of either.

## The header

`chiff.h` is written by hand. A test checks it against the Rust code:
every error code the header defines is in the Rust list under the same
name and number, and every code in the list is defined in the header.
In `dart/`, a test checks every function the header declares and every
struct it defines against the Dart bindings, both ways.

When the C surface grows, cbindgen can write the header instead: run by
hand, a dependency of no crate, with a CI step that regenerates the
header and fails on any difference from the one checked in.

## The request

`chiff_render` reads one `Sound` as UTF-8 JSON: the Rust types in
serde's externally tagged form, every name in snake_case (fields and
enum variants alike). An enum value is an object of one key, the
variant, holding its content (`{"note": {...}}`); a variant without
content is a string (`"rising"`). Unknown fields, unknown variants and
duplicate fields are refused (`CHIFF_ERROR_BAD_JSON`); fields may come
in any order.

JSON is the interface's format for good, for what describes music:
sounds, sessions, tracks and plans. Any language that calls C and writes
JSON reaches all of chiff, and a new optional field breaks no caller,
where structs would fix their memory layout in every binding. Samples
and the calls on the timeline are plain C. Reading a request takes well
under a hundredth of the time of rendering it.

### Grammar

`field?` may be left out and takes the default after `=`; `| null`
marks the fields that also take `null` for none.

```text
sound      = {"note": note} | {"run": run} | {"chord": chord} | {"hit": hit}
           | {"release": note}
note       = {"instrument": instrument, "hz": number, "length": micros,
              "seed"?: u64 = 0, "onset"?: onset = "natural",
              "key"?: key | null = null, "emphasis"?: number = 0}
onset      = "natural" | {"tongued": {"attack_fraction": number}}
run        = {"instrument": instrument, "steps": [step, ...],
              "seed"?: u64 = 0}
step       = {"note": {"hz": number, "length": micros, "join"?: join = "auto",
                      "phone"?: phone | null = null, "key"?: key | null = null}}
           | {"rest": micros}
join       = "auto" | "slur" | {"onset": onset}
chord      = {"instrument": instrument, "hz": [number, ...], "length": micros,
              "accent"?: accent | null = null,
              "direction"?: direction = "rising",
              "spread"?: spread = "natural", "seed"?: u64 = 0,
              "emphasis"?: [number, ...] = []}
accent     = {"index": u64, "boost_db": number}
direction  = "rising" | "falling"
spread     = "natural" | {"offsets": [micros, ...]}
hit        = {"instrument": instrument, "strength"?: strength = "plain",
              "seed"?: u64 = 0}
strength   = "plain" | "accented"
instrument = {"plain_tone": {}} | {"claves": {}} | {"metronome": {}}
           | {"harp": {"kind"?: "concert" | "folk" = "concert"}}
           | {"harpsichord": {"registration"?: [harpsichord_stop, ...]
                              = ["back_8", "front_8", "choir_4"]}}
           | {"clarinet": {"sound"?: clarinet_sound = "blend"}}
           | {"piano": {"kind"?: "grand" | "upright" = "grand",
                        "pedal"?: "up" | "down" = "up"}}
           | {"guitar": {"kind"?: guitar_kind = "flat_top",
                         "attack"?: attack | null = null}}
           | {"flute": {"sound"?: flute_sound = "blend",
                        "vibrato"?: number = 1}}
           | {"organ": {"registration"?: [stop, ...] = ["principal_8", "octave_4"],
                        "touch"?: touch = "legato"}}
           | {"voice": {"singer": singer, "phone"?: phone = {"vowel": "a"},
                        "vowel_set"?: vowel_set = "contemporary",
                        "vibrato"?: number = 1, "blend"?: blend = "alone",
                        "approach_for"?: micros | null = null}}
guitar_kind = "arch_top" | "flat_top" | "classical"
attack     = "pick" | "finger"
clarinet_sound = "blend" | {"only": clarinet_kind}
clarinet_kind = "bass" | "b_flat"
flute_sound = "blend" | {"only": flute_kind}
flute_kind = "bass" | "alto" | "concert" | "piccolo"
harpsichord_stop = "back_8" | "front_8" | "choir_4" | "lute_8"
stop       = "gedackt_8" | "principal_8" | "octave_4" | "quint_2_2_3"
           | "superoctave_2" | "mixture_iv" | "trumpet_8" | "oboe_8"
touch      = "legato" | "detached" | "articulated"
singer     = {"base": "male" | "female" | voice_type,
              "persona"?: u64,
              "formant_scale"?: number = 1, "f2_scale"?: number = 1,
              "tilt_db"?: number = 0, "breath"?: number = 1,
              "vibrato_rate"?: number = 5.5,
              "vibrato_depth"?: number = 85, "attack"?: micros = 60000}
voice_type = "bass" | "baritone" | "tenor" | "alto" | "mezzo" | "soprano"
phone      = {"vowel": vowel} | "hum"
vowel      = "a" | "e" | "i" | "o" | "u"
           | {"formants": {"f1": number, "f2": number,
                           "f3"?: number | null = null}}
vowel_set  = "classical" | "contemporary"
blend      = "alone" | "lead" | "among"
bool       = true | false
micros     = an integer: whole microseconds (i64)
number     = a JSON number, read to the nearest f64 (exact round trip)
u64        = an integer from 0 to 2^64 - 1
key        = an integer from 0 to 127
```

- A `release` is what sounds of its note from `length` on, when it is let
  go there (`Sound::Release`); on the percussion it is
  `CHIFF_ERROR_UNSUPPORTED`.
- `length` is how long a sound is held; its release comes after it, so the
  samples are more than the length
  ([a note's length](concepts.md#a-notes-length)). `held` of
  `ChiffSamples` is how many of them until it is let go: 0 for a
  `release`, all of them for a hit.
- The instrument key is `plain_tone`, as the Rust type `PlainTone`
  snake_cased.
- A flute without `"sound"` (`{"flute": {}}`) means `"blend"`. An
  explicit `"sound": null` is refused (`CHIFF_ERROR_BAD_JSON`): the
  field has no "none", so `flute_sound` is not marked `| null`.
  Likewise a flute without `"vibrato"` plays the vibrato recorded
  (`1`), and `"vibrato": null` is refused: the straight flute is `0`.
  A `"vibrato"` outside 0 to 1 is read, and refused when rendering
  (`CHIFF_ERROR_INVALID_VIBRATO`).
- An organ's registration is the set of its stops: a stop listed twice
  counts once, and `[]` is `CHIFF_ERROR_INVALID_REGISTRATION`. Neither
  field takes `null`. Its sounds need `chiff_organ_data()` as `data`.
  Its touch `"articulated"` is a melody's or a harmony's: a run of it is
  `CHIFF_ERROR_UNSUPPORTED`, as is a hit of an organ of any touch.
- A harpsichord's registration likewise is a set, `[]` is
  `CHIFF_ERROR_INVALID_REGISTRATION` and `null` is refused.
- A `chord` is played by the guitar, the harp, the piano, the harpsichord
  and the organ ([chords](articulation.md#chords)); on any other
  instrument it is `CHIFF_ERROR_UNSUPPORTED`.
- A note's or a step's `key` (unstable) is the written key pressed, a
  MIDI note number, as `Note::key` in Rust: only the organ reads it
  ([its page](instruments/organ.md#keys)). `null` or left out, the
  compass's edges and the ranks' break-back read the key nearest `hz`
  at A4 = 440 Hz, the reeds' levels its place on that scale, fractions
  included. A whole number outside 0 to 127 (down to -2^63, up to
  2^63 - 1) is `CHIFF_ERROR_INVALID_KEY`, refused when the request is
  read. Any other number is `CHIFF_ERROR_BAD_JSON`.
- A note's `emphasis` is `Note::emphasis`, a chord's `Chord::emphasis`,
  one per note or none ([emphasis](articulation.md#emphasis)). Outside −1
  to 1, or not one per note, it is read, and refused when rendering
  (`CHIFF_ERROR_INVALID_EMPHASIS`); any other but 0 is
  `CHIFF_ERROR_UNSUPPORTED` on an instrument without it, for now all but
  the piano and the guitar. It does not take `null`.
- A voice ([its page](instruments/voice.md); unstable) needs its
  `singer`, and the singer its `base`, the fitted voice it starts
  from (`Singer::male()` or `Singer::female()`) or a
  [type](instruments/voice.md#voice-types)'s (`VoiceType::singer`; its
  range is in the table there); each field left out
  is the base's, or with `persona` that of the persona drawn from this
  seed (`Singer::persona`). Only the
  fields that are `Option` in Rust take `null`, for none:
  `approach_for` (the note's own length), `f3` (from the vowel set) and a
  step's `phone` (the voice's own). A phone is `{"vowel": "o"}` or `"hum"`, as the Rust
  `Phone` is. Values outside a singer's box, formants that do not rise
  as sung and an `approach_for` below 0 are read, and refused when
  rendering (`CHIFF_ERROR_INVALID_SINGER`, `CHIFF_ERROR_INVALID_VOWEL`,
  `CHIFF_ERROR_INVALID_APPROACH`); a vibrato outside 0 to 1 as the
  flute's.

### Examples

One per kind of sound, and a voice. A test in `crates/chiff-json/src/request/tests.rs` parses
every `json` block of this page, so they stay in step with the code.

A tongued flute note with half the vibrato recorded:

```json
{"note": {"instrument": {"flute": {"sound": {"only": "alto"},
                                   "vibrato": 0.5}}, "hz": 440.0,
          "length": 500000, "seed": 7,
          "onset": {"tongued": {"attack_fraction": 0.5}}}}
```

A clarinet run: a note, a slurred note, a rest, a note with a new
attack:

```json
{"run": {"instrument": {"clarinet": {}}, "seed": 1, "steps": [
  {"note": {"hz": 220.0, "length": 250000}},
  {"note": {"hz": 246.94, "length": 250000, "join": "slur"}},
  {"rest": 50000},
  {"note": {"hz": 261.63, "length": 500000,
            "join": {"onset": "natural"}}}]}}
```

A falling strum on a classical guitar, the top note brought out, each
string's start given:

```json
{"chord": {"instrument": {"guitar": {"kind": "classical", "attack": "finger"}},
           "hz": [98.0, 146.83, 196.0], "length": 2000000,
           "accent": {"index": 2, "boost_db": 3.0}, "direction": "falling",
           "spread": {"offsets": [40000, 20000, 0]}}}
```

A woman's voice among others, a little breathier, singing a run on
two vowels:

```json
{"run": {"instrument": {"voice": {"singer": {"base": "female", "breath": 1.5},
                                  "phone": {"vowel": "o"}, "blend": "among"}},
         "seed": 69, "steps": [
  {"note": {"hz": 392.0, "length": 400000}},
  {"note": {"hz": 440.0, "length": 600000, "phone": {"vowel": "a"}}}]}}
```

An accented hit of the claves:

```json
{"hit": {"instrument": {"claves": {}}, "strength": "accented"}}
```

## Sessions and tracks

Level 2 ([the planner](planner.md)) through C: a session and the tracks of
[a timeline](#the-timeline), as JSON in the request's rules.

- `int chiff_session_new(const char *json, const ChiffData *data,
  ChiffSession **out)`: the session `json` describes, with `data`
  (`NULL` or `chiff_organ_data()`). Its A4 and its tuning are checked
  when a track is added; a Scala text is read here
  (`CHIFF_ERROR_INVALID_TUNING`). On failure `out` holds `NULL`.
- `void chiff_session_free(ChiffSession *session)`: frees it; nothing for
  `NULL`. The tracks added under it stay.

A session is immutable: calls with it may run on any threads at once; a
free must not race one.

Every call that takes a track takes a `place` too, `NULL` or a
`ChiffErrorPlace`. On failure it holds the error's `track`, 0 for the one of
the call, and `event` (the index in its `events` the error's `at` names),
`SIZE_MAX` where not known (both for malformed JSON); on success both are
`SIZE_MAX`.

```text
session    = {"sample_rate": u32, "a4_hz"?: number = 440,
              "tuning"?: tuning | null = {"table": "equal"}}
tuning     = {"table": "equal" | {"twelve": [number × 12, C to B]}
                     | {"scala": {"scl": string, "kbm"?: string | null = null}}}
track      = {"instrument": instrument, "style": style, "events": [event, ...],
              "seed"?: u64 = 0, "variation"?: "same" | "per_sound" = "same",
              "gain_db"?: number = 0, "tempo_factor"?: number = 1,
              "sections"?: [micros, ...] = [],
              "fade_out_at"?: micros | null = null,
              "note_end"?: "fade" | "release" = "release",
              "pedal"?: [[micros, micros], ...] = [],
              "right_hand"?: "as_written" | {"improvised": right_hand}
                             = "as_written",
              "left_hand"?: "as_written" | "split" | {"improvised": left_hand}
                            = "as_written",
              "expression"?: "as_written" | "improvised"
                             | {"improvised": {"strength"?: number = 0.5}}
                             = "as_written",
              "ornaments"?: "as_written"
                            | {"given": [[u64, ornament], ...], "scale"?: scale}
                            | {"improvised": ornaments, "scale"?: scale}
                            = "as_written"}
rubato     = {"strength": number, "slow_ending"?: bool = true,
              "melody_lead"?: micros | null = null}
right_hand = {"bars": [micros, ...], "beats": u8, "division"?: u8 = 2,
              "key": {"tonic": pitch_class, "mode": mode},
              "figure"?: "second_voice" | "moving_voice" | "suspensions"
                         | "lute_style" | null = null,
              "amount"?: number = 0.5,
              "chords"?: [[micros, chord], ...] | null = null}
left_hand  = {"bars": [micros, ...], "beats": u8, "division"?: u8 = 2,
              "key": {"tonic": pitch_class, "mode": mode},
              "figure"?: "broken" | "bass_and_chords" | "held" | "hymn"
                         | "moving_bass" | "open_fifths" | "open_chords"
                         | "rising" | "strong_and_weak" | null = null,
              "chords"?: [[micros, chord], ...] | null = null,
              "alone"?: bool = false}
mode       = "major" | "minor" | "dorian" | "mixolydian"
chord      = {"root": pitch_class, "kind": "major" | "minor" | "7" | "m7"
                         | "maj7" | "dim" | "6" | "m6" | "m7b5" | "7b5"}
pitch_class = 0 to 11, from C to B
ornament   = "trill" | "mordent" | "turn" | "cut" | "strike" | "roll"
           | "shake" | "short_shake" | "strike_up" | "lean_above" | "lean_below"
           | {"second_voice": u8} | {"rolled_chord": [u8, u8, u8]}
           | {"falling_chord": [u8, u8, u8]}
ornaments  = {"bars": [micros, ...], "beats": u8, "division"?: u8 = 2,
              "style"?: "classical" | "folk" | "harp" | null = null,
              "amount"?: number | null = 0.33 in the style "harp", else 0.5,
              "harmony"?: {"key": {"tonic": pitch_class, "mode": mode},
                           "chords"?: [[micros, chord], ...] | null = null}
                          | null = null}
scale      = [bool × 12, C to B] | null = null
style      = "single" | "melody" | "strums" | "hits"
           | {"harmony": {"lead": "highest" | "none" | "equal"
                                | {"given": [[micros, pitch], ...]}}}
event      = {"note": {"pitch": pitch, "start": micros, "length": micros,
                       "gain_db"?: number = 0,
                       "weight"?: number | null = null, "join"?: join = "auto",
                       "phone"?: phone | null = null,
                       "hand"?: "upper" | "lower" = "upper",
                       "emphasis"?: number = 0}}
           | {"chord": {"pitches": [pitch, ...], "start": micros,
                        "length": micros, "gain_db"?: number = 0,
                        "weight"?: number | null = null,
                        "accent"?: accent | null = null,
                        "direction"?: direction = "rising",
                        "spread"?: spread = "natural",
                        "emphasis"?: [number, ...] = []}}
           | {"hit": {"start": micros, "strength"?: strength = "plain",
                      "gain_db"?: number = 0}}
pitch      = {"key": key} | {"exact": {"key": key, "cents": number}}
```

`instrument`, `join`, `phone`, `accent`, `direction`, `spread`, `key`
and `micros` are the request's. A note's `phone` is `TrackNote::phone`,
what a voice sings on it. A note's `hand` is `TrackNote::hand`,
read in a harmony alone. A track's `note_end` is `Track::note_end`
([note ends](planner.md#note-ends)); its `pedal` is `Track::pedal`, when
[the piano's pedal](planner.md#the-pianos-pedal) is down, each from and to.
`"left_hand": "split"` plans the track as `split_hands` returns it ([hands](planner.md#hands)),
`{"improvised": ...}` as `left_hand` of `chiff::arrange` does
([left hand](planner.md#left-hand)): `bars` says where each bar starts and at
last where the last one ends, `beats` and `division` are those of `Bars`, and
without a `figure` it is the instrument's `Figure::usual`. `key` and `chords`
are the harmony, each chord from its start to the next one's; without `chords`,
`harmonize` finds them for the melody as written
([chords for a track](planner.md#chords-for-a-track)).
A hand that cannot be written, as on another instrument, is refused with
`CHIFF_ERROR_INVALID_HAND` ([errors of a hand](errors.md#errors-of-a-hand)).
One key is taken for the whole track: where a song changes key, pass the part in
each key as a track of its own, with its bars.
`"alone": true` leaves the melody out, for a left hand on a track of its own,
as with other stops of an organ; without a chord that track is silent.
`"right_hand": {"improvised": ...}` plans the melody fuller, with the notes
`chiff::arrange` adds under it for the hand that plays it
([right hand](planner.md#right-hand)): with a `figure` the voice
`right_hand_in` adds, on the instruments that have a left hand. Without one, or
with `null`, the harpsichord has `"lute_style"`, the organ and the harp have
`"second_voice"` and the piano the notes of `right_hand`: only there `amount` counts and says how many, from
0, none, to 1. The other fields are those of `left_hand`. They are added before a left hand
is made up, which stays below them, and after hands are split; `alone` leaves
them out with the melody. Give both hands the same `key` and `chords`; without
`chords` both find the same, as both look at the melody alone.
`"expression": "improvised"` plans the track, with those hands, as
`improvise::expression` returns it at a strength of 0.5, or at the `strength`
given, from 0 to 1 ([expression](planner.md#expression)); its timing is a
[rubato](#rubato) of its own.
`"ornaments"` come after both ([ornaments](planner.md#ornaments)): `{"given": ...}`
plays each of them, as `play_ornaments` does, on the event at its place, counted
from 0 as for an error's `event`; `{"improvised": ...}` those that
`ornaments` of `chiff::arrange` adds, without a `style` in the instrument's
`OrnamentStyle::usual`. The style `"harp"` adds notes of the chords of
`harmony`, as `ornaments_over` does; without it of those of an improvised left
hand, else of chords found in a key of `scale`, if given. The numbers of a second
voice and of chords are semitones below the note, 0 for none. `scale` says which pitch classes belong to the key: the
notes above and below are the next of it; without one they are guessed from what
the track sounds more. One that cannot be played is no error; its note then
stays as written.
The `event` of an error counts the events as `split_hands` returns them,
with a chord that both hands share as its notes. A track on the voice is one singer,
`"single"` or `"melody"`, notes only. A note's `weight` and a
track's `sections` are `TrackNote::weight` and `Track::sections`: on an
organ, a melody's late downbeats, its weak beats held short with touch
`"articulated"`, and its unit of value.
`crates/chiff-c/fixtures/piece.json` is a piece of five tracks.

### Example: a left hand made up

A melody of two bars in 4/4 at 120 beats a minute, for the piano:

```json
{"instrument": {"piano": {}}, "style": "melody", "gain_db": -9,
 "events": [
   {"note": {"pitch": {"key": 76}, "start": 0, "length": 1000000}},
   {"note": {"pitch": {"key": 74}, "start": 1000000, "length": 1000000}},
   {"note": {"pitch": {"key": 72}, "start": 2000000, "length": 2000000}}],
 "left_hand": {"improvised": {"bars": [0, 2000000, 4000000], "beats": 4,
                               "key": {"tonic": 0, "mode": "major"}}},
 "expression": "improvised"}
```

Added to [the timeline](#the-timeline) it plays with both hands; [the
arrangement](#the-arrangement) returns the notes made up instead. `json` is the track above:

```c
ChiffSession *session;
ChiffTimeline *timeline;
ChiffErrorPlace place;

if (chiff_session_new("{\"sample_rate\": 48000}", NULL, &session) != CHIFF_OK
    || chiff_timeline_new(48000, false, &timeline) != CHIFF_OK
    || chiff_timeline_add_track(timeline, session, json, NULL, 0, 0.0, 0.0,
                                &place)
           != CHIFF_OK) {
    char message[256];
    chiff_last_error(message, sizeof message); /* place.event: which event */
    return fail(message);
}

bool rendered = true;
while (rendered) /* or on a thread of yours, while it plays */
    chiff_timeline_render_next(timeline, 0, &rendered);

ChiffMixer *mixer;
chiff_mixer_new(timeline, &mixer);
chiff_mixer_fill(mixer, out, frames); /* mono, from the start on */
```

The calls at the end return an error code too, left out here. Afterwards free
the mixer, the timeline and the session, each once.

For a left hand with a sound of its own, such as other stops of an organ, add
two tracks: the melody without `left_hand`, and the same melody again with the
other `instrument` and `"alone": true` in `improvised`. Its notes then sound
without the melody.

## Rubato

The timing a player adds ([rubato](planner.md#rubato)), made from the track
with the melody and played by all that share its beat:

```c
chiff_rubato_new(melody, "{\"strength\": 0.5}", &rubato, &place);
chiff_timeline_add_track(timeline, session, melody, rubato, 0, 0.0, 0.0, &place);
chiff_timeline_add_track(timeline, session, beat, rubato, 0, 0.0, 0.0, &place);
played = chiff_rubato_at(rubato, written); /* for a cursor, in µs */
chiff_rubato_free(rubato); /* the tracks stay as they are */
```

- The style is the JSON `rubato` above, `RubatoStyle` in Rust:
  `"slow_ending": false` for a piece that is repeated, `melody_lead` for how
  much earlier the melody is struck than its chord.
- The track is read as `chiff_timeline_add_track` reads it, its left hand made up if it
  asks for that. One of no melody gives a rubato that moves nothing.
- All times are those the tracks are written in, from their 0, before `at`:
  tracks in one rubato start at one `at`. Audio is not moved: add it at
  `chiff_rubato_at` of its time.

## The timeline

[The timeline](timeline.md) through C: tracks and finished audio on one time
axis, rendered while it plays and mixed block by block. Three
handles:

- `ChiffAudio`: finished audio, mono samples at their rate, copied once by
  `chiff_audio_new` and shared by all they sound in.
- `ChiffTimeline`: the piece. `chiff_timeline_new` takes its
  sample rate and whether its peaks go `unlimited`;
  `chiff_timeline_add_track` adds a track as JSON, rendered by
  `chiff_timeline_render_next`, `chiff_timeline_add_audio` audio, each at its
  start in µs, its gain in dB and its pan from -1 to 1. There is no handle for Rust's `Part`: these are given
  when adding, and one audio may be added many times.
  `int chiff_timeline_peak(const ChiffTimeline *timeline, float *peak)`
  puts the piece's [peak](timeline.md#the-peak) into `peak`, which it
  leaves as it is on failure.
  `int chiff_timeline_stereo(ChiffTimeline *timeline, double level_db,
  int64_t delay)` puts it in [stereo](timeline.md#stereo); chiff's own choice
  is 8.0 dB and 400 µs. `chiff_mixer_fill` then gives a left and a right sample
  in turns, its `len` and what it returns counting both, and
  `uint32_t chiff_mixer_channels(const ChiffMixer *mixer)` is 2.
- `ChiffMixer`: a play head, of what the timeline held when
  `chiff_mixer_new` made it.

```c
chiff_timeline_new(48000, false, &timeline);
chiff_timeline_add_track(timeline, session, track, NULL, 0, 0.0, 0.0, NULL);
chiff_timeline_add_audio(timeline, cajon, 500000, -3.0, 0.0);
chiff_mixer_new(timeline, &mixer);

/* on a thread of its own, or several */
do {
    code = chiff_timeline_render_next(timeline, playing_from, &more);
} while (code == CHIFF_OK && more);

/* in the audio callback, once chiff_timeline_ready is far enough */
chiff_mixer_fill(mixer, buf, frames);
```

`chiff_timeline_sharing`, `chiff_timeline_held`, `chiff_timeline_estimate`
and `chiff_timeline_measure` are Rust's `Timeline::sharing`, `held`
([where a repeat starts](timeline.md#parts)), `estimate` and `measure`
([how loud a piece is](timeline.md#how-loud-a-piece-is)).

- **Freeing**: each handle once, by its `_free`, in any order: a timeline
  keeps the tracks and the samples of the audio added to it, a mixer those
  of its timeline.
- **Threads**: audio is immutable. While something is added to a timeline
  no other call on it may run; its other calls may run on any threads at
  once, `chiff_timeline_render_next` too. A mixer takes one call at a
  time, on any thread.
- **In an audio callback**: `chiff_mixer_fill` and `chiff_mixer_seek`
  neither allocate nor lock, and leave the last error as it is. Making and
  freeing a mixer does not belong there.
- **Errors**: the functions returning a code set the calling thread's last
  error; the others cannot fail, and take `NULL` for nothing. On failure
  a timeline is as it was.

## The arrangement

Notes written for a track by [`chiff::arrange`](planner.md#left-hand),
returned as events, without a session or a sound: to show them, to
change them, or to play them as a part of their own.

- `int chiff_arrange_left_hand(const char *json, const char *left_hand,
  char **out, ChiffErrorPlace *place)`: writes a left hand under the melody of
  the track `json`, read as `chiff_timeline_add_track` reads it, and puts its notes into
  `out`. `left_hand` is the JSON `left_hand` of
  [a track](#sessions-and-tracks), with the same meaning; its `alone` changes
  nothing here, as the melody is never among the notes.
- `int chiff_arrange_right_hand(const char *json, const char *right_hand,
  char **out, ChiffErrorPlace *place)`: writes the notes that make the melody
  fuller, for the hand that plays it. `right_hand` is the JSON
  `right_hand` of a track.
- `int chiff_arrange_ornaments(const char *json, char **out,
  ChiffErrorPlace *place)`: puts [the ornaments](#ornaments-chosen) the track is
  played with into `out`.
- `int chiff_arrange_chords(const char *tune, char **out)`: finds
  [chords for a tune](#chords-for-a-tune).
- `int chiff_arrange_downbeat(const char *tune, int64_t *out)`: finds the first bar
  line of such a tune.
- `void chiff_arrange_free(char *notes)`: frees what one of them put into `out`;
  nothing for `NULL`.

For a hand `out` is a JSON array of `event`s, NUL-terminated, in order of start, then of
pitch, each a note on a key with its `start`, `length`, `gain_db` and `hand`,
`"lower"` or, of the right hand, `"upper"`. A note of the right hand also has the
`weight` and the `emphasis` of the melody's note above it, where that has them.
The notes of a rolled chord start one after another, as they are
played. Without a note or a chord in the bars the array is empty. On
failure, also on an instrument that has no such hand, `out` holds `NULL` and
`place` the event, as for `chiff_timeline_add_track`.

```c
char *notes;
if (chiff_arrange_left_hand(track,
        "{\"bars\": [0, 2000000, 4000000], \"beats\": 4, \"figure\": \"held\","
        " \"key\": {\"tonic\": 2, \"mode\": \"dorian\"},"
        " \"chords\": [[0, {\"root\": 2, \"kind\": \"minor\"}],"
        " [2000000, {\"root\": 0, \"kind\": \"major\"}]]}",
        &notes, &place) == CHIFF_OK) {
    /* [{"note":{"pitch":{"key":50},"start":0,"length":1000000,
     *           "gain_db":0.0,"hand":"lower"}}, ...] */
    chiff_arrange_free(notes);
}
```

To plan both hands as one track, append the events to its `events` and make its
`style` `{"harmony": {"lead": "highest"}}`: the plan is then that of a track
with this `left_hand`.

For both, the right hand comes first: append its notes in the same way, then
write the left hand for that track. The plan is that of a track with this
`right_hand` and this `left_hand`.

### Ornaments chosen

`chiff_arrange_ornaments` returns what `"ornaments"` of a track come to, those it
improvises or gives, as a JSON array of `[event, ornament]` in the order of the
events, the shape `{"given": ...}` takes:

```json
[[0, {"rolled_chord": [5, 9, 0]}], [2, {"second_voice": 4}], [7, "short_shake"]]
```

A track with these `given`, and the same `scale`, plays as one that improvises
them. `event` counts the track's `events` from 0. If the track asks for a
`right_hand`, a `left_hand` or `split_hands`, it counts them as `given` does,
after these are made up.

A harp chooses its ornaments over the whole tune it is given
([ornaments](planner.md#ornaments)). A caller that plays a song in parts, as one
track for each phrase, can have them chosen for the whole song, then give each
part its own, with the part's first event as 0. Give each part the `scale` too, as
a few notes hardly tell it. A chord rolled on the first note of a track has no
time before it, so that note comes up to 66 ms late; for a part that starts
later, start its track that much before its first note.

### Chords for a tune

`chiff_arrange_chords` finds chords in a key the caller knows, as
[the planner's page](planner.md#chords-for-a-tune) describes. Its tune is read
from the score, before there is a tempo or an instrument, so its times are ticks
from the start, not µs:

```text
tune        = {"key": {"tonic": pitch_class, "mode": mode},
               "notes": [tune_note, ...], "quarter": ticks,
               "end"?: ticks | null = null,
               "metre"?: metre | null = null, "downbeat"?: ticks = 0,
               "metre_changes"?: [[ticks, metre], ...] = [],
               "caesuras"?: [[ticks, ticks], ...] = [],
               "chant"?: {"neumes"?: [ticks, ...] | null = null} | null = null}
tune_note   = {"key": u8, "start": ticks, "length": ticks,
               "phrase_end"?: bool = false}
metre       = {"beats": u32, "unit": u32}
```

The fields are those of `Tune` in `chiff::arrange`; without a `metre` it is 4/4.
`out` is a JSON array of `[ticks, chord]`, each chord until the next one's
ticks. A hand's `chords` have the same shape, with µs for the ticks. The array
is empty for a tune without notes; one that is not as `Tune` says, as with notes
that overlap, is refused with `CHIFF_ERROR_INVALID_TUNE`. Three bars of C major:

```json
{"key": {"tonic": 0, "mode": "major"}, "quarter": 4, "metre": {"beats": 3, "unit": 4},
 "notes": [
   {"key": 60, "start": 0, "length": 4}, {"key": 64, "start": 4, "length": 4},
   {"key": 67, "start": 8, "length": 4}, {"key": 74, "start": 12, "length": 8},
   {"key": 71, "start": 20, "length": 4}, {"key": 72, "start": 24, "length": 12}]}
```

```json
[[0, {"root": 0, "kind": "major"}], [12, {"root": 7, "kind": "major"}],
 [24, {"root": 0, "kind": "major"}]]
```

`chiff_arrange_downbeat` puts into `out` the tick of the tune's first bar line, 0
or where an upbeat ends, for its `downbeat` where that is not known. It reads the
same tune, without its `key` and its `downbeat`; for chant it is 0. On failure
`out` holds 0.

## MIDI files

The parts of a MIDI file as tracks, by
[`chiff-midi`](../crates/chiff-midi/README.md), which says what of a file is
heard. It needs no session and plays nothing.

- `int chiff_midi_read(const uint8_t *bytes, size_t len, const char *choices,
  char **out)`: reads the `len` bytes of a file and puts what is in it into
  `out`. `choices` is `NULL` or the JSON below. On failure `out` holds `NULL`:
  `CHIFF_ERROR_INVALID_MIDI` for what is no MIDI file or a broken one,
  `CHIFF_ERROR_BAD_JSON` for the choices.
- `void chiff_midi_free(char *file)`: frees what it put into `out`; nothing for
  `NULL`.

```text
choices  = {"instruments"?: [instrument | null, ...] = []}
file     = {"bars": [micros, ...],
            "metres": [[micros, {"beats": u8, "unit": u8}], ...],
            "parts": [part, ...]}
part     = {"name": string | null, "file_track": number, "channel": 0 to 15,
            "program": 0 to 127, "percussion": key | null,
            "track": track | null}
```

A part is played by the instrument at its place in `instruments`; where that is
`null` or left out, by the one its `program` names, or on General MIDI's channel
for percussion its key, `percussion`. Where chiff has none such, its `track` is
`null`. To choose, read the file, look at its parts, and read it again.

Each `track` is as `chiff_timeline_add_track` takes it, with the start of the
file as its 0. Change it before, as any other: for a score written out at one
velocity, for example, its `style` to `{"harmony": {"lead": "highest"}}`.
`bars` are those a [`left_hand`](#sessions-and-tracks) takes.
