# Instruments

One page per instrument: what it plays, its options and how it behaves. Options are also in the rustdoc of each instrument's type;
the highest pitches are in [one table](#highest-pitch), and how the
models are built and what was tried in
[notes on the instruments](../dev/instruments/README.md).

| Instrument | Plays | Status |
|---|---|---|
| [Plain tone](plain_tone.md) | notes | rendered |
| [Harp](harp.md) | notes, rolled chords | rendered |
| [Piano](piano.md) | notes, chords | rendered |
| [Harpsichord](harpsichord.md) | notes, chords | rendered |
| [Guitar](guitar.md) | notes, strummed chords, slurs | rendered |
| [Flute](flute.md) | notes, slurs | rendered |
| [Clarinet](clarinet.md) | notes, slurs | rendered |
| [Cello](cello.md) | bowed: notes, slurs, two notes at once, broken chords; plucked: notes, rolled chords | rendered, new |
| [Organ](organ.md) | notes, chords | rendered, with `chiff-organ` |
| [Voice](voice.md) | notes, legato lines | rendered, unstable |
| [Claves](claves.md) | hits | rendered |
| [Metronome](metronome.md) | hits | rendered |

An instrument that a build does not render answers a note with
[`Unsupported { .., Note }`](../errors.md#unsupported), and `revision`
gives 0 for it.

## Highest pitch

Each pitched instrument renders pitches from 1 Hz to below its limit;
any other pitch is [`InvalidPitch`](../errors.md#errors-of-a-sound). The harp, the
piano and the guitar render at half the sample rate for even rates from
32 kHz, else at the sample rate, and the first partial of their string
must lie below the limit too. The harpsichord renders at half the rate as
well, but its limit is counted at the sample rate, where its synthesis
fails. The organ plays a pitch whose key lies outside its compass, F1 to
C7, with the data of the edge key, and leaves out each partial at or
above half the sample rate; its limit is where its lowest drawn rank
falls silent, half the rate with an 8′ stop drawn, less without
([organ](organ.md)).

| Instrument | Below | At 44.1 kHz | At 48 kHz |
|---|---|---|---|
| Plain tone | half the sample rate | 22 050 Hz | 24 000 Hz |
| Harp | 0.45 of the rate it renders at | 9 922.5 Hz | 10 800 Hz |
| Piano | 0.45 of the rate it renders at | 9 922.5 Hz | 10 800 Hz |
| Harpsichord | a little above 0.45 of the sample rate, with an 8′ stop drawn, half that with the 4′ alone | 19 848 Hz | 21 604 Hz |
| Guitar | 0.45 of the rate it renders at | 9 922.5 Hz | 10 800 Hz |
| Flute | half the sample rate | 22 050 Hz | 24 000 Hz |
| Clarinet | half the sample rate | 22 050 Hz | 24 000 Hz |
| Cello | 4 kHz, and 0.45 of the sample rate | 4 000 Hz | 4 000 Hz |
| Organ | half the sample rate, with an 8′ stop drawn | 22 050 Hz | 24 000 Hz |
| Voice | 6 kHz, and 0.45 of the rate it renders at | 6 000 Hz | 6 000 Hz |
| Claves, metronome | no pitch | no pitch | no pitch |
