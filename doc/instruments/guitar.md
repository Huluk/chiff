# Guitar

`Instrument::Guitar`. Planned for the first version.

- **Plays**: notes and strummed chords
  ([articulation](../articulation.md#chords)), each string with its own
  attack. No runs or tonguing.
- **Options**: `strings`, steel (the default) or nylon; `attack`, pick
  or finger, by default none: a pick on steel, a finger on nylon.
- **Strum**: `Direction::Rising` is the down-stroke, `Falling` the
  up-stroke; the natural spread of each is fitted.
- **Length**: ends at the length, as the harp: faded over 80 ms within
  it ([a note's length](../concepts.md#a-notes-length)).
