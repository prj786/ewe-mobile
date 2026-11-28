// Watch here (docs/FEATURE-RICH.md C8): when the Media page offers it, and
// what to say about the answer. Plain functions, tested (tests/watch.test.js).

/** YouTube and YouTube Music move as a web page */
export const isYouTube = (player) => /youtube/i.test(String(player ?? ""));

/**
 * Offer "Watch here"? Something must be on the phone's player; YouTube moves
 * as a page, anything else only as the phone's mirrored screen, which needs
 * the debugging link.
 */
export function canWatchHere(media, adbReady) {
  if (!media || !media.player || !String(media.title ?? "").trim()) return false;
  return isYouTube(media.player) || !!adbReady;
}

/** What the button says it will do */
export function watchHint(media, phone = "the phone") {
  return isYouTube(media?.player)
    ? `Open this video in the browser here, where ${phone} is, and pause it there`
    : `Show ${phone}’s screen here, with its sound`;
}

/**
 * A `watch_here` answer (the `--watch-here` JSON) as a toast:
 * { message, tone } — tone info | success | warning | danger.
 */
export function watchWords(r, phone = "the phone") {
  if (r?.ok && r.via === "web") {
    const title = r.title ? `**${r.title}**` : "The video";
    return { message: `${title} is playing here. Paused on ${phone}.`, tone: "success" };
  }
  if (r?.ok && r.via === "screen") {
    return { message: `Showing **${phone}**’s screen here, with its sound`, tone: "success" };
  }
  if (r?.via === "search") {
    return { message: r.message || "Couldn’t tell which video that is. Its search is open here.", tone: "warning" };
  }
  const plain = {
    "nothing-playing": `Nothing is playing on ${phone}.`,
    away: `${phone} isn’t in reach.`,
    "no-device": "No phone is paired with this computer.",
    "cannot-move": "Only YouTube can move here; switch on the screen link to watch anything else here."
  };
  return { message: r?.message || plain[r?.error] || "That didn’t work. Try again.", tone: r?.error === "cannot-move" ? "warning" : "danger" };
}
