# Claves

`Instrument::Claves`: two hardwood sticks struck together, at hit
loudness ([loudness](../concepts.md#loudness)). Model:
`crates/chiff/src/instrument/claves/`, on the hits of `synth/`. Not in
the first version ([roadmap](../roadmap.md#later-versions)).

- **Plays**: hits (`Sound::Hit`), plain or accented, and tracks of them
  (`Style::Hits`). No notes, runs or chords.
- **Options**: none.
- **Length**: 250 ms, whatever the strength and seed
  (`Hit::length_of`), faded out over its last 10 ms.
- **Sound**: five damped partials from 1.8 to 4.7 kHz, a short noise of
  the sticks from 2.5 to 7 kHz and three early reflections 7 to 23 ms
  late. The accented hit is 5 dB louder, its partials from the octave
  up and its noise 3 dB stronger. At a low sample rate the partials at
  or above 0.45 of it are left out, and the noise's band is cut there.

## Seed

The seed varies the noise of the sticks; the partials and the
reflections are the same whatever the seed. Seed 0, the default, gives
Tontreffer's hit; any other seed gives a noise of its own.

## Fitted to

The partials and the noise's band and decay are fitted to a hit of the
claves of the Versilian Community Sample Library (CC0); the noise's
level, the accent and the reflections are set by ear. See
[credits](../../CREDITS.md).
