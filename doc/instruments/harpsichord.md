# Harpsichord

`Instrument::Harpsichord`: a harpsichord with two 8′ choirs, a 4′ and a
lute stop to draw as on an organ, the strings of each key plucked by
quills at once, at note loudness. Their partials ring as resonators and drive a soundboard
together; the highest partials, the click of the quill, ring at the full
sample rate. Model: `crates/chiff/src/instrument/harpsichord/`, on the
modal string of `synth/`.

- **Plays**: notes, each with its own attack, and their
  [releases](#release); [chords](../articulation.md#chords), their keys
  struck together. No runs or tonguing.
- **Options**: `registration`, the stops drawn
  (`HarpsichordRegistration::FULL` by default).
- **Stops**, one string of every key each (`HarpsichordStop::ALL`, with
  `footage()`):

  | Stop | C | Sound |
  |---|---|---|
  | `Back8` | `back_8` | the 8′ plucked further from the end of its strings: round |
  | `Front8` | `front_8` | the 8′ plucked nearer their end: more nasal |
  | `Choir4` | `choir_4` | strings an octave higher |
  | `Lute8` | `lute_8` | an 8′ muted by pads (buff stop, Lautenzug): dry, its overtones soon gone |

  Any set of them but none sounds, notes, chords and releases alike:
  the 4′ alone sounds an octave up; an empty registration is
  [`InvalidRegistration`](../errors.md#invalidregistration). Four
  presets: `SINGLE` (the back 8′), `DOUBLE` (both 8′), `FULL` (both and
  the 4′), `LUTE`. A note is as loud whatever is drawn: more stops change
  its colour, not its level.
- **Length**: ends at the length (one sample short where the sample
  count at half the rate is odd), faded over 80 ms within it
  ([a note's length](../concepts.md#a-notes-length)).

## Release

`Sound::Release` of a note is what sounds when its key is let go at the
note's length: the strings, damped, fall by 1/e in 140 ms at C2, 36 ms at
C4 and 18 ms at C6, and the jacks fall back with a short noise. It starts
from the state of the strings, the soundboard and the filters at that
sample, computed, not searched for in a render, at the level of the note
rendered for 580 ms or more: put on the sample after the held note, it
goes on without a step. It lasts 400 ms, whatever the note's length;
below B♭2 longer the lower the note, 562 ms at F2, 812 ms from C2 down.
The planner places it with
[`NoteEnd::Release`](../planner.md#note-ends).

Known limits: every jack falls back alike, whatever the note's length;
the quill brushing the string on its way back is not modelled. A string
of the lute stop is damped as the others are when its key is let go.

## Seed

The seed varies the thud of key and jack, a short noise at the start of
the note; the strings and the soundboard are the same whatever the
seed. It varies the noise of the jacks in a release too. Seed 0, the default, gives a thud that depends on
the pitch alone; any other seed gives a thud of its own, so repeated
notes of one pitch can thud differently.

## Fitted to

Where the quills of each stop pluck, stop by stop, to recordings of one
choir alone ([recipe](../../tuning/harpsichord-stops/README.md)):

| Stop | Harpsichords |
|---|---|
| `Back8` | the Flemish, the English and the Italian of the Versilian Community Sample Library (CC0); Thomas Barton, 1709 (University of Edinburgh, CC BY 4.0) |
| `Front8` | Barton's; Luigi Baillon, 1755 (University of Edinburgh, CC BY 4.0) |
| `Choir4` | the Flemish |
| `Lute8` | the English, the same strings with the pads and without |

How two 8′ strings sound together follows Barton's with both drawn: each
partial as strong as the two add up to in power, from the attack on. The
4′ and the lute stop rest on one instrument each, so they are that one's
rather than typical; and the lute stop has strings of its own here, where
most instruments mute one of the 8′ choirs, so it can be drawn with both.

How the partials decay, how the tone swells in
and the thud of key and jack are fitted to the French, Flemish and an
unnamed harpsichord of the same library (CC0). How fast the strings are damped and the
noise of the jacks falling back are fitted to the releases of its
French, unnamed, Italian and English harpsichords (CC0), as the medians
over them; the Flemish one's, recorded from afar, decay with the room. See
[credits](../../CREDITS.md).
