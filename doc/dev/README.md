# Working on chiff

Nothing here is needed to use chiff; for that start at the
[README](../../README.md#documentation).

**How it is built**

- [Architecture](../../ARCHITECTURE.md): the crates, their modules and the main
  decisions.
- [Design](design.md): why it is cut that way, and the rules the code keeps.
- [The planner](planner.md): how a track becomes sounds and places for them.
- [The room of a timeline](room.md): how it is made and mixed.
- [Live playing](live.md): notes whose length nobody knows yet.
- [How arranging works](arranging.md): what made-up hands, chords, ornaments and
  playing are fitted to.
- [Notes on the instruments](instruments/README.md): where each model is, how it works, how it changed.
- [Order of checks](checks.md): which error a wrong request gets.
- [The interface](../interface): every public type and function, signatures only.

**Bindings**

- [JSON](json.md): how sounds, sessions, tracks and tunes are written for chiff from
  another language.

**Changing it**

- [Testing](testing.md) and [releasing](releasing.md).
- [Roadmap](roadmap.md): what may come.
- [Tried and set aside](tried.md): what did not make it into the sounds, and why.
- [Tuning](../../crates/chiff-tune/README.md): fitting chiff to recordings; a recipe for
  each instrument is under `tuning/`.
