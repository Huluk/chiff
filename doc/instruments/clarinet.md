# Clarinet

A B♭ clarinet that goes on into a bass clarinet below D3, or either alone.

```rust
let clarinet = Instrument::Clarinet(Clarinet::default());
let bass = Instrument::Clarinet(
    Clarinet::default().sound(ClarinetSound::Only(ClarinetKind::Bass)),
);
```

- **Plays**: notes, [runs](../articulation.md#steps-of-a-run) tongued or slurred,
  melodies and harmonies. No chords.
- **Length**: a note is blown for its length, then fades out over 60 ms.

| Option | Values | Default |
|---|---|---|
| `sound` | `ClarinetSound::Blend`, `ClarinetSound::Only(kind)` | `Blend` |

## Kinds

| Kind | Range (`ClarinetKind::range`), as it sounds | Alone in the blend |
|---|---|---|
| `Bass` | C♯2 to A♯5 | up to G♯2 |
| `BFlat` | D3 to B6 | from D3 |

At the same pitch the bass clarinet is brighter than the B♭ clarinet and speaks sooner.
Low notes speak slowly, in some 200 ms, high ones from C6 in 25 ms.

## Tonguing

Where `Join::Auto` tongues a note, it speaks in 0.4 of the clarinet's own attack time
after a close note, and in 0.4, 0.63 or all of it at the start of a phrase
([how it chooses](../articulation.md#tonguing-under-auto)).

## Seed

The seed draws the noise of the breath and the wavering of the tone. A run draws all its
notes from one seed.

Fitted to recordings named in the [credits](../../CREDITS.md);
[how it is built](../dev/instruments/clarinet.md).
