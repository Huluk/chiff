# Instruments

One page per instrument: what it plays, its options and what it is
fitted to. Options are also in the rustdoc of each instrument's type;
the highest pitches are in [one table](#highest-pitch).

| Instrument | Plays | Status |
|---|---|---|
| [Plain tone](plain_tone.md) | notes | rendered |
| [Harp](harp.md) | notes, rolled chords | rendered |
| [Piano](piano.md) | notes | rendered |
| [Harpsichord](harpsichord.md) | notes | rendered |
| [Guitar](guitar.md) | notes, strummed chords | rendered |
| [Flute](flute.md) | notes, runs | rendered |
| [Clarinet](clarinet.md) | notes, runs | rendered |
| [Organ](organ.md) | notes, runs | rendered, with `chiff-organ` |
| [Voice](voice.md) | notes, runs | rendered, unstable, not in the first version |
| [Claves](claves.md) | hits | rendered, not in the first version |
| [Metronome](metronome.md) | hits | rendered, not in the first version |

An instrument that a build does not render answers a note with
[`Unsupported { .., Note }`](../errors.md#unsupported), and `revision`
gives 0 for it.

## Highest pitch

Each pitched instrument renders pitches from 1 Hz to below its limit;
any other pitch is [`InvalidPitch`](../errors.md#invalidpitch). The harp, the
piano and the guitar render at half the sample rate for even rates from
32 kHz, else at the sample rate, and the first partial of their string
must lie below the limit too. The harpsichord renders at half the rate as
well, but its limit is counted at the sample rate, where its synthesis
fails.

| Instrument | Below | At 44.1 kHz | At 48 kHz |
|---|---|---|---|
| Plain tone | half the sample rate | 22 050 Hz | 24 000 Hz |
| Harp | 0.45 of the rate it renders at | 9 922.5 Hz | 10 800 Hz |
| Piano | 0.45 of the rate it renders at | 9 922.5 Hz | 10 800 Hz |
| Harpsichord | a little above 0.45 of the sample rate | 19 848 Hz | 21 604 Hz |
| Guitar | 0.45 of the rate it renders at | 9 922.5 Hz | 10 800 Hz |
| Flute | half the sample rate | 22 050 Hz | 24 000 Hz |
| Clarinet | half the sample rate | 22 050 Hz | 24 000 Hz |
| Organ | its compass: keys F1 to C7 (MIDI 29 to 96), from 42.41 Hz, at any rate | 2 154.33 Hz | 2 154.33 Hz |
| Voice | its singer's compass: keys up to F6 (MIDI 89), from C1 (31.77 Hz) for a man, F2 (84.82 Hz) for a woman, at any rate (the nearest key decides: at the edges, the rounding) | 1 437.85 Hz | 1 437.85 Hz |
| Claves, metronome | no pitch | no pitch | no pitch |
