# Flute: how it works

- **Use it:** [flute](../../instruments/flute.md)
- **Code:** `crates/chiff/src/instrument/flute/`, on the additive tone of `synth/`
- **Recipe:** none; what it is fitted to is [below](#fitted-to)

## Blend

Each kind plays alone where it was recorded best: the bass flute up to
C3, the alto at F♯3, the concert flute from C4 to F♯6 and the piccolo
from C7. Between, the kind below hands over to the next over the six
semitones up to it, their harmonics averaged in dB.

## Vibrato

A note's pitch swings from 300 ms after its start, growing to its full
depth over 300 ms more; a note shorter than 300 ms does not swing. The
whole vibrato, share 1, is as recorded: ±12.5 cents at 4.7 Hz on the
concert flute, ±17 cents at 4.5–4.6 Hz on the bass and alto flute,
±5.6 cents at 5.3 Hz on the piccolo, averaged by share in a blend. A
smaller share swings as much shallower, at the same rate; Tontreffer's
medium and light vibrato are the shares 40/70 and 15/70.

The harmonics swell with the pitch, the higher ones more, and wander
more; the breath swells with it too, by 0.15 dB per cent below 1 kHz up
to 0.53 above 8 kHz. The larger the share, the louder the breath (up to
8 dB at 1, never above 25 dB under the tone) and the more it wanders;
this holds for short notes too.

Every note of a run starts its own vibrato, slurred ones too. A slurred
note is read from its layer past its held attack, so its vibrato is
already running when it is heard: it sets in sooner, by the part of its
layer skipped, and a short slurred note can swing a little.

## Length

A note is blown for the length, then its tone fades out
over 80 ms and its breath over 150 ms
([a note's length](../../concepts.md#a-notes-length)). In a run, and in a
track, a note before a rest and the last fade out over 80 ms, tone and
breath alike; the others over 50 ms up to where the next begins. A note before
a slurred one fades instead over the slur's crossfade, 70 to 110 ms by
pitch, which ends after the slurred note starts.

## Runs

Each note of a run speaks as the flute would at its place: a tongued
note quicker than its own attack, a slurred one crossfading from the
note before over 70–110 ms by register, the next setting in before the
one before has gone. A tongued note sounding longer than 550 ms goes on
as a note of the flute's own attack, so a long note sounds the same
however it began.

## Fitted to

The harmonics, attacks, delays of the overtones, vibrato, flutter and
breath of the bass, alto and concert flute are fitted to the University
of Iowa Musical Instrument Samples, the piccolo's harmonics to
good-sounds (CC BY 4.0) and its vibrato depth and rate to VSCO 2
Community Edition (CC0), the attacks of tongued notes and the
crossfades of slurs to the URMP dataset (CC0) and the AMT flute set
(CC BY 4.0); see [credits](../../../CREDITS.md).
