# Piano

`Instrument::Piano`: a grand piano, a felt hammer striking a string of
each note's unison, at note loudness. The struck string's partials
ring as resonators, the other strings of the unison ring along, and the
force on the bridge drives a soundboard. Model:
`crates/chiff/src/instrument/piano/`, on the modal string of `synth/`.

- **Plays**: notes, each with its own attack. No runs, chords or
  tonguing.
- **Options**: none. The hammer always strikes at 3 m/s, Tontreffer's
  default; there is no option for how hard a key is played.
- **Length**: ends at the length (one sample short where the sample
  count at half the rate is odd), the ringing strings faded over 80 ms
  within it ([a note's length](../concepts.md#a-notes-length)). Nothing
  rings on past the length: the piano has no tail.

## Seed

The seed varies the knock of the action, a short noise at the start of
the note; the strings and the soundboard are the same whatever the
seed. Seed 0, the default, gives Tontreffer's knock, which depends on
the pitch alone; any other seed gives a knock of its own, so repeated
notes of one pitch can knock differently.

## Fitted to

The radiation of the soundboard, the decay times, the voicing, the
unison, the swell and the knock of the action are fitted to the
Steinway B of the University of Iowa Musical Instrument Samples; the
strings' inharmonicity follows a Steinway D (Jaatinen and Pätynen
2022). See [credits](../../CREDITS.md).
