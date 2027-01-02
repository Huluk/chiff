# Errors

A sound or a track that breaks a rule is refused whole, before anything is rendered, and
never with a panic. You get a `chiff::Error` that says which rule.

```rust
let chord = Chord::new(harp, vec![220.0, 10_800.0], Micros::from_millis(500));
match renderer.render(&Sound::Chord(chord)) {
    Err(Error::InvalidPitch { hz, at }) => {
        // hz is 10800.0, at is Some(1): the chord's second note.
    }
    result => play(result?),
}
```

- **`at`** is the place of the note in a chord as you gave it, or of the event in a track.
  It is `None` for a single note, and where the whole chord is at fault.
- **Several rules broken** give the error that comes first in a
  [fixed order](dev/checks.md).
- **New errors may come**: `Error` is `#[non_exhaustive]`. Its text is for people and may
  change.

In C each has a [code](c-interface.md#error-codes).

## Errors of a sound

| Error | What is wrong |
|---|---|
| `InvalidSampleRate(rate)` | a rate outside 8 000 to 192 000 Hz |
| `InvalidPitch { hz, at }` | not finite, below 1 Hz, or not below the instrument's [highest pitch](instruments/README.md#highest-pitch) |
| `InvalidLength { length, at }` | 0 or less, or a note or chord above 60 s |
| `InvalidOnset { attack_fraction, at }` | a [tongued onset](articulation.md#onsets) whose fraction is not above 0 and at most 1 |
| `AccentOutOfRange { index, notes }` | an [accent](articulation.md#accents) on a note the chord does not have; `notes` is how many it has |
| `InvalidBoost { boost_db }` | an accent's boost that is not finite or above 48 dB |
| `InvalidSpread { at }` | a chord's [notes do not all start within it](#invalidspread) |
| `InvalidEmphasis { at }` | an [emphasis](articulation.md#emphasis) outside −1 to 1; or, with `at` `None`, a chord's not one per note |
| `InvalidVibrato { vibrato }` | a share of vibrato outside 0 to 1, on the flute, the cello or the voice |
| `InvalidRegistration` | an [organ](instruments/organ.md) or a [harpsichord](instruments/harpsichord.md) with no stop drawn |
| `InvalidKey { key, at }` | a `Note::key` above 127 (unstable) |
| `InvalidSinger { field }` | a [singer's](instruments/voice.md#singer) `field` outside its range |
| `InvalidVowel { at }` | a [vowel this singer cannot sing](#invalidvowel) |
| `MissingData(set)` | data the renderer was not given: `DataSet::Organ` are the [organ's stops](instruments/organ.md), from `chiff-organ` |
| `Unsupported { instrument, what }` | [something the instrument does not do](#unsupported) |

### InvalidSpread

With `at: Some(i)`, note `i` starts before 0, or not before the chord is over. Either its
offset is wrong or the chord is too short for its natural roll: three harp strings need
more than 67 ms.

With `at: None`, the offsets are not one per note, or none of them is 0.

### InvalidVowel

The formants of a vowel you give (`VowelFormants`) must lie from 50 Hz to 10 kHz. F1, F2
and F3 must rise, by more than the ±3 % they wander by, as this singer sings them: after
`formant_scale` and `f2_scale`. So one singer may be refused a vowel that another can sing.

`at` is the event of a track whose vowel it is, `None` for the voice's own.

### Unsupported

`what` is the `Capability` asked for. `Instrument::supports` tells beforehand.

| `what` | Asked for | Example |
|---|---|---|
| `Note` | a note on percussion, or on an instrument this build does not render | the claves |
| `Chord` | a chord on an instrument without them | the flute |
| `Tongued` | a tongued onset on an instrument without one | the guitar |
| `Slur` | a slur on an instrument without them; or onto the same pitch, after a rest or on the first note | the organ |
| `Hit` | a hit on an instrument with a pitch | the piano |
| `Phone` | a phone on another instrument than the voice; for now also a hum on a note of a melody, or a vowel there on a voice that hums | the flute |
| `Emphasis` | an emphasis other than 0 on any but the piano, the guitar, the harp, the flute, the clarinet and the plucked cello, for now | the harpsichord |
| `PalmMute` | a [palm mute](instruments/guitar.md#palm-mutes) on any but the guitar | the harp |
| `Swell` | a [swell box](instruments/organ.md#swell-box) that is not open on any but the organ | the harpsichord |
| `Pedal` | a [pedal](instruments/piano.md#pedal) that is not up on a note or chord of any but the piano | the harp |
| `Release` | a release of percussion | the metronome |
| `Live` | [playing live](live.md) on the bowed cello, the voice or percussion | the cello |
| `Melody`, `Harmony`, `Strums` | a track of a [style](tracks.md#styles) the instrument does not play | strums on the piano |

`supports(Capability::Phone)` is true for the voice, although a hum in a line is refused.

In a track there are a few more:

- `Harmony`: also a chord event in one with an accent, a falling direction or offsets.
- `Slur` and `Tongued`: a note's join other than `Join::Auto` where the instrument
  does not play it; a slur in a melody, or on the guitar or the bowed cello in a harmony, with no note of
  another pitch right before it; a slur in any other style.
  `Join::Onset(Onset::Natural)` gives `Tongued` too, but the organ, the voice and the guitar take it.
- `Note`, `Strums`, `Melody` or `Harmony`: a track on the claves or the metronome of
  another style than `Hits`.

## Errors of a track

Those of a sound, `at` naming the event, and:

| Error | What is wrong |
|---|---|
| `InvalidA4(hz)` | A4 outside 220 to 880 Hz |
| `InvalidKey { key, at }` | a key above 127, or one the tuning leaves out or gives no pitch; `at` is `None` from a `TuningTable` itself |
| `InvalidTuning { line, what }` | a Scala text that cannot be read, at this line from 1; or an offset of `TuningTable::twelve` that is not finite, 1 for C |
| `InvalidStart { start, at }` | an event starting before 0 |
| `InvalidGain { gain_db, at }` | a gain not finite or above 48 dB; `None` for the track's own |
| `InvalidWeight { weight, at }` | a metric weight outside 0 to 1 |
| `InvalidEvent { at }` | an event the style does not take: a second one in `Single`; in a melody a chord, or a note that starts before the one before it ends; a hit outside `Hits`, or anything else in it |
| `InvalidTempoFactor { tempo_factor }` | a harmony's tempo factor not finite or not above 0 |
| `UnreachableChord { keys, at }` | notes of a harmony that [one player cannot hold at once](#unreachablechord) |

### UnreachableChord

One track is one cello, which under the bow plays [two notes at once](instruments/cello.md#two-notes-at-once),
or [breaks a chord](instruments/cello.md#broken-chords) of up to four, on neighbouring strings,
as far apart as a hand reaches. `keys` are the notes that sound
together, the lowest first, and `at` is the event that starts last. Its text names them:
`one player cannot hold C2 and E2 at once at 7`.

Give one of the notes to a second track, or move it by an octave.

## Errors of the timeline

| Error | From | What is wrong |
|---|---|---|
| `InvalidAudio { at }` | `Part::audio` | the sample at `at` is NaN or an infinity |
| `InvalidSampleRate(rate)` | `Timeline::add` | the part has this rate, the timeline another |
| `InvalidStart { start, at }` | `Timeline::add` | the part starts before 0 |
| `InvalidGain { gain_db, at }` | `Timeline::add` | its gain is not finite or above 48 dB |
| `InvalidPan { pan, at }` | `Timeline::add` | its pan is outside −1 to 1 |
| `InvalidStereo { level_db, delay }` | `Timeline::stereo` | a level outside 0 to 48 dB or a delay outside 0 to 10 ms |
| `InvalidRoom { amount }` | `Timeline::room` | an amount outside 0 to 1 |

From `Timeline::add`, `at` is how many parts were added before.

## Errors of a tune

[`arrange::chords`, `key`, `downbeat`](arranging.md#chords-for-a-tune) and
[`strums`](arranging.md#strums) return a `TuneError`. `at` is a place in the list named. The longest tune is 100 000 quarter notes.

| `TuneError` | What is wrong |
|---|---|
| `Quarter { quarter }` | not a multiple of 4 from 4 to 2^20 |
| `Note { at }` | a note before tick 0 or before the end of the one before it, of a length below 0, or past the longest tune |
| `End { end }` | before the end of the last note, or past the longest tune |
| `Signature { signature }` | more than 7 sharps or flats: not from -7 to 7 |
| `Downbeat { downbeat }` | further from tick 0 than the longest tune |
| `MetreChange { at }` | before tick 0 or the change before it, or past the longest tune |
| `Caesura { at }` | a start or a length below 0, or past the longest tune |
| `From { from }` | strums from further from tick 0 than the longest tune |

You get the first of these, in this order. For chant the downbeat, the changes of metre and
the caesuras are not looked at. A
metre whose bar is not in whole ticks is no error: the first then counts as 4/4, a change as
none.

## Errors of a hand

`left_hand`, `right_hand`, `fingerstyle`, `track_chords` and `track_key` of
[`chiff::arrange`](arranging.md#left-hand) return a `HandError`. `at` is a place among the
track's events.

| `HandError` | What is wrong |
|---|---|
| `Instrument` | a hand on another instrument than the piano, the harpsichord, the organ and the harp; `RightFigure::Fuller` on another than the piano; `fingerstyle` on another than the guitar |
| `Style` | neither a melody nor a harmony; for a right hand also a harmony without a lead |
| `LowerHand { at }` | the track has a lower hand already |
| `Event { at }` | a hit, or a note or a chord that starts before 0 or has no length |
| `Bars` | fewer than two bar starts, one before 0 or not after the one before it, beats not 1 to 16, a division not 1 to 4; to find chords or a key, also more than 100 000 quarter notes |

A track with no note in the bars is otherwise no error; it stays as it is.
