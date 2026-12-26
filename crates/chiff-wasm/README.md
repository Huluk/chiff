# chiff-wasm

chiff for JavaScript, as WebAssembly: the Rust API as classes by
[wasm-bindgen](https://github.com/wasm-bindgen/wasm-bindgen), taking the
JSON of the [C interface](../../doc/c-interface.md#the-request) as objects.
The package in [`js`](../../js/README.md) builds and describes it.

## Licence

MIT (see `LICENSE-MIT`). The module links chiff, chiff-arrange, chiff-midi, chiff-json and
the crates below, so a page or an app that ships it must carry their notices:

- wasm-bindgen, wasm-bindgen-shared, js-sys, cfg-if, serde, serde_core,
  serde_json, itoa (MIT or Apache-2.0), memchr (MIT or Unlicense), zmij (MIT)
  and unicode-ident (MIT or Apache-2.0, and Unicode-3.0).

Built with the cargo feature `organ` (off by default), it also holds the
organ's stops of [`chiff-organ`](../chiff-organ/README.md), data under
CC BY-SA 4.0: whoever ships it credits the sources listed in its
[CREDITS.md](../chiff-organ/CREDITS.md) and passes the data on under
CC BY-SA 4.0.
