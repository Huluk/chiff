# Instruments

One page per instrument: what it plays, its options, its highest pitch
and what it is fitted to. Options and limits are also in the rustdoc of
each instrument's type.

| Instrument | Plays | Status |
|---|---|---|
| [Plain tone](plain_tone.md) | notes | rendered |
| [Harp](harp.md) | notes, rolled chords | rendered |
| [Piano](piano.md) | notes | first version |
| [Harpsichord](harpsichord.md) | notes | first version |
| [Guitar](guitar.md) | notes, strummed chords | first version |
| [Flute](flute.md) | notes, runs | first version |
| [Clarinet](clarinet.md) | notes, runs | first version |
| [Organ](organ.md) | | later version |

An instrument that a build does not render answers a note with
[`Unsupported { .., Note }`](../errors.md#unsupported), and `revision`
gives 0 for it.
