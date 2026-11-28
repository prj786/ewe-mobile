import { test } from "node:test";
import assert from "node:assert/strict";
import { canWatchHere, isYouTube, watchHint, watchWords } from "../src/lib/watch.js";

const yt = { player: "YouTube", title: "How sheep are sheared", artist: "Wool Works" };
const music = { player: "YouTube Music", title: "Suliko", artist: "Trio Mandili" };
const spotify = { player: "Spotify", title: "Suliko", artist: "Trio Mandili" };

test("YouTube is recognised by the player's name, any case", () => {
  assert.ok(isYouTube("YouTube"));
  assert.ok(isYouTube("YouTube Music"));
  assert.ok(isYouTube("youtube"));
  assert.ok(!isYouTube("Spotify"));
  assert.ok(!isYouTube(undefined));
});

test("Watch here: YouTube always, anything else only with the screen link", () => {
  assert.ok(canWatchHere(yt, false));
  assert.ok(canWatchHere(music, false));
  assert.ok(!canWatchHere(spotify, false));
  assert.ok(canWatchHere(spotify, true));
});

test("Watch here: not without something on the player", () => {
  assert.ok(!canWatchHere(null, true));
  assert.ok(!canWatchHere({ player: "", title: "x" }, true));
  assert.ok(!canWatchHere({ player: "YouTube", title: "  " }, true));
});

test("the hint says what will happen", () => {
  assert.match(watchHint(yt, "Pixel 9"), /browser here/);
  assert.match(watchHint(spotify, "Pixel 9"), /Pixel 9’s screen here/);
});

test("each answer reads as one toast", () => {
  assert.deepEqual(watchWords({ ok: true, via: "web", url: "https://www.youtube.com/watch?v=x&t=1", title: "Suliko" }, "Pixel 9"), {
    message: "**Suliko** is playing here. Paused on Pixel 9.",
    tone: "success"
  });
  assert.equal(watchWords({ ok: true, via: "screen" }, "Pixel 9").tone, "success");
  assert.match(watchWords({ ok: true, via: "screen" }, "Pixel 9").message, /Pixel 9/);
  const search = watchWords({ ok: false, error: "cannot-move", via: "search", url: "https://…", message: "Its search is open here." });
  assert.deepEqual(search, { message: "Its search is open here.", tone: "warning" });
  assert.equal(watchWords({ ok: false, error: "cannot-move", message: "Only YouTube can move here." }).tone, "warning");
  assert.equal(watchWords({ ok: false, error: "away" }, "Pixel 9").message, "Pixel 9 isn’t in reach.");
  assert.equal(watchWords({ ok: false, error: "away", message: "Pixel 9 isn’t in reach." }).tone, "danger");
  assert.equal(watchWords(undefined).tone, "danger");
});
