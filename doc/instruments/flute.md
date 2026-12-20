# Flute

`Instrument::Flute`. Planned for the first version.

- **Plays**: notes and runs, tongued or slurred
  ([articulation](../articulation.md#steps-of-a-run)). No chords.
- **Options**: `sound`: `FluteSound::Blend`, the default, blends the
  kinds of flute by pitch as fitted; `FluteSound::Only(kind)` plays every
  note by one kind, whatever its pitch.
- **Kinds**: bass, alto, concert and piccolo. `FluteKind::range` gives
  each kind's range as fitted, as MIDI note numbers (60 is C4, 69 is
  A4 = 440 Hz): bass C3–B4, alto G3–B4, concert B3–B6, piccolo D5–A♯7;
  for a caller choosing a kind per note.
- **Tonguing**: under `Join::Auto`, 0.3 or 0.45 of its own attack time
  after a close note, 0.3, 0.55 or the whole at a phrase's start
  ([tonguing](../articulation.md#tonguing-under-auto)).
- **Length**: the tone ends at the length, faded over 80 ms within it;
  its breath fades from there to 70 ms past the length, so its samples
  are 70 ms longer ([a note's length](../concepts.md#a-notes-length)).
