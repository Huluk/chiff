# JSON

How a sound, a session, a track or a tune is written for chiff from another
language. [C](../c-interface.md) and [Dart](../../dart/README.md) take this JSON as
text or maps, [JavaScript](../../js/README.md) as objects. `crates/chiff-json` reads
it, so a request means the same in all of them.

```json
{"note": {"instrument": {"harp": {}}, "hz": 440.0, "length": 500000}}
```

- The names are those of the Rust types in snake_case, fields and variants alike.
- A variant is an object of one key holding its content (`{"note": {...}}`), or a
  string where it has none (`"rising"`).
- Fields may come in any order. An unknown field, an unknown variant or a field given
  twice is refused with `CHIFF_ERROR_BAD_JSON`.
- In the grammars `field?` may be left out and takes the default after `=`. Only a
  field marked `| null` also takes `null`, for none.
- Times are whole microseconds.

JSON is the interfaces' format for good for what describes music. A new optional
field breaks no caller, where structs would fix their memory layout in every binding.
Reading a request takes well under a hundredth of the time of rendering it.

## Sounds

```text
sound      = {"note": note} | {"run": run} | {"chord": chord} | {"hit": hit}
           | {"release": note}
note       = {"instrument": instrument, "hz": number, "length": micros,
              "seed"?: u64 = 0, "onset"?: onset = "natural",
              "key"?: key | null = null, "emphasis"?: number = 0,
              "palm_mute"?: percent = 0}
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
              "emphasis"?: [number, ...] = [], "palm_mute"?: percent = 0}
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
                        "touch"?: touch = "legato",
                        "swell"?: percent = 100}}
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
           | "bourdon_16" | "flute_4" | "krummhorn_8"
touch      = "legato" | "detached" | "articulated"
percent    = integer from 0 to 255, above 100 as 100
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
  ([a note's length](../concepts.md#a-notes-length)). `held` of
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
  and the organ ([chords](../articulation.md#chords)); on any other
  instrument it is `CHIFF_ERROR_UNSUPPORTED`.
- A note's or a step's `key` (unstable) is the written key pressed, a
  MIDI note number, as `Note::key` in Rust: only the organ reads it
  ([its page](../instruments/organ.md#keys)). `null` or left out, the
  compass's edges and the ranks' break-back read the key nearest `hz`
  at A4 = 440 Hz, the reeds' levels its place on that scale, fractions
  included. A whole number outside 0 to 127 (down to -2^63, up to
  2^63 - 1) is `CHIFF_ERROR_INVALID_KEY`, refused when the request is
  read. Any other number is `CHIFF_ERROR_BAD_JSON`.
- A note's `emphasis` is `Note::emphasis`, a chord's `Chord::emphasis`,
  one per note or none ([emphasis](../articulation.md#emphasis)). Outside −1
  to 1, or not one per note, it is read, and refused when rendering
  (`CHIFF_ERROR_INVALID_EMPHASIS`); any other but 0 is
  `CHIFF_ERROR_UNSUPPORTED` on an instrument without it, for now all but
  the piano, the guitar, the harp, the flute and the clarinet. It does not take `null`.
- `palm_mute` is that of `Note` and `Chord`, 0 for none
  ([palm mutes](../instruments/guitar.md#palm-mutes)); any other is
  `CHIFF_ERROR_UNSUPPORTED` on all but the guitar.
- A voice ([its page](../instruments/voice.md); unstable) needs its
  `singer`, and the singer its `base`, the fitted voice it starts
  from (`Singer::male()` or `Singer::female()`) or a
  [type](../instruments/voice.md#voice-types)'s (`VoiceType::singer`; its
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
every `json` block of this section, so they stay in step with the code.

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

The melody E, D, C on the piano, with a left hand and an expression made
up, two bars in 4/4 at 120 beats a minute:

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
              "fingerstyle"?: "as_written" | {"improvised": fingerstyle}
                              = "as_written",
              "expression"?: "as_written" | "improvised"
                             | {"improvised": {"strength"?: number = 0.5}}
                             = "as_written",
              "ornaments"?: "as_written"
                            | {"given": [[u64, ornament], ...], "scale"?: scale}
                            | {"improvised": ornaments, "scale"?: scale}
                            = "as_written",
              "unevenness"?: number = 0}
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
fingerstyle = {"bars": [micros, ...], "beats": u8, "division"?: u8 = 2,
               "key": {"tonic": pitch_class, "mode": mode},
               "chords"?: [[micros, chord], ...] | null = null}
mode       = "major" | "minor" | "dorian" | "mixolydian"
chord      = {"root": pitch_class, "kind": "major" | "minor" | "7" | "m7"
                         | "maj7" | "dim" | "6" | "m6" | "m7b5" | "7b5"
                         | "sus2" | "sus4" | "add9" | "aug" | "dim7"
                         | "9" | "m9" | "maj9",
              "bass"?: pitch_class | null = null}
pitch_class = 0 to 11, from C to B
ornament   = "trill" | "closed_trill" | "mordent" | "turn" | "cut" | "strike" | "roll"
           | "shake" | "short_shake" | "strike_up" | "lean_above" | "lean_below"
           | "port_de_voix"
           | {"run": {"notes": u8, "parts": u8}}
           | {"second_voice": u8} | {"rolled_chord": [u8, u8, u8]}
           | {"falling_chord": [u8, u8, u8]}
ornaments  = {"bars": [micros, ...], "beats": u8, "division"?: u8 = 2,
              "style"?: "classical" | "folk" | "galant" | "hymn" | "coloured"
                         | "harp" | "harpsichord" | null = null,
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
                       "emphasis"?: number = 0,
                       "palm_mute"?: percent = 0}}
           | {"chord": {"pitches": [pitch, ...], "start": micros,
                        "length": micros, "gain_db"?: number = 0,
                        "weight"?: number | null = null,
                        "accent"?: accent | null = null,
                        "direction"?: direction = "rising",
                        "spread"?: spread = "natural",
                        "on_beat"?: "highest" | "first" | "last" = "highest",
                        "emphasis"?: [number, ...] = [],
                        "palm_mute"?: percent = 0}}
           | {"hit": {"start": micros, "strength"?: strength = "plain",
                      "gain_db"?: number = 0}}
pitch      = {"key": key} | {"exact": {"key": key, "cents": number}}
```

`instrument`, `join`, `phone`, `accent`, `direction`, `spread`, `key` and `micros` are
those of [sounds](#sounds). The fields are those of `Session`, `Track`, `TrackNote`,
`TrackChord` and `TrackHit` in Rust; [tracks](../tracks.md) says what they do.
`crates/chiff-c/fixtures/piece.json` is a piece of five tracks.

### What chiff adds to a track

`right_hand`, `left_hand`, `fingerstyle`, `expression`, `ornaments` and `unevenness` ask for the steps of
[arranging](../arranging.md), in that order. Left out, the track is played as written.

- **`"left_hand": "split"`** divides the notes between two hands as `split_hands`
  does.
- **`"left_hand": {"improvised": ...}`** writes one as `left_hand` does. `bars` says
  where each bar starts and at last where the last one ends; `beats` and `division`
  are those of `Bars`.
  - Without a `figure` it is the instrument's `Figure::usual`.
  - `key` and `chords` are the harmony, each chord from its start to the next one's.
    Without `chords`, `track_chords` finds them for the melody as written.
  - `"alone": true` leaves the melody out, for a left hand on a track of its own, as
    with other stops of an organ. Without a chord that track is silent.
- **`"right_hand": {"improvised": ...}`** adds notes under the melody, before a left
  hand is made up and after hands are split. `alone` leaves them out with the melody.
  - With a `figure` it is that of `right_hand`, on the instruments that have
    a left hand.
  - Without one, or with `null`, the harpsichord has `"lute_style"`, the organ and the
    harp have `"second_voice"` and the piano the notes of `RightFigure::Fuller`. Only there `amount`
    counts: how many, from 0, none, to 1.
  - Give both hands the same `key` and `chords`. Without `chords` both find the same,
    as both look at the melody alone.
- **`"fingerstyle": {"improvised": ...}`** has a guitar accompany its own tune, as
  `fingerstyle` does. `bars`, `beats`, `division`, `key` and `chords` are as for a
  left hand. Both hands are refused on a guitar, and this on every other instrument.
- **`"expression": "improvised"`** is `improvise::expression` at a strength of 0.5, or
  at the `strength` given, from 0 to 1.
- **`"ornaments": {"given": ...}`** plays each of them, as `play_ornaments` does, on
  the event at its place, counted from 0. One that cannot be played is no error; its
  note stays as written.
- **`"ornaments": {"improvised": ...}`** plays those that `ornaments` chooses,
  without a `style` in the instrument's `OrnamentStyle::usual`. The style `"harp"`
  adds notes of the chords of `harmony`, as in Rust; without it of those
  of an improvised left hand or `fingerstyle`, else of chords found in a key of `scale`, if given.
- **`scale`** says which pitch classes belong to the key: the notes above and below are
  the next of it. Without one they are guessed from what the track sounds more.
- The numbers of a second voice and of chords are semitones below the note, 0 for none.
- **`unevenness`** is the strength of `improvise::unevenness`, from 0, notes struck as
  written, to 1.

A hand that cannot be written, as on another instrument, is refused with
`CHIFF_ERROR_INVALID_HAND` ([errors of a hand](../errors.md#errors-of-a-hand)). The
`event` of an error counts the events as `split_hands` returns them, with a chord that
both hands share as its notes.

A `rubato` is made and shared by a call of its own
([in C](../c-interface.md#rubato)). Its fields are those of `RubatoStyle`.

### Ornaments chosen

What `chiff_arrange_ornaments` returns, in the shape `{"given": ...}` takes: pairs of
an event's place and its ornament.

```json
[[0, {"rolled_chord": [5, 9, 0]}], [2, {"second_voice": 4}], [7, "short_shake"]]
```

## Chords for a tune

A tune is read from the score, before there is a tempo or an instrument, so its times
are ticks from the start, not µs. The fields are those of `Tune` in `chiff::arrange`
([chords for a tune](../arranging.md#chords-for-a-tune)); without a `metre` it is 4/4.

```text
tune        = {"key": {"tonic": pitch_class, "mode": mode},
               "notes": [tune_note, ...], "quarter": ticks,
               "end"?: ticks | null = null,
               "signature"?: -7 to 7 | null = null,
               "metre"?: metre | null = null, "downbeat"?: ticks = 0,
               "metre_changes"?: [[ticks, metre], ...] = [],
               "caesuras"?: [[ticks, ticks], ...] = [],
               "chant"?: {"neumes"?: [ticks, ...] | null = null} | null = null}
tune_note   = {"key": u8, "start": ticks, "length": ticks,
               "phrase_end"?: bool = false}
metre       = {"beats": u32, "unit": u32}
```

Three bars of C major:

```json
{"key": {"tonic": 0, "mode": "major"}, "quarter": 4, "metre": {"beats": 3, "unit": 4},
 "notes": [
   {"key": 60, "start": 0, "length": 4}, {"key": 64, "start": 4, "length": 4},
   {"key": 67, "start": 8, "length": 4}, {"key": 74, "start": 12, "length": 8},
   {"key": 71, "start": 20, "length": 4}, {"key": 72, "start": 24, "length": 12}]}
```

The chords found are `[ticks, chord]` each, a chord until the next one's ticks:

```json
[[0, {"root": 0, "kind": "major"}], [12, {"root": 7, "kind": "major"}],
 [24, {"root": 0, "kind": "major"}]]
```

`chiff_arrange_key` and `chiff_arrange_downbeat` read the same tune, whose `key` may be
left out for them. The key guessed is one as in `key`, or `null` for a tune without notes;
it alone goes by the `signature`, sharps or, below 0, flats.

A hand's `chords` have the same shape, with µs for the ticks. The array is empty for a
tune without notes. A tune that is not as `Tune` says, as with notes that overlap, is
refused with `CHIFF_ERROR_INVALID_TUNE`.

## Voicings

`chiff_arrange_voicings` takes an array of `chord`s, one after another, here C and A minor:

```json
[{"root": 0, "kind": "major"}, {"root": 9, "kind": "minor"}]
```

It gives an array of MIDI keys for each, from the lowest up
([how they lie](../arranging.md#voicings)):

```json
[[48, 52, 55, 60], [45, 52, 57, 60]]
```

## Strums for a tune

`chiff_arrange_strums` reads a tune as above, whose `key` may be left out, and how to
strum it ([strums](../arranging.md#strums)); `chiff_arrange_grip` reads a chord. The
`tuning` is a [session's](#sessions-and-tracks).

```text
strumming   = {"chords": [[ticks, chord], ...], "from"?: ticks = 0,
               "tuning"?: tuning | null = {"table": "equal"},
               "style"?: "folk" | "calm" | "bass_and_strum" | "rock"
                         | "bossa_nova" = "folk"}
grip        = {"chord": chord, "tuning"?: tuning | null = {"table": "equal"}}
strum       = {"keys": [u8, ...], "start": ticks, "length": ticks,
               "direction": "rising" | "falling", "gain_db": number,
               "emphasis": number, "palm_mute"?: percent,
               "spread"?: {"offsets": [micros, ...]}}
```

`palm_mute` is there on the muted strokes of `"rock"`, `spread` on the plucked chords of
`"bossa_nova"`. Both are as a `chord` takes them.

A bar of 3/4:

```json
{"quarter": 4, "metre": {"beats": 3, "unit": 4},
 "notes": [
   {"key": 60, "start": 0, "length": 4}, {"key": 64, "start": 4, "length": 4},
   {"key": 67, "start": 8, "length": 2}, {"key": 65, "start": 10, "length": 2}]}
```

```json
{"chords": [[0, {"root": 0, "kind": "major"}]]}
```

The strums come as `strum`s in order, `rising` for a stroke down from the lowest string:

```json
[{"keys": [48, 52, 55, 60, 64], "start": 0, "length": 12,
  "direction": "rising", "gain_db": 0.0, "emphasis": 0.0},
 {"keys": [52, 55, 60, 64], "start": 4, "length": 4,
  "direction": "rising", "gain_db": -2.6, "emphasis": -0.1},
 {"keys": [52, 55, 60, 64], "start": 8, "length": 4,
  "direction": "rising", "gain_db": -3.1, "emphasis": -0.1},
 {"keys": [55, 60, 64], "start": 10, "length": 2,
  "direction": "falling", "gain_db": -4.7, "emphasis": -0.2}]
```

To play them, make each a `chord` event with its times in µs, on a guitar's
[track](#sessions-and-tracks) with the style `"strums"`. A `chord` takes an `emphasis` for
each of its pitches, so give the strum's to all of them. Take over its `palm_mute` and
`spread` where it has them.

A `chord` whose `bass` is not its root, as D/F♯, is gripped over it:
`{"root": 2, "kind": "major", "bass": 6}`. A hand and `fingerstyle` do not look at it.

A grip and its keys, rising:

```json
{"chord": {"root": 7, "kind": "7"}}
```

```json
[43, 47, 50, 55, 59, 65]
```

A `from` further from the start than the longest tune is refused with
`CHIFF_ERROR_INVALID_TUNE`, a tuning not read with `CHIFF_ERROR_INVALID_TUNING`.

## MIDI files

What is found in a MIDI file, and the instruments chosen for its parts.
[chiff-midi](../../crates/chiff-midi/README.md) says what of a file is heard.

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
