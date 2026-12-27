# Notes on the instruments

Where each model is, and what its page leaves out. How its values were fitted is in
its recipe under `tuning/`, what was tried and not kept in
[tried and set aside](tried.md).

| Instrument | Model | Built |
|---|---|---|
| [Plain tone](../instruments/plain_tone.md) | `crates/chiff/src/instrument/plain_tone/` | on the additive synthesis of `synth/additive.rs` |
| [Harp](../instruments/harp.md) | `crates/chiff/src/instrument/harp/` | on the plucked and modal strings of `synth/` |
| [Piano](../instruments/piano.md) | `crates/chiff/src/instrument/piano/` | on the soundboard and the ringing strings of `synth/` |
| [Harpsichord](../instruments/harpsichord.md) | `crates/chiff/src/instrument/harpsichord/` | on the modal string of `synth/` |
| [Guitar](../instruments/guitar.md) | `crates/chiff/src/instrument/guitar/` |  |
| [Flute](../instruments/flute.md) | `crates/chiff/src/instrument/flute/` | on the additive tone of `synth/` |
| [Clarinet](../instruments/clarinet.md) | `crates/chiff/src/instrument/clarinet/` | on the additive tone of `synth/` |
| [Cello](../instruments/cello.md) | `crates/chiff/src/instrument/cello/` |  |
| [Organ](../instruments/organ.md) | `crates/chiff/src/instrument/organ/` | on the additive tone of `synth/` |
| [Voice](../instruments/voice.md) | `crates/chiff/src/instrument/voice/` | on the additive tone of `synth/` |
| [Claves](../instruments/claves.md) | `crates/chiff/src/instrument/claves/` | on the hits of `synth/` |
| [Metronome](../instruments/metronome.md) | `crates/chiff/src/instrument/metronome/` | on the hits of `synth/` |

## Piano

Up to revision 1 the piano was Tontreffer's to the bit, a hammer simulated
on a string. It was 10 to 20 dB duller above 3 kHz than recorded pianos, its
bass fell twice as fast and its treble several times too slowly, and it had
no emphasis. From revision 2 it is chiff's own.

## Guitar

A swing of a string that has fallen a millionth below the force of its
pluck is left out, and from revision 4 on the body is silent once its
resonances have died away after the last one: the samples are 0 from
there, where before they went on far below anything a sample can hold. A
long note that has died away renders as fast as its start.

## Clarinet

From revision 3 on the clarinet's breath differs from Tontreffer's in
values, not in code: 7 dB louder on the B♭ clarinet and 14 dB on the bass,
starting 3 dB stronger than it goes on (was 12), and on every note only
from below the note up (was above F6 alone). The kinds alone are chiff's own.

## Voice

From revision 2 on the voice differs from Tontreffer's in values, from
revision 4 on also in code:
F1 to F4 0.6 as wide, harmonics that waver more (9 % for a man, 12 % for a
woman, was 4 %), more drift (11 cents, was 4), less shimmer (3.5 % and 1.2 %,
was 6 %), a woman's jitter and shimmer no longer lower at high notes, a vibrato
that hardly brightens (n ^ 0.05, was 0.2) and is of another depth in each take
and starts elsewhere in its cycle. From revision 3 on the man's formants are
0.93 as high, and the vibrato swings 85 cents (was 70) at a rate the seed moves
by 0.3 Hz (was 5.2 to 6.2 Hz). From revision 4 on a room that takes too much
of the fundamental is drawn anew ([blend](../instruments/voice.md#blend)). From revision 5 on a
single note drifts around its own pitch from 1.6 s on; before, all of it
stayed as far off as it had drifted over its first 0.8 s. Revision 6 draws
some personas otherwise, about three in ten, mostly in one trait. Revision 7
has another random generator: each seed's take is another, and each persona
is somebody else ([personas](../instruments/voice.md#what-a-seed-promises)).
Revision 9 is computed faster: its level is worked out from its harmonics,
no longer measured, and it sounds the same; the personas stayed who they were.
