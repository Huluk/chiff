# tune-right-hand

The recipe of the voices `right_hand_in` of `chiff::arrange` adds under a melody
([a voice in the right hand](../../doc/dev/arranging.md#a-voice-in-the-right-hand)): the
numbers in `crates/chiff/src/arrange/right_tables.rs`.

Level: **the motifs, the distances and the moves of the moving voice are counted; all
else is set by hand**, by ear or by judgement, in [`inputs.toml`](inputs.toml) with
who, when and why. The rules of the suspensions are G. H. Stölzel's and stand in
`crates/chiff/src/arrange/suspensions.rs`; here only how much each pays. The lute
style follows F. Couperin's and others' advice for the harpsichord, in
`crates/chiff/src/arrange/lute_style.rs`; all its numbers are by judgement.

## Data

Ten chorale preludes of J. S. Bach's Orgelbüchlein whose tune lies in the soprano over
a moving alto: BWV 599, 601, 602, 604, 605, 606, 609, 610, 636 and 643, as typeset by
Urs Metzger and Pierre Pouillon for the Mutopia Project, public domain.

- `preludes.tsv`: the title, the typesetter, the licence, the address and the SHA-256
  of each MIDI file, and where its alto is.
- `preludes.txt`: the notes of the tune, the alto and the bass, read from those files;
  the counts need nothing else.

No recording is fitted to. The levels were chosen by ear beside recordings, which are
no part of chiff.

## Stages

```sh
cargo run -p tune-right-hand --release -- count           # what the altos do
cargo run -p tune-right-hand --release -- check           # chiff has these numbers
cargo run -p tune-right-hand --release -- emit --refit    # right_tables.rs
cargo run -p tune-right-hand --release -- read SCORES     # preludes.txt anew
```

`read` takes a directory with the MIDI files, each named by its number (`599.mid`),
and refuses one with another checksum. `check` allows no difference, as counting
leaves none; the test `ships_what_it_counts` is the same.

For listening, with every voice and the tune alone:

```sh
cargo run -p chiff-organ --release --example right_hand -- out
```

## Method

`src/count.rs`: the alto is looked at beat by beat, in steps of the scale.

- **Runs**: the three moves within a beat of four even notes; those that come at
  least five times are the motifs.
- **Distances**: how often the alto lies each number of semitones under the tune on a
  beat, as the logarithm of its share against an even one.
- **Dissonances**, **steps** over the beat and **ties** into it: the logarithm of their
  odds or share.

What fits a place is then searched for the whole tune
(`crates/chiff/src/arrange/moving_voice.rs`).
