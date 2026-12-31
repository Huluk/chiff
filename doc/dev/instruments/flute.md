# Flute: how it works

- **Use it:** [flute](../../instruments/flute.md)
- **Code:** `crates/chiff/src/instrument/flute/`, on the additive tone of `synth/`
- **Recipe:** [what emphasis changes](../../../tuning/flute/README.md); what the rest is
  fitted to is [below](#fitted-to)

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

## Emphasis

[Emphasis](../../articulation.md#emphasis) changes the level of each partial against the
fundamental, by note and Hz (`emphasis.rs`), in dB in proportion to the emphasis, each
kind by its own table. The note is then brought to note loudness as any other. At 0.8 the
partials are those of the recorded ff, at −0.8 those of the pp; 1 and −1 go a quarter
farther. The concert flute from C6 up has half the recorded change:

| Flute | Key | near | at 1 | at −1 |
|---|---|---|---|---|
| bass | C3 | 1 kHz | +6 dB | −18 dB |
| alto | C4 | 1 kHz | +5 dB | −20 dB |
| concert | C4 | 1 kHz | +9 dB | −19 dB |
| | D5 | 1.6 kHz | +6 dB | −13 dB |
| | C6 | 4 kHz | +3 dB | −5 dB |
| | A♯6 | 4 kHz | 0 dB | −6 dB |

From about F6 up a loud note is no brighter than a middling one.

- The piccolo was not recorded softly and loudly: it takes the concert flute's change from
  C6 up, which is a guess.
- One table serves with and without vibrato, fitted to both.
- Half the change up high is by ear: a high note needs strong blowing anyway, so there is
  less left to change (`high_tone` in the recipe's `inputs.toml`).
- The attack follows the emphasis from C6 up, by a share of it from G5: 0.26 of its own at 1,
  3.52 times at −1, in proportion on a log scale. The recorded ff speaks there in some
  30 ms, the pp in some 280
  ([measured](../../../tuning/flute/README.md#what-else-changes)). Below, the recordings
  differ little, and the attack stays. The delay of the overtones stays too.
- A gentle note's attack is made no longer than 380 ms, as a tongued note goes on as one of
  the flute's own attack at 500 ms ([Tonguing](#tonguing)). The shares of tongued notes
  go by the attack at their emphasis.
- The breath and the vibrato are the same at any emphasis. The recorded breath keeps its
  distance to the tone within about 5 dB.
- The concert flute's breath from D6 up is chosen by ear (`breath` in the recipe's
  `inputs.toml`): as fitted, each high note began with a blow of noise.

In a melody the notes of one pitch, seed and emphasis share a clip.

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
