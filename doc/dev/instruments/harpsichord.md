# Harpsichord: how it works

- **Use it:** [harpsichord](../../instruments/harpsichord.md)
- **Code:** `crates/chiff/src/instrument/harpsichord/`, on the modal string of `synth/`
- **Recipes:** [release](../../../tuning/harpsichord/README.md) and [stops](../../../tuning/harpsichord-stops/README.md): the recordings, the fit and how close it comes

## Strings

The strings of each key are plucked by quills at once. Their partials ring as resonators
and drive a soundboard together; the highest partials, the click of the quill, ring at
the full sample rate.

Two 8′ stops drawn together make each partial as strong as the two add up to in power,
from the attack on. The lute stop has strings of its own here, where most instruments
mute one of the 8′ choirs, so it can be drawn with both.

## Release

`Sound::Release` of a note is what sounds when its key is let go at the
note's length: the strings, damped, fall by 1/e in 140 ms at C2, 36 ms at
C4 and 18 ms at C6, and the jacks fall back with a short noise. It starts
from the state of the strings, the soundboard and the filters at that
sample, computed, not searched for in a render, at the level of the note:
put on the sample after the held note, it
goes on without a step. It lasts 400 ms, whatever the note's length;
below B♭2 longer the lower the note, 562 ms at F2, 812 ms from C2 down.
In a track each note has its own ([how notes end](../../tracks.md#how-notes-end)).

Known limits: every jack falls back alike, whatever the note's length;
the quill brushing the string on its way back is not modelled. A string
of the lute stop is damped as the others are when its key is let go.
