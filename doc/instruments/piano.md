# Piano

`Instrument::Piano`: a grand piano, a felt hammer striking a string of
each note's unison, at note loudness. The struck string's partials
ring as resonators, the other strings of the unison ring along, and the
force on the bridge drives a soundboard. Model:
`crates/chiff/src/instrument/piano/`, on the modal string of `synth/`.

- **Plays**: notes, each with its own attack, and their
  [releases](#release); [chords](../articulation.md#chords), their keys
  struck together. No runs or tonguing.
- **Options**: none. How hard a key is played is the note's
  [emphasis](../articulation.md#emphasis): the hammer strikes at 3 m/s at
  0, Tontreffer's default, 1 m/s at -1 and 6 m/s at 1, by equal ratios
  between. A harder stroke is brighter, at the same loudness: the felt
  model gives that below 3 m/s, above it and in the treble the voicing
  opens with the square root of the speed, by judgement, not fitted. The
  string keeps its pitch.
- **Length**: ends at the length (one sample short where the sample
  count at half the rate is odd), the ringing strings faded over 80 ms
  within it ([a note's length](../concepts.md#a-notes-length)). Nothing
  rings on past the length: the piano has no tail.

## Release

`Sound::Release` of a note is what sounds when its key is let go at the
note's length: the damper falls on the strings, which fall by 1/e in 62 ms
at C2, 32 ms at C4 and 18 ms at C6, and the action falls back with a
quiet noise, some 45 dB below the note. It starts from the state of the
strings, the soundboard and the filters at that sample, computed, at the
level of the note rendered for 580 ms or more: put on the sample after
the held note, it goes on without a step. It lasts 300 ms, whatever the
note's length; below F♯2 longer the lower the note, 360 ms at C2, 406 ms
from C1 down.

Keys above D♯6 have no damper: their strings ring on as if held, for 2 s
at most, fading out over the last second. The planner places a release
with [`NoteEnd::Release`](../planner.md#note-ends).

Known limits: there is no pedal but the planner's, which holds the
struck strings on ([expression](../planner.md#expression)); the dampers of the bass, which take
about 0.1 s to land in the recordings of one grand, land at once.

## Seed

The seed varies the knock of the action, a short noise at the start of
the note; the strings and the soundboard are the same whatever the
seed. Seed 0, the default, gives Tontreffer's knock, which depends on
the pitch alone; any other seed gives a knock of its own, so repeated
notes of one pitch can knock differently. It varies the noise of the
action in a release too.

## Fitted to

The radiation of the soundboard, the decay times, the voicing, the
unison, the swell and the knock of the action are fitted to the
Steinway B of the University of Iowa Musical Instrument Samples; the
strings' inharmonicity follows a Steinway D (Jaatinen and Pätynen
2022). How fast the dampers damp the strings and which keys have one are
fitted to the releases of the Steinway B and the Kawai grand of the
Versilian Community Sample Library (CC0), the noise of the action to
these and its Knight upright. See [credits](../../CREDITS.md).
