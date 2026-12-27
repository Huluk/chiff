# chiff-c

The C interface to chiff: `include/chiff.h`, built as a static and a
dynamic library. The functions and error codes are described in
[doc/c-interface.md](../../doc/c-interface.md), the JSON they take in
[doc/dev/json.md](../../doc/dev/json.md).

## Licence

MIT (see `LICENSE-MIT`). The libraries link chiff, chiff-midi, chiff-json and the crates
below, so binary distributions must carry their notices:

- serde, serde_core, serde_json, itoa (MIT or Apache-2.0), memchr
  (MIT or Unlicense) and zmij (MIT): their licence texts and copyright
  notices.

Built with the cargo feature `organ` (off by default), the libraries
also hold the organ's stops of
[`chiff-organ`](../chiff-organ/README.md), data under CC BY-SA 4.0:
a binary with them credits the sources listed in its
[CREDITS.md](../chiff-organ/CREDITS.md) and passes the data on under
CC BY-SA 4.0. Without the feature, `chiff_organ_data()` returns `NULL`
and the libraries stay MIT.
