# Metronome

`Instrument::Metronome`: a metronome's click, at hit loudness
([loudness](../concepts.md#loudness)). Model:
`crates/chiff/src/instrument/metronome/`, on the hits of `synth/`. Not
in the first version ([roadmap](../roadmap.md#later-versions)).

- **Plays**: hits (`Sound::Hit`), plain or accented, and tracks of them
  (`Style::Hits`). No notes, runs or chords.
- **Options**: none.
- **Length**: 30 ms, whatever the strength (`Hit::length_of`), faded
  out over its last 10 ms.
- **Sound**: one partial at 1.6 kHz decaying to 1/e every 4 ms, started
  at the phase that leaves it without DC; no noise, no room. The
  accented click is a major third higher (2 kHz) and 3 dB louder.
- **Seed**: no random parts; the seed changes nothing.
