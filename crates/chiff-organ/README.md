# chiff-organ

Organ stops for chiff: the partials, speech, onsets, flicker and noise
of the pipes and the levels of the ranks. The Principal 8′, Trumpet 8′
and Oboe 8′ are measured on the Piteå School of Music organ sample set
by Lars Palo, Graham Goode and Panos Ghekas, CC BY-SA 2.5 SE,
https://familjenpalo.se/vpo/download/; the Gedackt 8′ is pooled from
the Versilian Community Sample Library (CC0) and the Gedackt of the
Silbermann Brüstungspositiv and the Cuntz Positiv of the
Musikinstrumentenmuseum der Universität Leipzig (CC BY-SA 4.0). The
swell box is fitted to recordings of three organs by Lars Palo, CC BY-SA
2.5 SE, https://familjenpalo.se/vpo/swellbox-modeling/. See
[CREDITS.md](CREDITS.md).

```sh
cargo add chiff chiff-organ
```

```rust
let renderer = chiff::Renderer::new(48_000)?.with_data(chiff_organ::data());
```

This package stays optional: chiff builds without it, and then has no
organ. Its version always equals the version of chiff it works with.

## The reeds as modelled

What the Trumpet and the Oboe do not get right, or take on purpose milder
than recorded:

- The start is an approximation: one swell for each group of partials, and
  partials at fixed places between the harmonics, where the recorded ones
  wander in level and pitch. Even the measured curves played back do not
  capture it; a milder start, half the swell in dB, comes closer.
- The second partial never starts before the first nor swells more, else
  the octave is heard.
- The flicker of the upper partials is two thirds of the measured one: in
  full it wobbled, as part of it is the recordings' noise.
- Each partial starts at a phase of its own. In phase they add up to a
  pulse each period, more peaked than the recordings.
- Neither has a chiff: their onset noise stays close to the steady one.
- The rows are smoothed along the notes, the first partial wider than the
  others, so that a scale does not jump.

## Licence

- Code: MIT (`LICENSE-MIT`).
- Data (`data/`) and the tests' `tests/planner.txt`: CC BY-SA 4.0
  (`LICENSE-CC-BY-SA-4.0`), adapted from the source recordings' CC BY-SA
  2.5 SE and CC BY-SA 4.0 (and CC0).
  Credit: [CREDITS.md](CREDITS.md).

Using this package means crediting the sources and sharing these data
files and renders, and anything adapted from them, under CC BY-SA 4.0.
The `chiff` package itself stays MIT.
