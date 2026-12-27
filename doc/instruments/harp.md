# Harp

`Instrument::Harp`: a concert harp or a [folk harp](#folk-harp), each
string plucked by a fingertip, alone or rolled in a chord, at note loudness. Model:
`crates/chiff/src/instrument/harp/`, on the plucked and modal strings of
`synth/`.

- **Plays**: notes and chords ([articulation](../articulation.md#chords)),
  each string with its own attack. No runs or tonguing.
- **Options**: `kind`, `Concert` (the default) or `Folk`
  ([below](#folk-harp)).
- **Length**: a string rings for the length, then a hand stops it, over
  300 ms ([release](#release),
  [a note's length](../concepts.md#a-notes-length)).

## Folk harp

`HarpKind::Folk` has strings of its own, those of one folk harp, C2 to A6;
outside that range the nearest is tuned to the note. Its small body hardly
radiates the fundamentals of some strings below C3, so low notes have less
depth than the concert harp's.

A left hand made up for it plays [strong and weak
beats](../planner.md#left-hand) unless told otherwise, one for the concert harp
open chords. Rolls, accents and the seed are as on the concert harp.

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

## Rolls

The natural roll is a guess, not a fit: no recording of rolled chords
is at hand to measure. A finger plucks one string after another, 35 ms
apart, slower than a pick sweeps across a guitar's strings, each string
up to 5 ms early or late by its place in the roll so that it does not
sound mechanical. The last of n strings starts (n − 1) × 35 ms after the
first, give or take 5 ms (280 ms for 9 notes). A falling roll is the
rising one mirrored: the same starts in reverse.

Rolls can be long, so leave room for the roll in the chord's length: a
chord too short for it is [`InvalidSpread`](../errors.md#invalidspread).
`Chord::natural_offsets` gives the starts.

## Release

`Sound::Release` is what sounds of a note or a chord let go: the hand stops the
strings, which fall by 20 dB within about 65 ms, all pitches and partials alike,
and the [board](#board) rings out. A chord's strings are stopped at once; one not
yet plucked by then stays silent. In a track each note is
stopped at its written end, so write a string that is to ring on as long as it
rings. Left hands made up by [`chiff::arrange::left_hand`](../planner.md#left-hand) in
`Broken`, `OpenFifths` and `OpenChords` are written so.

Both harps share the time, 28 ms to 1/e. It is measured on one harp, from C3 up;
lower strings, longer and heavier, are assumed to stop as fast. Left out: the
touch of the hand, and the faint sound that stays in the recordings some 20 dB
down, from the room and the strings still open.

## Accents

The accented string and every string of the same pitch are plucked
`boost_db` stronger ([accents](../articulation.md#accents)).

## Seed

No two plucks of a string are alike, and the seed says which one sounds: each
partial is a little stronger or weaker (by 2 to 5 dB, the fundamental by 0.4) and
falls faster or slower (by some 20 %) than the string's on the whole. The
loudness stays. The same seed gives the same pluck, and a release fits the note of
its seed.

In a track each note is plucked anew only with
[`Variation::PerSound`](../planner.md) (`"variation": "per_sound"`); by default all
have the track's seed, and a pitch repeated sounds alike. The roll's unevenness is
fixed by place, whatever the seed.

## Fitted to

How strings are stopped is measured for both harps on 656 partials in the
recordings of HARPSET (Lucía Mena García, 2026, CC BY 4.0).

The folk harp's strings are measured on Etherealwinds Harp II: Community Edition
(Versilian Studios, CC BY 4.0), the concert harp's on that of the Versilian
Community Sample Library (CC0), by the harp's
[recipe](../../tuning/harp/README.md). How much plucks differ is measured on the
folk harp, two plucks each of 58 strings at two strengths, and taken for both. The board's level and the slip off the
finger are chosen by hand. See [credits](../../CREDITS.md).
