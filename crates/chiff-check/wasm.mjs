// Runs chiff-check, built for wasm32-wasip1, in Node:
// node crates/chiff-check/wasm.mjs CHIFF_CHECK.wasm FOLDER
// writes what `chiff-check render FOLDER` writes. See README.md.
import { mkdirSync, readFileSync } from "node:fs";
import { argv, exit } from "node:process";
import { WASI } from "node:wasi";

const [, , module, folder] = argv;
if (!folder) {
  console.error("usage: node wasm.mjs CHIFF_CHECK.wasm FOLDER");
  exit(2);
}
mkdirSync(folder, { recursive: true });
const wasi = new WASI({
  version: "preview1",
  args: ["chiff-check", "render", "/renders"],
  preopens: { "/renders": folder },
});
// Each call goes through a function of JavaScript's: called by WebAssembly
// itself, Node 22 crashes where one of them collects garbage.
const calls = Object.fromEntries(
  Object.entries(wasi.wasiImport).map(([name, call]) => [
    name,
    (...args) => call(...args),
  ]),
);
const { instance } = await WebAssembly.instantiate(readFileSync(module), {
  wasi_snapshot_preview1: calls,
});
exit(wasi.start(instance));
