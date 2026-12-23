# Guitar

`Instrument::Guitar`: an acoustic guitar of steel or nylon strings,
each string plucked by a pick or a fingertip, alone or strummed in a
chord, at note loudness. Model: `crates/chiff/src/instrument/guitar/`,
on the plucked and modal strings of `synth/`.

- **Plays**: notes and strummed chords
  ([articulation](../articulation.md#chords)), each string with its own
  attack. No runs or tonguing.
- **Options**: `strings`, steel (the default) or nylon; `attack`, pick
  or finger. With no attack (the default) a note alone is plucked with
  a finger, and the strings choose a strum's: a pick on steel, a finger
  on nylon. A pick pushes a note alone aside 2 ms before it lets go, so
  the note does not start on its tick; a note of at most 2 ms with a
  pick is silent. In a strum the finger is a thumb brushing across the
  strings, a little softer than a fingertip plucking a note alone.
- **Length**: ends at the length (one sample short where the sample
  count at half the rate is odd), the ringing strings faded over 80 ms
  within it ([a note's length](../concepts.md#a-notes-length)).

## Highest pitch

See the [table of highest pitches](README.md#highest-pitch).

## Strums

`Direction::Rising` is the down-stroke, from the lowest string;
`Falling` the up-stroke, from the highest.

- **With a pick** the hand speeds up as it sweeps across the strings:
  13, 11, 9, 8 and then 7 ms from one string to the next, so the sixth
  string sounds 48 ms after the first. These are the medians of 46
  recorded chords of four to six strings, whose gaps range from 6 to 16
  ms. The up-stroke takes the same gaps from the highest string.
- **With the thumb** the pace is steady: about 20 ms a string, each gap
  up to 4 ms longer or shorter, so the sixth string sounds about 100 ms
  after the first. This is a guess by ear, as no recording of a strum
  with the fingers was at hand. Each gap belongs to the string's place
  by pitch, so an up-stroke's gaps are not the down-stroke's reversed.

Leave room for the strum in the chord's length: a chord too short for
it is [`InvalidSpread`](../errors.md#invalidspread).
`Chord::natural_offsets` gives the starts.

## Accents

The accented string and every string of the same pitch are set going
`boost_db` stronger ([accents](../articulation.md#accents)).

## Emphasis

A string played with [emphasis](../articulation.md#emphasis) is brighter
and slips off the finger or pick quicker, a gentle one duller and slower;
a pick ticks up to 3 dB louder or softer. A guess, not fitted. The pick
on steel, bright already, changes least.

## Seed

Seed 0, the default, is the guitar of Tontreffer, the app chiff comes
from. Any other seed draws the guitar's random parts anew: the tick of
the pick, the rustle of the fingertip and, in a strum with the thumb,
the unevenness of each gap. So strums and notes repeated with other
seeds differ a little, while the length, the loudness and the ranges
above stay the same; the same seed always gives the same sound. A
pick's strum keeps its gaps whatever the seed, as they are measured,
not drawn.

## Fitted to

- The steel strings' decays, losses, softening, strike points and
  inharmonicity: Shinyguitar (Karoryfer Samples, CC0), an archtop with
  steel strings, idealised so that the tone changes smoothly from low
  to high, with a fuller low end like a flat-top's.
- The pick and its strum: chords strummed with a metal pick on a Yamaha
  steel-string guitar (NoiseCollector, Freesound, CC BY 3.0).
- The fingertip's release and rustle: the guitar of the University of
  Iowa Musical Instrument Samples (free to use without restrictions).
- The nylon strings' decays, losses, softening, strike points and
  inharmonicity: the classical guitar of the Philharmonia Orchestra's
  sound samples (free to use, not to be sold or made available as they
  are), checked against the Iowa guitar.

The values are fitted to these recordings; the recordings themselves
are not part of chiff. See [credits](../../CREDITS.md).
