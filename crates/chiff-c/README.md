# chiff-c

The C interface to chiff: `include/chiff.h`, built as a static and a
dynamic library. The functions, error codes and the JSON request are
described in [doc/c-interface.md](../../doc/c-interface.md).

## Licence

MIT (see `LICENSE-MIT`). The libraries link chiff and the crates
below, so binary distributions must carry their notices:

- chiff's code ported from the Dart SDK: BSD-3-Clause, see `NOTICE`
  (a copy of `crates/chiff/NOTICE`).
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
