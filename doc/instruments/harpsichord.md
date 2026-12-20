# Harpsichord

`Instrument::Harpsichord`: a harpsichord with two 8' choirs and one 4',
the three strings of each key plucked by quills at once, at note
loudness. Their partials ring as resonators and drive a soundboard
together; the highest partials, the click of the quill, ring at the full
sample rate. Model: `crates/chiff/src/instrument/harpsichord/`, on the
modal string of `synth/`.

- **Plays**: notes, each with its own attack. No runs, chords or
  tonguing.
- **Options**: none.
- **Length**: ends at the length (one sample short where the sample
  count at half the rate is odd), faded over 80 ms within it
  ([a note's length](../concepts.md#a-notes-length)).

## Seed

The seed varies the thud of key and jack, a short noise at the start of
the note; the strings and the soundboard are the same whatever the
seed. Seed 0, the default, gives Tontreffer's thud, which depends on
the pitch alone; any other seed gives a thud of its own, so repeated
notes of one pitch can thud differently.

## Fitted to

Where the quill plucks, how the partials decay, how the tone swells in
and the thud of key and jack are fitted to the French, Flemish and an
unnamed harpsichord of the Versilian Community Sample Library (CC0); see
[credits](../../CREDITS.md).
