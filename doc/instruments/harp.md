# Harp

`Instrument::Harp`: a concert harp, each string plucked by a fingertip,
alone or rolled in a chord, at note loudness. Model:
`crates/chiff/src/instrument/harp/`, on the plucked and modal strings of
`synth/`.

- **Plays**: notes and chords ([articulation](../articulation.md#chords)),
  each string with its own attack. No runs or tonguing.
- **Options**: none.
- **Length**: ends at the length (one sample short where the sample
  count at half the rate is odd), the ringing strings faded over 80 ms
  within it ([a note's length](../concepts.md#a-notes-length)).

## Highest pitch

The harp renders from 1 Hz to below 0.45 of the rate it renders at,
with its string's first partial below that too, as its strings keep no
partial above it. It renders at half the sample rate for even rates from
32 kHz, else at the sample rate: below 9 922.5 Hz at 44.1 kHz, 10 800 Hz
at 48 kHz. Any other pitch is
[`InvalidPitch`](../errors.md#invalidpitch).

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

## Accents

The accented string and every string of the same pitch are plucked
`boost_db` stronger ([accents](../articulation.md#accents)).

## Seed

The harp has no random parts, so the seed changes nothing: its roll's
unevenness is fixed by place, and the rustle of its strings depends on
the pitch alone.

## Fitted to

The strings' decays, losses, softening, strike points and inharmonicity
and the fingertip's release are fitted to the concert harp of the
Versilian Community Sample Library (CC0); see [credits](../../CREDITS.md).
