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
