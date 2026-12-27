# Metronome: how it works

- **Use it:** [metronome](../../instruments/metronome.md)
- **Code:** `crates/chiff/src/instrument/metronome/`, on the hits of `synth/`
- **Recipe:** none

## Sound

One partial at 1.6 kHz decaying to 1/e every 4 ms, started
at the phase that leaves it without DC; no noise, no room. The
accented click is a major third higher (2 kHz) and 3 dB louder.
