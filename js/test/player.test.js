// The player in Chromium: in Chrome where it is installed, or in the browser
// CHIFF_CHROMIUM names.
import assert from "node:assert/strict";
import { createReadStream, existsSync } from "node:fs";
import { createServer } from "node:http";
import { extname } from "node:path";
import { after, before, beforeEach, test } from "node:test";
import { fileURLToPath } from "node:url";

import { chromium } from "playwright-core";

const TYPES = {
  ".js": "text/javascript",
  ".html": "text/html",
  ".wasm": "application/wasm",
};
const root = fileURLToPath(new URL("..", import.meta.url));

let server;
let browser;
let page;

before(async () => {
  server = createServer(({ url }, response) => {
    const path = root + new URL(url, "http://localhost").pathname;
    if (!existsSync(path) || !TYPES[extname(path)]) {
      response.writeHead(404).end();
      return;
    }
    response.writeHead(200, { "content-type": TYPES[extname(path)] });
    createReadStream(path).pipe(response);
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const executablePath = process.env.CHIFF_CHROMIUM;
  browser = await chromium.launch({
    ...(executablePath ? { executablePath } : { channel: "chrome" }),
    args: ["--autoplay-policy=no-user-gesture-required"],
  });
});

after(async () => {
  await browser?.close();
  server?.close();
});

beforeEach(async () => {
  await page?.close();
  page = await browser.newPage();
  await page.goto(`http://127.0.0.1:${server.address().port}/test/page.html`);
  await page.waitForFunction(() => globalThis.ready);
});

test("plays a piece sample by sample as its timeline has it", async () => {
  const result = await page.evaluate(async () => {
    const { player, heard } = await setUp();
    await player.load(piece);
    const ended = once(player, "ended");
    player.play();
    await ended;
    const { duration, position, playing } = player;
    const want = mixed(piece);
    const got = await heard();
    const first = got.findIndex((sample) => sample !== 0);
    const from = first - want.findIndex((sample) => sample !== 0);
    const differs = want.findIndex((sample, i) => sample !== got[from + i]);
    return { duration, position, playing, differs, count: want.length };
  });
  assert.equal(result.differs, -1);
  assert.equal(result.duration, result.count / 48000);
  assert.equal(result.position, result.duration);
  assert.equal(result.playing, false);
});

test("seeks and pauses without a click", async () => {
  const result = await page.evaluate(async () => {
    const { player, heard } = await setUp();
    // Level but for its ends, so that any break in it is a step.
    const samples = Float32Array.from({ length: 3 * 48000 }, (_, i) =>
      Math.min(0.5, i / 9600, (3 * 48000 - i) / 9600),
    );
    await player.load({ tracks: [], audio: [{ samples }] });
    player.play();
    await sleep(400);
    player.seek(1);
    const sought = player.position;
    await sleep(300);
    player.pause();
    await sleep(100);
    const paused = player.position;
    await sleep(100);
    const still = player.position;
    player.play();
    await sleep(100);
    const got = await heard();
    return {
      sought,
      paused,
      still,
      later: player.position,
      loudest: got.reduce((most, sample) => Math.max(most, sample), 0),
      step: got.reduce(
        (most, sample, i) =>
          i ? Math.max(most, Math.abs(sample - got[i - 1])) : 0,
        0,
      ),
    };
  });
  assert.equal(result.sought, 1);
  assert.ok(result.paused > 1.1 && result.paused < 1.5, `${result.paused}`);
  assert.equal(result.still, result.paused);
  assert.ok(result.later > result.paused);
  // What fades out and what fades in may add up a little.
  assert.ok(result.loudest >= 0.5 && result.loudest < 0.55);
  assert.ok(result.step < 0.01, `a step of ${result.step}`);
});

test("rejects what chiff refuses, then plays on", async () => {
  const result = await page.evaluate(async () => {
    const { player } = await setUp();
    const wrong = structuredClone(piece.tracks[1]);
    wrong.events[2].note.pitch.key = 300;
    const refused = await player
      .load({ tracks: [piece.tracks[0], wrong] })
      .catch(({ name, code, track, event }) => ({ name, code, track, event }));
    const without = player.duration;
    const overtaken = player.load(piece).catch(({ name }) => name);
    await player.load({ ...piece, rubato: { from: 0, strength: 1 } });
    player.play();
    await sleep(300);
    const { position, playing } = player;
    player.close();
    return { refused, without, overtaken: await overtaken, position, playing };
  });
  assert.deepEqual(result.refused, {
    name: "ChiffError",
    code: "invalid_key",
    track: 1,
    event: 2,
  });
  assert.equal(result.without, 0);
  assert.equal(result.overtaken, "AbortError");
  assert.ok(result.position > 0.05 && result.playing);
});

test("says that the module is not there, and tries again", async () => {
  const codes = await page.evaluate(async () => {
    const { player } = await setUp({ wasm: "/missing.wasm" });
    const load = () => player.load(piece).catch(({ code }) => code);
    return [await load(), await load()];
  });
  assert.deepEqual(codes, ["not_loaded", "not_loaded"]);
});
