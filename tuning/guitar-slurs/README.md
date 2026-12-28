# tune-guitar-slurs

The recipe of the guitar's hammer-ons and pull-offs: how much of a string's
partials sounds on when a finger changes its pitch, and how much the finger
adds.

Level: **fitted**. `check` compares the fit with `HAMMER` and `PULL` in
`crates/chiff/src/instrument/guitar/run.rs`, which are set from `slurs.tsv`.

## Data

| corpus | used for | licence |
|---|---|---|
| AG-PT-set, Stefani and Turchet, 2023 | hammer-ons of a semitone: 4 players, each on a steel-string guitar of their own, all strings, open to about the 20th fret | CC BY 4.0 |
| EG-IPT, Fiorini, Brochec, Borg and Pasini, 2025 | hammer-ons and pull-offs over 1, 2 and 3 semitones: one electric guitar, bridge pickup without the amplifier | CC BY 4.0 |

- **AG-PT-set has no pull-offs**, and its hammer-ons are all a semitone wide. So
  what a pull-off does, and what a wider slur does, comes from the electric
  guitar, and only as a difference from its own hammer-ons.
- Both are recorded by pickup. That does not matter here: every level is taken
  against a pluck of the same pitch on the same string and guitar.
- Its soft hammer-ons (`p`) are measured but not fitted: chiff's plucks are
  mezzo-forte.
- Nylon strings: no recordings, so they are slurred as steel ones are.
- Both archives are far too large to fetch whole. The manifests name the bytes
  of each file in them; together that is about 0.7 GB.

## Stages

```sh
cargo run -p tune-guitar-slurs --release -- fetch     # into the cache
cargo run -p tune-guitar-slurs --release -- measure   # half a minute on 5 cores
cargo run -p tune-guitar-slurs --release -- check
cargo run -p tune-guitar-slurs --release -- emit --refit   # slurs.tsv
cargo run -p tune-guitar-slurs --release -- report    # chiff's own slurs
cargo run -p tune-guitar-slurs --release -- listen FOLDER   # WAV files
```

`listen` writes the same slurs as recorded, as chiff plays them, and one after
the other; the first two are for `chiff-tune compare`.

## Method

1. Follow the key through each recording (the likeliest path over windows of
   60 ms), then find the pluck and the slur to 2 ms by the steepest rise.
2. Take each partial's level just after the pluck, just before the slur and
   just after it.
3. Set the last two against the pluck of the same pitch in the same take. A
   partial less than 6 dB above what sounds beside it only says that it is no
   louder than that.
4. Fit, for all partials at once: power slurred = power held × `carried` +
   power plucked × `fresh`, both in dB over Hz, `fresh` growing by `wider` per
   semitone. A miss counts by its size, not its square. Each string of each
   player of AG-PT-set counts alike.
5. `hammer` is AG-PT-set's, with `wider` from EG-IPT. `pull` is `hammer` plus
   how far EG-IPT's pull-offs lie from its hammer-ons.

## How close it comes

The median level of the partials slurred to, in dB against a pluck of their
pitch, by octave from:

| slur | guitar | 200 Hz | 400 | 800 | 1600 | 3200 |
|---|---|---|---|---|---|---|
| hammer-on, 1 semitone | AG-PT-set | −5.7 | −6.2 | −9.4 | −10.8 | −11.2 |
| | EG-IPT | −4.8 | −9.0 | −10.3 | −10.2 | −9.2 |
| | chiff | −6.5 | −8.3 | −10.7 | −12.7 | −13.7 |
| hammer-on, 3 semitones | EG-IPT | −5.7 | −5.7 | −4.7 | −3.4 | −1.7 |
| | chiff | | −4.6 | −5.3 | −6.0 | −6.5 |
| pull-off, 1 semitone | EG-IPT | −7.0 | −11.4 | −13.5 | −14.6 | −12.7 |
| | chiff | −8.9 | −11.7 | −11.8 | −13.4 | −16.1 |
| pull-off, 3 semitones | EG-IPT | −6.7 | −9.4 | −10.0 | −7.9 | −5.1 |
| | chiff | −8.8 | −9.3 | −9.2 | −9.2 | −8.3 |

`measure` prints the recordings' rows, `report` chiff's.

- The electric guitar's rows are not a target: chiff takes only their
  differences.
- chiff's own are slurred 0.5 s after the pluck, as EG-IPT's; AG-PT-set's come
  after 0.13 to 0.25 s, when the string holds more.
