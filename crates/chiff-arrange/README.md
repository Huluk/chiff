# chiff-arrange

Writes notes for [`chiff`](https://crates.io/crates/chiff) to play. chiff
plays the notes it is given; this package arranges a tune:

- a left hand under a melody, in one of six figures, in the key and the chords
  the caller gives or in those it guesses from the melody
  ([left hand](https://github.com/Huluk/chiff/blob/main/doc/planner.md#left-hand));
- notes under the melody for the hand that plays it, on the piano
  ([right hand](https://github.com/Huluk/chiff/blob/main/doc/planner.md#right-hand));
- chords to accompany a tune, in a key the caller gives
  ([chords](https://github.com/Huluk/chiff/blob/main/doc/planner.md#chords-for-a-tune));
- which notes get an ornament, as signs to print or to play with
  `chiff::play_ornaments`
  ([ornaments](https://github.com/Huluk/chiff/blob/main/doc/planner.md#ornaments)).

```sh
cargo add chiff chiff-arrange
```

```rust
use chiff_arrange::{
    Chord, ChordKind, Figure, Harmony, Key, Mode, OrnamentStyle, left_hand, ornaments,
};

// Nothing known: the key and the chords are guessed.
let track = left_hand(track, &bars, Figure::Broken, &Harmony::default());

// Or as given.
let key = Key::new(2, Mode::Dorian);
let given = Harmony::default().key(key).chords(vec![
    (Micros(0), Chord::new(2, ChordKind::Minor)),
    (Micros(2_000_000), Chord::new(0, ChordKind::Major)),
]);
let track = left_hand(track, &bars, Figure::Broken, &given);

let signs = ornaments(&track, &bars, OrnamentStyle::Classical, 0.5);
let track = chiff::play_ornaments(track, &signs, Some(key.scale()));
```

For a fuller tune on the piano, `right_hand(track, &bars, 0.5, &given)` comes
before `left_hand`.

It depends on `chiff`, never the other way round. Through C and Dart its
hands and its chords are part of chiff's library
([the arrangement](https://github.com/Huluk/chiff/blob/main/doc/c-interface.md#the-arrangement)).

## Licence

MIT (`LICENSE-MIT`). Its tables are counted from and fitted to CC0 and
public-domain scores, credited in [CREDITS.md](CREDITS.md).
