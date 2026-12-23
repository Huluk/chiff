# Harpsichord

`Instrument::Harpsichord`: a harpsichord with two 8' choirs and one 4',
the three strings of each key plucked by quills at once, at note
loudness. Their partials ring as resonators and drive a soundboard
together; the highest partials, the click of the quill, ring at the full
sample rate. Model: `crates/chiff/src/instrument/harpsichord/`, on the
modal string of `synth/`.

- **Plays**: notes, each with its own attack, and their
  [releases](#release); [chords](../articulation.md#chords), their keys
  struck together. No runs or tonguing.
- **Options**: none.
- **Length**: ends at the length (one sample short where the sample
  count at half the rate is odd), faded over 80 ms within it
  ([a note's length](../concepts.md#a-notes-length)).

## Release

`Sound::Release` of a note is what sounds when its key is let go at the
note's length: the strings, damped, fall by 1/e in 130 ms at C2, 36 ms at
C4 and 18 ms at C6, and the jacks fall back with a short noise. It starts
from the state of the strings, the soundboard and the filters at that
sample, computed, not searched for in a render, at the level of the note
rendered for 580 ms or more: put on the sample after the held note, it
goes on without a step. It lasts 400 ms, whatever the note's length;
below B♭2 longer the lower the note, 539 ms at F2, 754 ms from C2 down.
The planner places it with
[`NoteEnd::Release`](../planner.md#note-ends).

Known limits: every jack falls back alike, whatever the note's length;
the quill brushing the string on its way back is not modelled.

## Seed

The seed varies the thud of key and jack, a short noise at the start of
the note; the strings and the soundboard are the same whatever the
seed. It varies the noise of the jacks in a release too. Seed 0, the default, gives Tontreffer's thud, which depends on
the pitch alone; any other seed gives a thud of its own, so repeated
notes of one pitch can thud differently.

## Fitted to

Where the quill plucks, how the partials decay, how the tone swells in
and the thud of key and jack are fitted to the French, Flemish and an
unnamed harpsichord of the Versilian Community Sample Library (CC0). How fast the strings are damped and the
noise of the jacks falling back are fitted to the releases of its
French, unnamed, Italian and English harpsichords (CC0), as the medians
over them; the Flemish one's, recorded from afar, decay with the room. See
[credits](../../CREDITS.md).
