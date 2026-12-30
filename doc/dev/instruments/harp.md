# Harp: how it works

- **Use it:** [harp](../../instruments/harp.md)
- **Code:** `crates/chiff/src/instrument/harp/`, on the plucked and modal strings of `synth/`
- **Recipe:** [harp](../../../tuning/harp/README.md): the recordings, the fit and how close it comes

## Strings

Each string is one of a recorded harp, plucked at medium strength: 23 of a
concert harp, E1 to F7, and 58 of a folk harp, one for every semitone and each
the mean of two plucks. A note plays the nearest one, tuned to its pitch. Every partial has its own pitch, level, phase and decay, and
most swing in two ways at once, which fall at different speeds and beat. So the
timbre differs a little from string to string, as on a harp, and a note falls
quickly at first and slower after.

Four things are not as recorded:

- each string's partials are drawn half way, in level and decay, to those of its
  neighbours, so that none stands out;
- all strings are equally loud;
- a fundamental lies at most 12 dB below its note 60 ms after the pluck, so
  that low notes are heard at their pitch;
- partials that are gone within some 50 ms, and on a few strings all but the
  fundamental, are turned down where their peak would keep the note quieter than
  others.

A string slips off the fingertip within 12 ms at C3 and below, 6 ms at D4 and
3 ms from A♯4 up.

## Board

The string sets a board ringing, with the resonances of the piano's but without
its noise. Only what the board rings by itself is added, as the recorded strings
hold what it does to their partials. It is gone within 0.9 s and carries on
under strings that a hand stops.

## Emphasis

[Emphasis](../../articulation.md#emphasis) changes a string's partials, not its
level (`pressed` in `synth/plucked.rs`). At 1, and at −1 the other way round:

- **Brighter**: partials an octave above the string's pitch gain 11 dB, those two
  octaves above and more 12 dB. On strings below 400 Hz this counts from 400 Hz up.
- **Dying away sooner**: up to 1 kHz the partials fall 1.4 to 1.8 times as fast, at
  4 kHz hardly faster.
- **Slipping off sooner**: in half the time, at −1 in twice the time, so that the start
  is sharper or softer.

The string is then set as strong as before 60 ms after the pluck, so the balance
in a chord stays. At 1 one note in eight, most from A♯4 up, is 0.5 to 2.4 dB
quieter and the concert harp's F6 4.2, as their peak keeps them from full loudness;
going further would cost more. On the folk harp's C4 the
beat of the fundamental hides that it falls sooner. The roll's speed stays the
same. Where the values come from and how far they are extrapolated:
[recipe](../../../tuning/harp/README.md#emphasis).

## Rolls

The natural roll is a guess, not a fit: no recording of rolled chords
is at hand to measure. A finger plucks one string after another, 35 ms
apart, slower than a pick sweeps across a guitar's strings, each string
up to 5 ms early or late by its place in the roll so that it does not
sound mechanical. The last of n strings starts (n − 1) × 35 ms after the
first, give or take 5 ms (280 ms for 9 notes). A falling roll is the
rising one mirrored: the same starts in reverse.

That is seed 0. Any other seed draws a roll of its own (`roll.rs`), as the
[guitar's strum](guitar.md) does; the amounts were chosen by ear, listed in the
recipe's [`inputs.toml`](../../../tuning/harp/inputs.toml):

- **Speed**: the whole takes 0.5 to 1 times as long as that of seed 0, 0.71 at the
  middle, some 25 ms from string to string. Never longer, so that a chord with
  room for the roll of seed 0 has room for all.
- **Gaps**: each differs from the others by 0.45 octaves, one standard deviation.
- **Levels**: each string is stronger or weaker by 3 dB, one standard deviation,
  before an accent, also where the caller gives the offsets. The chord as a whole
  stays as loud.

No draw goes beyond two standard deviations.

Rolls can be long, so leave room for the roll in the chord's length: a
chord too short for it is [`InvalidSpread`](../../errors.md#invalidspread).
`Chord::natural_offsets` gives the starts.

### Chords placed note by note

The arrangers and ornaments write a rolled chord as notes, each a sound of its own
(`placed` in `roll.rs`). A seed other than 0 draws these too, by the chord's own seed
(`roll_seed` in `plan/rules.rs`: the track's, or with `Variation::PerSound` one from its start
and its pitches). From string to string, in ms:

| Chord | Seed 0 | Other seeds, on the whole | A single gap |
|---|---|---|---|
| left hand, a chord held | 28 | 14 to 28 | 7 to 30 |
| `OpenChords`, `Rising` | 60 | 31 to 60 | 31 to 80 |
| `StrongAndWeak` | 35 | 31 to 45 | 31 to 60 |
| `Ornament::RolledChord` | 22 | 11 to 22 | 5 to 30 |
| `Ornament::FallingChord` | 45 | 35 to 45 | 35 to 60 |

The planner takes notes up to 30 ms apart for one chord and levels them so. The limits keep
each chord on the side of that on which it is written; that is why `StrongAndWeak` may be
slower too. The levels differ as in a roll, by 3 dB, but the strings
together, as the planner levels them, stay as strong. The tune's own note under an ornament
keeps its time and its level.

A chord event in a harmony is struck at once. Another seed plucks each string but
the highest later, by 3 ms, one standard deviation, at most 6.

## Release

`Sound::Release` is what sounds of a note or a chord let go: the hand stops the
strings, which fall by 20 dB within about 65 ms, all pitches and partials alike,
and the [board](#board) rings out. A chord's strings are stopped at once; one not
yet plucked by then stays silent. In a track each note is
stopped at its written end, so write a string that is to ring on as long as it
rings. Left hands made up by [`chiff::arrange::left_hand`](../../arranging.md#left-hand) in
`Broken`, `OpenFifths` and `OpenChords` are written so.

Both harps share the time, 28 ms to 1/e.

## Seed

No two plucks of a string are alike, and the seed says which one sounds: each
partial is a little stronger or weaker (by 2 to 5 dB, the fundamental by 0.4) and
falls faster or slower (by some 20 %) than the string's on the whole. The
loudness stays. The same seed gives the same pluck, and a release fits the note of
its seed.

In a track each note is plucked anew only with
[`Variation::PerSound`](../../tracks.md#variation) (`"variation": "per_sound"`); by default all
have the track's seed, and a pitch repeated sounds alike. What it changes in a
chord: [Rolls](#rolls).
