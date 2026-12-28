# tune-organ-solo

The recipe of the runs among chiff's ornaments, and of how often an organ solo
(`OrnamentStyle::Coloured`) has which ornament
([how they are chosen](../../doc/dev/arranging.md#ornaments)). It writes
`crates/chiff/src/plan/run_tables.rs` and `crates/chiff/src/arrange/solo_tables.rs`.

Level: **everything in the two tables is counted**. What stands beside them in
`crates/chiff/src/plan/runs.rs` and `crates/chiff/src/arrange/organ.rs` is by judgement
or after books, as said there and in `doc/dev/arranging.md`.

## Data

The ornamented tunes of four chorale preludes, as typeset for the Mutopia Project,
public domain:

| Prelude | Typeset by |
|---|---|
| J. S. Bach, O Mensch, bewein dein Sünde groß, BWV 622 | Pierre Pouillon |
| D. Buxtehude, Nun bitten wir den heiligen Geist, BuxWV 208 | Dieter Leber |
| D. Buxtehude, Nun bitten wir den heiligen Geist, BuxWV 209 | Dieter Leber |
| D. Buxtehude, Erhalt uns, Herr, bei deinem Wort, BuxWV 185 | Pierre Pouillon |

`melodies.txt` has their notes, in the notation of the scores, with the address and
the SHA-256 of each score. The counts need nothing else. No recording is fitted to.

Other ornamented preludes of the Mutopia Project, such as BWV 641, are CC BY-SA and
were not used.

## Stages

```sh
cargo run -p tune-organ-solo -- count           # what each tune does, and all
cargo run -p tune-organ-solo -- check           # chiff has these numbers
cargo run -p tune-organ-solo -- emit --refit    # both tables
```

`check` allows no difference, as counting leaves none; the test `ships_what_it_counts`
is the same.

## Method

`src/count.rs` goes through each tune by the beats of its plain tune, 201 without a
rest.

- **Plain**: beats of one note without a sign: 69.
- **Runs**: beats whose first note is held and followed by even notes to the end, by how
  many follow and in how many parts, 4 or 8, the beat is divided.
- **Mordents** and **notes leaned on**, by their signs.
- **Moves**: how often a note is the same as the last, a step, a third or more from it,
  within a beat and into the next. The cost is the logarithm of the odds against the
  likeliest, to a tenth.
- **To and fro**: of four quick notes in turn, how often they alternate between two.

39 beats have another rhythm, dotted most of all; chiff does not play those. 13 have a
closing trill, which chiff places by where lines end and not by this count.
