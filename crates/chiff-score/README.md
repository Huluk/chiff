# chiff-score

Writes notes for [`chiff`](https://crates.io/crates/chiff) to play. chiff
plays the notes it is given; this package makes up the score. So far that is
a left hand under a melody, in one of six figures, in the key and the chords
the caller gives or in those it guesses from the melody
([how it works](https://github.com/Huluk/chiff/blob/main/doc/planner.md#left-hand)).

```sh
cargo add chiff chiff-score
```

```rust
use chiff_score::{Chord, ChordKind, Figure, Harmony, Key, Mode, left_hand};

// Nothing known: the key and the chords are guessed.
let track = left_hand(track, &bars, Figure::Broken, &Harmony::default());

// Or as given.
let given = Harmony::default().key(Key::new(2, Mode::Dorian)).chords(vec![
    (Micros(0), Chord::new(2, ChordKind::Minor)),
    (Micros(2_000_000), Chord::new(0, ChordKind::Major)),
]);
let track = left_hand(track, &bars, Figure::Broken, &given);
```

It depends on `chiff`, never the other way round. Through C and Dart its
functions are part of chiff's library
([the score](https://github.com/Huluk/chiff/blob/main/doc/c-interface.md#the-score)).

## Licence

MIT (`LICENSE-MIT`). Its tables are counted from and fitted to CC0 and
public-domain scores, credited in [CREDITS.md](CREDITS.md).
