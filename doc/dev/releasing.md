# Releasing

How `chiff` and `chiff-organ` get to crates.io. They are
released together, at the same version: `chiff-organ` depends on exactly its
version of chiff, as the organ's data types are outside semver. The other
crates are `publish = false`, and cargo refuses to upload them.

An upload is permanent: a version can be yanked, but never replaced or
deleted at will, and its number is never free again.

## Prepare, in a pull request

1. Set the version in the root `Cargo.toml` (`[workspace.package]`), the
   `=` requirement in `crates/chiff-organ/Cargo.toml` and the requirements
   in the `Cargo.toml` of `crates/chiff-midi`, `crates/chiff-json`,
   `crates/chiff-c` and `crates/chiff-wasm`, and the version in
   `js/package.json` and `js/package-lock.json`; `cargo check --workspace`
   updates `Cargo.lock`. While versions are 0.x, a change that breaks callers
   raises the minor number, any other the patch number.
2. Say in [CHANGELOG.md](../../CHANGELOG.md) what a caller meets differently
   since the last version.
3. Run the [checks](testing.md#checks) and
   `cargo run -p chiff-tune --release -- verify`.
4. Merge it.

## Upload

On a clean checkout of the merged `main`:

1. Once per machine: make a token at <https://crates.io/settings/tokens>
   with the scope `publish-update`, limited to the crates `chiff` and
   `chiff-organ`, and give it to cargo, which asks for it:

   ```sh
   cargo login
   ```

2. Pack and build them as they would be uploaded, without uploading:

   ```sh
   git switch main && git pull --ff-only
   cargo publish --dry-run --locked -p chiff -p chiff-organ
   ```

3. Upload them. Cargo uploads `chiff` first and waits until crates.io
   lists it, then uploads `chiff-organ`:

   ```sh
   cargo publish --locked -p chiff -p chiff-organ
   ```

   If it stops after `chiff`, run it again for the other:
   `cargo publish --locked -p chiff-organ`.

4. Tag the commit that was uploaded:

   ```sh
   version=0.2.0
   git tag -a "v$version" -m "chiff and chiff-organ $version"
   git push origin "v$version"
   ```

5. Look at <https://crates.io/crates/chiff> and
   <https://crates.io/crates/chiff-organ>, and some minutes later at
   <https://docs.rs/chiff> and <https://docs.rs/chiff-organ>.

## If a release is broken

Publish a fixed version. Yank the broken one so that no new project picks
it (projects whose `Cargo.lock` has it keep working), `chiff-organ` too, as
it needs that exact chiff:

```sh
cargo yank chiff-organ@0.1.0
cargo yank chiff@0.1.0
```
