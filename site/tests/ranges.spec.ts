import { expect, test } from "@playwright/test";
import { statSync } from "node:fs";
import { wranglerPort } from "../playwright.config";
import { songs } from "../src/data/songs";

// The songs' sound files answer byte ranges on Cloudflare's runtime (worker/music.ts), so a
// browser can open a song part-way and seek in it before it has the whole file.
const cf = `http://127.0.0.1:${wranglerPort}`;
const clip = songs.find((s) => s.clip)?.clip;

test("a sound file answers a byte range with 206 and just those bytes (on Cloudflare's runtime)", async ({ request }) => {
  test.skip(!clip, "the built set has no sound");
  const path = clip!.m4a;
  const size = statSync(`dist${path}`).size;
  const whole = await request.get(`${cf}${path}`);
  expect(whole.status()).toBe(200);
  expect(whole.headers()["accept-ranges"]).toBe("bytes");
  expect((await whole.body()).length).toBe(size);

  // A metadata probe ignores Range, even though a GET with the same header is partial.
  const head = await fetch(`${cf}${path}`, { method: "HEAD", headers: { Range: "bytes=1000-1999" } });
  expect(head.status).toBe(200);
  expect(head.headers.get("accept-ranges")).toBe("bytes");
  expect(head.headers.has("content-range")).toBe(false);

  const part = await request.get(`${cf}${path}`, { headers: { Range: "bytes=1000-1999" } });
  expect(part.status()).toBe(206);
  expect(part.headers()["content-range"]).toBe(`bytes 1000-1999/${size}`);
  expect((await part.body()).equals((await whole.body()).subarray(1000, 2000))).toBe(true);

  const tail = await request.get(`${cf}${path}`, { headers: { Range: `bytes=${size - 10}-` } });
  expect(tail.status()).toBe(206);
  expect((await tail.body()).length).toBe(10);

  const past = await request.get(`${cf}${path}`, { headers: { Range: `bytes=${size}-` } });
  expect(past.status()).toBe(416);
  expect(past.headers()["content-range"]).toBe(`bytes */${size}`);
});

test("pages still come straight from the static assets, and an unknown sound file is the 404 page", async ({ request }) => {
  const home = await request.get(`${cf}/`, { headers: { Range: "bytes=0-9" } });
  expect(home.status()).toBe(200);
  const missing = await request.get(`${cf}/music/no-such-song.webm`);
  expect(missing.status()).toBe(404);
});
