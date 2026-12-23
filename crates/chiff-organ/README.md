# chiff-organ

Organ stops for chiff: the partials, speech, onsets, flicker and noise
of the pipes and the levels of the ranks. The Principal 8′, Trumpet 8′
and Oboe 8′ are measured on the Piteå School of Music organ sample set
by Lars Palo, Graham Goode and Panos Ghekas, CC BY-SA 2.5 SE,
https://familjenpalo.se/vpo/download/; the Gedackt 8′ is pooled from
the Versilian Community Sample Library (CC0) and the Gedackt of the
Silbermann Brüstungspositiv and the Cuntz Positiv of the
Musikinstrumentenmuseum der Universität Leipzig (CC BY-SA 4.0). See
[CREDITS.md](CREDITS.md).

```sh
cargo add chiff chiff-organ
```

```rust
let renderer = chiff::Renderer::new(48_000)?.with_data(chiff_organ::data());
```

This package stays optional: chiff builds without it, and then has no
organ. Its version always equals the version of chiff it works with.

## Licence

- Code: MIT (`LICENSE-MIT`).
- Data (`data/`) and the reference renders of the stops
  (`tests/fixtures.txt`, `tests/planner.txt`): CC BY-SA 4.0
  (`LICENSE-CC-BY-SA-4.0`), adapted from the source recordings' CC BY-SA
  2.5 SE and CC BY-SA 4.0 (and CC0).
  Credit: [CREDITS.md](CREDITS.md).

Using this package means crediting the sources and sharing these data
files and renders, and anything adapted from them, under CC BY-SA 4.0.
The `chiff` package itself stays MIT.
