# chiff

Instrument and voice synthesis: physical and additive models of
instruments and singing voices, rendered note by note, in Rust.

## Status

Early. The models are being ported from the Dart synthesis of the
Tontreffer app, one instrument at a time, each checked sample by sample
against the original.

## Licence

MIT (see `LICENSE`); code ported from the Dart SDK into `crates/chiff`
is BSD-3-Clause (see `crates/chiff/NOTICE`). Data fitted to recordings
carries its sources' credits (`CREDITS.md`, once data lands). The organ
stops measured on CC BY-SA recordings are a separate, optional package,
`crates/chiff-organ`, under its own licence (see its folder).

## Packages

- `crates/chiff`: the models (MIT and BSD-3-Clause).
- `crates/chiff-organ`: the Piteå organ stops (optional).
- `crates/chiff-c`: the C interface (not published yet). Its libraries,
  once they link chiff, ship with `crates/chiff/NOTICE`.
