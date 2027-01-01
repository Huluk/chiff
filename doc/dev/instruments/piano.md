# Piano: how it works

- **Use it:** [piano](../../instruments/piano.md)
- **Code:** `crates/chiff/src/instrument/piano/`, on the soundboard and the ringing strings of `synth/`
- **Recipes:** [grand](../../../tuning/piano/README.md) and [upright](../../../tuning/upright/README.md): the recordings, the fit and how close it comes

## Strings

How loud each partial of a note starts and how fast it falls are tables,
over the keyboard and the partial's number. Each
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
how fast they fall. Against the grand:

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

[Emphasis](../../articulation.md#emphasis) changes the tone, not the level. At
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

The upright's own:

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

With `PianoPedal::DOWN` all dampers are raised:

- the note's first partials lose their force more slowly, by a quarter to
  a half;
- the other strings ring along, softly: about 22 dB below the note in the
  bass, 40 dB around C4, 50 dB in the treble, those most that share a
  partial with it.

The note is still let go at its length, where the pedal comes up and all dampers
fall. A caller holds it for as long as the pedal is down, or leaves that to
a track: [`Track::pedal`](../../tracks.md#the-pianos-pedal) takes the
times at which it moves. The pedal is on each note and chord, as it is moved while one
plays; other instruments ignore it, so that a track can change its instrument and keep its
pedal.

In a track the planner tunes them as the session tunes their keys
(`Piano::strung`, not public), so they are in tune with the notes at any A4 and in
any temperament. A key that a keyboard map leaves out, or puts off the piano's
compass, has no string to ring along. The note's own partials follow from its Hz
and its string's stiffness alone; no tuning moves them.

Each note brings the strings that ring along with itself: in a chord they
add up, and a key already held is not taken out.

### Half pedal

Code: `dampers` in `piano/strings.rs`; fitted in
[piano-pedal](../../../tuning/piano-pedal/README.md).

Partly down, the dampers brush the strings. A note's swing falls in two parts once its key
is up, one quickly and the rest slowly, on top of its own losses. The strings that ring
along are brushed from the start and fall the same way.

| Pedal | How the strings fall | From |
|---|---|---|
| to 25 % | as with it up | guess |
| 25 to 50 % | between, by the ratio of the falls | guess |
| 50 % | as fitted, by key | recordings |
| 50 to 75 % | between, evenly to none | guess |
| from 75 % | as with it down | recordings at 76 % |

A release partly damped is cut at 2 s (`MAX_RELEASE`), fading over its second half. Low
notes would ring for longer than that.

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
at most, fading out over the last second. In a track each note has
its own release ([how notes end](../../tracks.md#how-notes-end)).

## Known limits

- The pedal is as far down for a whole note: none pressed or lifted while its key is down,
  and no noise of its own. No soft pedal.
- The dampers of the bass land at once.
- The upright's pedal and dampers are those of the grand.

How far it lies from the recordings is in the recipes of the
[grand](../../../tuning/piano/README.md#where-chiff-differs) and the
[upright](../../../tuning/upright/README.md#where-chiff-differs).

## Seed

The seed varies the knock of the action, a short noise at the start of
the note, a little how the case rings, and the action's noise where a note
is let go; the strings and the soundboard are the same whatever the seed.
Seed 0, the default, depends on the pitch alone; any other seed gives a
knock of its own, so repeated notes of one pitch can knock differently.

## History

Up to revision 1 the piano was Tontreffer's to the bit, a hammer simulated
on a string. It was 10 to 20 dB duller above 3 kHz than recorded pianos, its
bass fell twice as fast and its treble several times too slowly, and it had
no emphasis. From revision 2 it is chiff's own.
