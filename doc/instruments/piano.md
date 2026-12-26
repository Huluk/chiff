# Piano

`Instrument::Piano`: a grand piano or an [upright](#upright), each key struck
softly to loudly, with the pedal up or down, at note loudness. Model:
`crates/chiff/src/instrument/piano/`, on the soundboard and the ringing
strings of `synth/`.

- **Plays**: notes, each with its own attack, and their
  [releases](#release); [chords](../articulation.md#chords), their keys
  struck together. No runs or tonguing.
- **Options**: `kind`, `Grand` (the default) or `Upright`
  ([below](#upright)); `pedal`, `Up` (the default) or `Down` ([below](#pedal)).
- **Emphasis**: how hard a key is struck ([below](#emphasis)).
- **Length**: a key is held for the length, then its damper falls, with
  the quiet noise of the action, over 300 ms, in the bass up to 406 ms.
  Keys above D♯6 have none and fade out over 2 s ([release](#release),
  [a note's length](../concepts.md#a-notes-length)).

## Strings

How loud each partial of a note starts and how fast it falls are tables,
over the keyboard and the partial's number, fitted to four grands. Each
partial falls in two parts, a fast one and a softer one that rings on, and
beats a little, as the two or three strings of a key are never quite in
tune.

The hammer strikes at about an eighth of the string: in the bass, every
eighth partial or so is weak.

What key, hammer and action knock is heard at the start of each note: a noise
from 120 Hz to 1.5 kHz, falling by 1/e in 60 ms, 25 dB below the note at C4 and
15 at C6, and in the treble the case, ringing below 500 Hz for about a fifth
of a second, 16 dB below the note at C6 and hardly heard below C5. Both keep
their place below the note at any emphasis.

## Upright

`PianoKind::Upright` has tables of its own for how loud its partials start and
how fast they fall, fitted to three uprights. Against the grand:

- its bass and tenor are duller, by some 3 to 10 dB from the sixth partial up;
  its treble, above C5, is brighter;
- its overtones fall about twice as fast at first, but more of each is left
  in the softer part that rings on;
- its bass strings are about twice as stiff, so their overtones lie sharper;
- its case rings along over the whole keyboard and 2.5 times as long: 72
  resonances from 48 to 480 Hz, the same for every key, swell for some 20 to
  80 ms, the lower the longer, and die away over half a second, 19 dB below
  the note at C4 and 14 at C6. Each key moves them a little differently, each
  seed by about 1 dB;
- the knock of its action is lower and shorter, 80 to 600 Hz, falling by 1/e
  in 20 ms, 24 dB below the note at C4;
- emphasis changes more of its upper partials when struck softly, see below.
  Case and knock keep their place below the note; the harder the strike, the
  sooner the case swells. Its hammer hits more softly, 20 dB below the note at
  an emphasis of 1, and no overtone starts at once.

The hammer's place, the pedal, the dampers and the noise of a release are the
grand's.

## Emphasis

[Emphasis](../articulation.md#emphasis) changes the tone, not the level. At
1 the partials are those of a fortissimo, at −1 those of a pianissimo,
and softer still, against the fundamental:

| Key | near | at 1 | at −1 |
|---|---|---|---|
| C2 | 1 kHz | +8 dB | −29 dB |
| | 2 kHz | +18 dB | −34 dB |
| C4 | 1 kHz | +4 dB | −14 dB |
| | 2 kHz | +13 dB | −29 dB |
| | 4 kHz | +23 dB | −29 dB |
| C6 | 2 kHz | +6 dB | −5 dB |
| | 4 kHz | +13 dB | −10 dB |

The harder the hammer strikes, the sooner it leaves the string and the
sooner the note is there: at 0 and below it swells in over 12 to 24 ms, at 1
its partials above 1.2 kHz sound at once, through the soundboard as the rest
of it.

Above 0 the hammer is heard hitting too: a push as long as it stays on the
string, ringing in the resonances of the soundboard. At 1 it lies 12 dB below
the note in the bass, 9 to 10 dB from C4 up; at 0 there is none.

The upright's own, fitted to three uprights:

| Key | near | at 1 | at −1 |
|---|---|---|---|
| C2 | 1 kHz | +8 dB | −14 dB |
| | 2 kHz | +16 dB | −24 dB |
| C4 | 1 kHz | +4 dB | −8 dB |
| | 2 kHz | +9 dB | −20 dB |
| | 4 kHz | +15 dB | −24 dB |
| C6 | 2 kHz | +4 dB | −5 dB |
| | 4 kHz | +11 dB | −15 dB |

What else the paragraphs above say of the attack, the knock and the hit is the
grand's.

## Pedal

With `PianoPedal::Down` all dampers are raised:

- the note's first partials lose their force more slowly, by a quarter to
  a half;
- the other strings ring along, softly: about 22 dB below the note in the
  bass, 40 dB around C4, 50 dB in the treble, those most that share a
  partial with it.

The note is still let go at its length, where the pedal comes up and all dampers
fall. A caller holds it for as long as the pedal is down, or leaves that to
the planner: [`Track::pedal`](../planner.md#the-pianos-pedal) takes the
times at which it is.

Each note brings the strings that ring along with itself: in a chord they
add up, and a key already held is not taken out.

## Release

`Sound::Release` of a note is what sounds when its key is let go at the
note's length: the damper falls on the strings, which fall by 1/e in 62 ms
at C2, 32 ms at C4 and 18 ms at C6, and the action falls back with a
quiet noise, some 45 dB below the note. It starts from the state of the
strings, the soundboard and the filters at that sample, computed, at the
level of the note: put on the sample after
the held note, it goes on without a step. It lasts 300 ms, whatever the
note's length; below F♯2 longer the lower the note, 360 ms at C2, 406 ms
from C1 down.

With the pedal down it is the pedal that comes up: the other strings are
damped too, each region of the keyboard as fast as its dampers.

Keys above D♯6 have no damper: their strings ring on as if held, for 2 s
at most, fading out over the last second. The planner places a release
after each note ([note ends](../planner.md#note-ends)).

## Known limits

- The pedal is up or down for a whole note: no half pedal, none pressed or
  lifted while a note sounds, and no noise of its own. No soft pedal.
- The dampers of the bass, which take about 0.1 s to land in the recordings
  of one grand, land at once.
- The knock of the hammer is 6 to 11 dB quieter around 1 kHz in the treble
  than recorded, and 1 to 4 dB below 500 Hz: as loud, its noise sounded like
  a snare drum.
- The upright's pedal and dampers are those of the grand, as only one of its
  recordings has usable releases and none a pedal.

## Seed

The seed varies the knock of the action, a short noise at the start of
the note, a little how the case rings, and the action's noise where a note
is let go; the strings and the soundboard are the same whatever the seed.
Seed 0, the default, depends on the pitch alone; any other seed gives a
knock of its own, so repeated notes of one pitch can knock differently.

## Against Tontreffer

Up to revision 1 the piano was Tontreffer's to the bit, a hammer simulated
on a string. It was 10 to 20 dB duller above 3 kHz than recorded pianos, its
bass fell twice as fast and its treble several times too slowly, and it had
no emphasis. From revision 2 it is chiff's own.

## Fitted to

- Levels, decay and emphasis: the Steinway B of the University of Iowa
  Musical Instrument Samples, the Steinway B and the Kawai of the
  Versilian Community Sample Library (CC0) and the Yamaha C5 of the
  Salamander Grand Piano (Alexander Holm, CC BY 3.0).
- The upright: the Meta Piano of Meta Open Sound, the Knight and the Yamaha
  upright of the Versilian Community Sample Library (all CC0).
- The pedal: that library's Steinway B, recorded with it up and down.
- How fast the dampers damp the strings and which keys have one: the
  releases of its Steinway B and Kawai; the noise of the action these and
  its Knight upright.
- The strings' inharmonicity follows a Steinway D (Jaatinen and Pätynen
  2022).

See the recipes of the [grand](../../tuning/piano/README.md) and the
[upright](../../tuning/upright/README.md) and the
[credits](../../CREDITS.md).
