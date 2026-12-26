# Releasing

How `chiff`, `chiff-organ`, `chiff-arrange` and `chiff-midi` get to crates.io. They are
released together, at the same version: `chiff-organ` depends on exactly its
version of chiff, as the organ's data types are outside semver. The other
crates are `publish = false`, and cargo refuses to upload them.

An upload is permanent: a version can be yanked, but never replaced or
deleted at will, and its number is never free again.

## Prepare, in a pull request

1. Set the version in the root `Cargo.toml` (`[workspace.package]`), the
   `=` requirement in `crates/chiff-organ/Cargo.toml` and the requirements
   in the `Cargo.toml` of `crates/chiff-arrange`, `crates/chiff-midi`, `crates/chiff-json`,
   `crates/chiff-c` and `crates/chiff-wasm`, and the version in
   `js/package.json` and `js/package-lock.json`; `cargo check --workspace`
   updates `Cargo.lock`. While versions are 0.x, a change that breaks callers
   raises the minor number, any other the patch number.
2. Say in [CHANGELOG.md](../CHANGELOG.md) what a caller meets differently
   since the last version.
3. Run the [checks](testing.md#checks) and
   `cargo run -p chiff-tune --release -- verify`.
4. Merge it.

## Upload

On a clean checkout of the merged `main`:

1. Once per machine: make a token at <https://crates.io/settings/tokens>
   with the scope `publish-update`, limited to the crates `chiff`,
   `chiff-organ`, `chiff-arrange` and `chiff-midi` (for a first upload, `publish-new`), and give it to cargo, which asks for it:

   ```sh
   cargo login
   ```

2. Pack and build them as they would be uploaded, without uploading:

   ```sh
   git switch main && git pull --ff-only
   cargo publish --dry-run --locked -p chiff -p chiff-organ -p chiff-arrange -p chiff-midi
   ```

3. Upload them. Cargo uploads `chiff` first and waits until crates.io
   lists it, then uploads the other three:

   ```sh
   cargo publish --locked -p chiff -p chiff-organ -p chiff-arrange -p chiff-midi
   ```

   If it stops after `chiff`, run it again for the rest:
   `cargo publish --locked -p chiff-organ -p chiff-arrange -p chiff-midi`.

4. Tag the commit that was uploaded:

   ```sh
   version=0.2.0
   git tag -a "v$version" -m "chiff, chiff-organ, chiff-arrange and chiff-midi $version"
   git push origin "v$version"
   ```

5. Look at <https://crates.io/crates/chiff>,
   <https://crates.io/crates/chiff-organ>,
   <https://crates.io/crates/chiff-arrange> and
   <https://crates.io/crates/chiff-midi>, and some minutes later at
   <https://docs.rs/chiff>, <https://docs.rs/chiff-organ>,
   <https://docs.rs/chiff-arrange> and <https://docs.rs/chiff-midi>.

## If a release is broken

Publish a fixed version. Yank the broken one so that no new project picks
it (projects whose `Cargo.lock` has it keep working), `chiff-organ` too, as
it needs that exact chiff:

```sh
cargo yank chiff-organ@0.1.0
cargo yank chiff@0.1.0
```
