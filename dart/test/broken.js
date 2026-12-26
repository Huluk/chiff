// A module without an organ that breaks at its first sound, as chiff's does
// when it panics.
export default async () => {};
export const hasOrgan = () => false;
export const render = () => {
  throw new WebAssembly.RuntimeError("unreachable");
};
