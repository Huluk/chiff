# Claves: how it works

- **Use it:** [claves](../../instruments/claves.md)
- **Code:** `crates/chiff/src/instrument/claves/`, on the hits of `synth/`
- **Recipe:** none; what it is fitted to is [below](#fitted-to)

## Sound

Five damped partials from 1.8 to 4.7 kHz, a short noise of
the sticks from 2.5 to 7 kHz and three early reflections 7 to 23 ms
late. The accented hit is 5 dB louder, its partials from the octave
up and its noise 3 dB stronger. At a low sample rate the partials at
or above 0.45 of it are left out, and the noise's band is cut there.

## Fitted to

The partials and the noise's band and decay are fitted to a hit of the
claves of the Versilian Community Sample Library (CC0); the noise's
level, the accent and the reflections are set by ear. See
[credits](../../../CREDITS.md).
