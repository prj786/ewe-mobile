#!/usr/bin/env python3
# Screenshot ewe Mobile's page from the dev mock (src/lib/devmock.js, opened
# as index.html?mock=1) the way its window shows it: a GTK 3 window with one
# WebKitGTK view, inside a headless compositor, grabbed with grim. Run it
# INSIDE cage (scripts/mock-shots.sh does):
#
#   WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 \
#     dbus-run-session -- cage -- python3 -I scripts/mock-shot.py --url URL --out a.png
#
# One shot:   --url URL --out PNG [--width W] [--height H] [--wait S] [--js CODE]…
# Many shots: --jobs FILE   one JSON object per line:
#             {"url": …, "out": …, "width": 1040, "height": 700, "wait": 1,
#              "pre": ["code", …], "js": ["code", …], "step": 0.6,
#              "expect": "code", "retry": ["code", …], "version": "0.2.2-beta"}
# Many shots in one window are much faster than one cage per shot, and every
# load is a fresh page (the mock keeps no state outside the page).
#
# ewe Settings' shooter (ewe-settings, tag tauri-final; Komble's before it),
# with ewe Mobile's window size (1040×700, src-tauri/src/lib.rs show_main) as
# the default. Two things are ewe Mobile's own:
#   - `pre` snippets run at document start, BEFORE the page's scripts, after
#     the pinned clock and window.__shot: so a scene can change the mock's
#     answers (__shot.mock / __shot.wrap) before the page boots, and freeze
#     timers the page starts while it loads (__shot.freeze);
#   - the dev mock runs in a plain browser, where Tauri's `getVersion()` has
#     nothing to ask: once the mock is installed, a stand-in
#     window.__TAURI_INTERNALS__ answers `plugin:app|version` with the job's
#     `version`, so the rail's foot says "ewe Mobile <version>" as the real
#     window does. Nothing else of Tauri is stood in for.
#
# A shot is taken when the page is ready and has stopped changing:
#   1. the load finished, the page's root (.ewe-appwin) is there, the fonts
#      it uses (Geist, Geist Mono, the Lucide icon font) are loaded and the
#      page's `load` event has run;
#   2. `wait` more seconds;
#   3. each `js` snippet runs, `step` seconds apart (a click, a typed query);
#      a snippet that returns a Promise is awaited;
#   4. `expect` (a JS expression) is true — the page is in the state the shot
#      is of; a shot whose state never came within 10 s fails instead of
#      showing something else. `retry` snippets run again (once a second)
#      while it is false;
#   5. every image in the page has loaded (or failed);
#   6. grim grabs the output every 0.25 s until it has not changed for
#      --still-for seconds (default 2; "changed" = 0.05 % of the pixels or
#      more, a blinking caret is ~0.002 %), at most --settle seconds (12).
#      The last grab is saved if `expect` is still true after it.
# The window always fills cage's output (1280×720); the web view sits at its
# top left at the job's size and the shot is cropped to it, so the page lays
# itself out for a window that size (1040×700, or a narrow 820/700/560).
# Prints one JSON line per shot: {"out", "ok", "ms", "settled", "width", "height"}
# (settled = it was still for --still-for before --settle ran out), or
# {"out", "ok": false, "error"} and no file. MOCK_SHOT_DEBUG=1 logs every change
# it waited out.
import argparse
import io
import json
import os
import subprocess
import sys
import time

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("WebKit2", "4.1")
from gi.repository import GLib, Gtk, WebKit2  # noqa: E402

from PIL import Image, ImageChops  # noqa: E402

DEBUG = bool(os.environ.get("MOCK_SHOT_DEBUG"))
WIDTH, HEIGHT = 1040, 700  # src-tauri/src/lib.rs show_main: inner_size(1040, 700)

READY_JS = r"""
(() => {
  const f = document.fonts;
  if (!window.__shotKick) {
    window.__shotKick = 1;
    // ask for every face the page uses, so "loaded" means they are in
    for (const s of ['400 13px Geist', '500 13px Geist', '600 13px Geist', '600 20px Geist', '400 12px "Geist Mono"', '16px lucide'])
      f.load(s).catch(() => {});
  }
  const nav = performance.getEntriesByType('navigation')[0];
  return !!document.querySelector('.ewe-appwin .ewe-sidenav__name') && f.status === 'loaded'
    && f.check('400 13px Geist') && f.check('16px lucide')
    && document.readyState === 'complete' && !!nav && nav.loadEventEnd > 0;
})()
"""
IMAGES_JS = "[...document.images].every((i) => i.complete)"

# window.__shot: installed at document start (before the page's scripts) so a
# scene's `pre` snippets can change the mock's answers before the page boots.
HELPERS_JS = r"""
(() => {
  const shot = window.__shot = {
    // ── the mock's answers, changed for one scene ──
    // mock(cmd, fn): fn(args) answers the command — a value, a Promise (a
    //   rejected one is an error), __shot.HANG for never, or undefined to let
    //   the mock answer. wrap(cmd, fn): fn(answer, args) changes the mock's
    //   own answer. Both work in `pre` (before the mock is installed) and in
    //   `js` steps (the next call the page makes).
    HANG: { hang: true },
    overrides: {},
    mock(cmd, fn) { this.overrides[cmd] = { kind: 'answer', fn }; return true; },
    wrap(cmd, fn) { this.overrides[cmd] = { kind: 'wrap', fn }; return true; },
    // a failed command, the way Tauri rejects one: with the back end's string
    fail(msg) { return Promise.reject(msg); },
    // a `kdc` event, as the daemon would send it
    emit(payload) { window.__EWE_MOBILE_MOCK__.emit(payload); return true; },
    // the page's own modules: __shot.st().then((st) => st.openThread(1)).
    // The state module is the one the dev mock hands out once it has it (the
    // page's instance); else an import by its whole URL — Vite serves one
    // module per URL, so it is the same instance. (A script the shooter
    // evaluates has no base URL: import('/src/…') does not resolve there.)
    st() {
      const m = window.__EWE_MOBILE_MOCK__;
      return m && m.state ? Promise.resolve(m.state) : import(location.origin + '/src/lib/state.svelte.js');
    },
    toast(...a) { return import(location.origin + '/src/lib/toast.svelte.js').then((m) => (m.toast(...a), true)); },
    // ── the page ──
    // the sidebar: is that page open / open it (only when it is not)
    on(id) {
      return document.querySelector('.ewe-navitem.is-selected')?.dataset.route === id;
    },
    nav(id) {
      if (!this.on(id)) document.querySelector(`.ewe-navitem[data-route="${id}"]`)?.click();
      return true;
    },
    // click the first element of `sel` whose text matches the regex
    clickText(sel, re) {
      const el = [...document.querySelectorAll(sel)].find((e) => re.test(e.textContent));
      if (el) el.click();
      return !!el;
    },
    click(sel) {
      const el = typeof sel === 'string' ? document.querySelector(sel) : sel;
      if (el) el.click();
      return !!el;
    },
    find(sel, re) {
      return [...document.querySelectorAll(sel)].find((e) => re.test(e.textContent)) || null;
    },
    // is any element of `sel`'s text matched by the regex?
    text(sel, re) {
      return [...document.querySelectorAll(sel)].some((e) => re.test(e.textContent));
    },
    // set a field's value the way typing does (Svelte's bind:value hears `input`)
    type(sel, text) {
      const el = typeof sel === 'string' ? document.querySelector(sel) : sel;
      if (!el) return false;
      el.focus();
      el.value = text;
      el.dispatchEvent(new Event('input', { bubbles: true }));
      return true;
    },
    // a key press on an element (or the window)
    key(sel, key, mods = {}) {
      const el = sel ? (typeof sel === 'string' ? document.querySelector(sel) : sel) : window;
      if (!el) return false;
      el.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...mods }));
      return true;
    },
    // every box that scrolls in the pane, scrolled to its end (or start)
    scrollEnd(top = false) {
      for (const el of document.querySelectorAll('.ewe-appwin__pane *')) {
        const oy = getComputedStyle(el).overflowY;
        if ((oy === 'auto' || oy === 'scroll') && el.scrollHeight > el.clientHeight + 2)
          el.scrollTop = top ? 0 : el.scrollHeight;
      }
      return true;
    },
    // one element scrolled to the top of its box
    scrollTo(sel, re) {
      const el = re ? this.find(sel, re) : document.querySelector(sel);
      if (!el) return false;
      el.scrollIntoView({ block: 'start' });
      return true;
    },
    // timers of exactly `ms` never fire (a countdown, a reply that times
    // out, a spinner that gives up): the state stays for the shot
    freeze(ms) {
      const st = window.setTimeout, si = window.setInterval;
      window.setTimeout = (f, d, ...a) => st(f, d === ms ? 1e9 : d, ...a);
      window.setInterval = (f, d, ...a) => (d === ms ? 0 : si(f, d, ...a));
      return true;
    },
  };
  // the dev mock assigns window.__EWE_MOBILE_MOCK__ once (src/lib/devmock.js
  // install()); every command the page sends goes through its invoke
  let real;
  Object.defineProperty(window, '__EWE_MOBILE_MOCK__', {
    configurable: true,
    get() { return real; },
    set(m) {
      const inner = m.invoke;
      m.invoke = async (cmd, args = {}) => {
        const o = shot.overrides[cmd];
        if (o && o.kind === 'answer') {
          const r = o.fn(args);
          if (r === shot.HANG) return new Promise(() => {});
          if (r !== undefined) return r;
        }
        const r = await inner(cmd, args);
        return o && o.kind === 'wrap' ? o.fn(r, args) : r;
      };
      real = m;
      // the rail's foot: Tauri's getVersion(), which a browser cannot answer
      const version = shot.version;
      if (version && !window.__TAURI_INTERNALS__) {
        window.__TAURI_INTERNALS__ = {
          invoke: (c) => (c === 'plugin:app|version' ? Promise.resolve(version) : Promise.reject(new Error('no Tauri here: ' + c))),
          transformCallback: () => 0,
        };
      }
    },
  });
})();
"""
# The clock every shot sees: 2026-12-13 10:30:00.000 in Asia/Tbilisi
# (mock-shots.sh sets TZ), and it does NOT tick: the mock dates its
# messages, notifications and apps list from "now" and the page measures
# from "now" too, so "12 min", "Yesterday", the day separators and the media
# position (1:04 of 3:21 — the report plus the time since it, which a ticking
# clock made 1:02…1:04 by the luck of the timing) come out the same every
# run. Timers (setTimeout) are not the clock and run as usual. The libewe
# app's demo clock must say the same: 10:30:00, held.
CLOCK_MS = 1797143400000
CLOCK_JS = r"""
(() => {
  const D = Date, base = %d;
  const now = () => base;
  class Pinned extends D {
    constructor(...a) { if (a.length) super(...a); else super(now()); }
    static now() { return now(); }
  }
  Pinned.UTC = D.UTC; Pinned.parse = D.parse;
  window.Date = Pinned;
})();
""" % CLOCK_MS


_loads = 0


def fresh(url):
    """The URL with a query parameter of its own (`shot=<n>`, which the mock
    ignores), before any #fragment: two jobs whose URLs differ only in the
    fragment (#phone, then #notifications) are one document to WebKit — the
    second load is an in-page jump, no reload and no load event — so every
    job's URL is made a new document."""
    global _loads
    _loads += 1
    base, hash_, frag = url.partition("#")
    return f"{base}{'&' if '?' in base else '?'}shot={_loads}{hash_}{frag}"


def grab():
    """The whole output as a PIL image (grim → PPM on stdout)."""
    out = subprocess.run(["grim", "-t", "ppm", "-"], capture_output=True, check=True).stdout
    return Image.open(io.BytesIO(out)).convert("RGB")


def changed_fraction(a, b):
    diff = ImageChops.difference(a, b).convert("L").point(lambda v: 255 if v else 0)
    return diff.histogram()[255] / (a.width * a.height)


class Shooter:
    def __init__(self, jobs, settle, still_for, out_w, out_h):
        self.jobs = list(jobs)
        self.settle = settle
        self.still_for = still_for
        self.failures = 0
        ctx = WebKit2.WebContext.new_with_website_data_manager(WebKit2.WebsiteDataManager.new_ephemeral())
        self.view = WebKit2.WebView.new_with_context(ctx)
        self.ucm = self.view.get_user_content_manager()
        s = self.view.get_settings()
        s.set_enable_write_console_messages_to_stdout(True)
        self.win = Gtk.Window()
        self.win.set_decorated(False)
        self.win.set_default_size(out_w, out_h)
        self.fixed = Gtk.Fixed()
        self.fixed.put(self.view, 0, 0)
        self.win.add(self.fixed)
        self.win.connect("destroy", Gtk.main_quit)
        self.view.connect("load-changed", self.on_load)
        self.win.show_all()
        # the keyboard goes to the page, as in the app's own window (a field
        # a scene focuses gets its focus events and its caret)
        self.view.grab_focus()

    # ── one job at a time ──
    def next(self):
        if not self.jobs:
            Gtk.main_quit()
            return False
        self.job = self.jobs.pop(0)
        self.t0 = time.monotonic()
        # a shot that fails leaves no file behind (not an older one either)
        if os.path.exists(self.job["out"]):
            os.remove(self.job["out"])
        self.loaded = False
        w, h = int(self.job.get("width", WIDTH)), int(self.job.get("height", HEIGHT))
        self.view.set_size_request(w, h)
        # the clock, the helpers, the job's version and `pre`: before the page.
        # Every job starts with empty storage: the view's data manager lives
        # as long as the session, and the page keeps the phone in use and the
        # Screen page's options there — one scene's choice is not the next's.
        pre = "try { localStorage.clear(); sessionStorage.clear(); } catch (e) {}\n"
        pre += "window.__shot.version = %s;\n" % json.dumps(self.job.get("version", ""))
        pre += "\n".join("try { %s; } catch (e) { console.error('pre: ' + e); }" % s
                         for s in self.job.get("pre") or [])
        self.ucm.remove_all_scripts()
        for code in (CLOCK_JS, HELPERS_JS, pre):
            self.ucm.add_script(WebKit2.UserScript.new(
                code, WebKit2.UserContentInjectedFrames.TOP_FRAME,
                WebKit2.UserScriptInjectionTime.START, None, None))
        self.view.load_uri(fresh(self.job["url"]))
        GLib.timeout_add(150, self.poll_ready)
        return False

    def on_load(self, _view, event):
        if event == WebKit2.LoadEvent.FINISHED:
            self.loaded = True

    def js(self, code, done=None):
        def fin(view, res):
            try:
                v = view.evaluate_javascript_finish(res)
                val = v.to_boolean() if v and v.is_boolean() else (v.to_string() if v else None)
            except GLib.Error as e:
                val = None
                print(f"js error: {e.message}", file=sys.stderr)
            if done:
                done(val)

        self.view.evaluate_javascript(code, -1, None, None, None, fin)

    def js_async(self, code, done=None):
        """Run a snippet; when it returns a Promise, wait for it (call_async_javascript_function)."""
        body = f"return await (async () => {{ return ({code}); }})();"

        def fin(view, res):
            try:
                view.call_async_javascript_function_finish(res)
            except GLib.Error as e:
                print(f"js error: {e.message}", file=sys.stderr)
            if done:
                done(None)

        self.view.call_async_javascript_function(body, -1, None, None, None, None, fin)

    def elapsed(self):
        return time.monotonic() - self.t0

    def poll_ready(self):
        if self.elapsed() > 30:
            return self.finish(False, "the page never became ready")
        if not self.loaded:
            return True

        def got(ready):
            if ready:
                GLib.timeout_add(int(float(self.job.get("wait", 1)) * 1000), self.run_steps)
            else:
                GLib.timeout_add(150, self.poll_ready)

        self.js(READY_JS, got)
        return False

    def run_steps(self):
        steps = list(self.job.get("js") or [])
        step = int(float(self.job.get("step", 0.6)) * 1000)

        def one():
            if not steps:
                self.expect_deadline = time.monotonic() + 10
                self.next_retry = time.monotonic() + 1
                GLib.timeout_add(50, self.poll_expect)
                return False
            self.js_async(steps.pop(0), lambda _v: GLib.timeout_add(step, one))
            return False

        one()
        return False

    def poll_expect(self):
        expect = self.job.get("expect")
        if not expect:
            self.img_deadline = time.monotonic() + 5
            GLib.timeout_add(100, self.poll_images)
            return False

        def got(ok):
            if ok:
                self.img_deadline = time.monotonic() + 5
                GLib.timeout_add(100, self.poll_images)
            elif time.monotonic() > self.expect_deadline:
                self.finish(False, f"never true: {expect}")
            else:
                if self.job.get("retry") and time.monotonic() > self.next_retry:
                    self.next_retry = time.monotonic() + 1
                    for code in self.job["retry"]:
                        self.js(code)
                GLib.timeout_add(200, self.poll_expect)

        self.js(f"!!({expect})", got)
        return False

    def poll_images(self):
        def got(ok):
            if ok or time.monotonic() > self.img_deadline:
                self.still_img = None
                self.settle_until = time.monotonic() + self.settle
                GLib.timeout_add(250, self.poll_settle)
            else:
                GLib.timeout_add(150, self.poll_images)

        self.js(IMAGES_JS, got)
        return False

    def poll_settle(self):
        img = grab()
        now = time.monotonic()
        if self.still_img is None or changed_fraction(self.still_img, img) >= 0.0005:
            if self.still_img is not None and DEBUG:
                print(f"  changed at {self.elapsed():.2f}s", file=sys.stderr)
            self.still_img, self.still_since = img, now
        elif now - self.still_since >= self.still_for:
            return self.save(img, True)
        if now > self.settle_until:
            return self.save(img, False)
        return True

    def save(self, img, settled):
        # `expect` once more, after the grab: a state that went away while the
        # page settled (a dialog closed) is not what the shot is of
        expect = self.job.get("expect")
        if expect:
            self.js(f"!!({expect})", lambda ok: self.write(img, settled) if ok else
                    self.finish(False, f"no longer true after the grab: {expect}"))
        else:
            self.write(img, settled)
        return False

    def write(self, img, settled):
        # `report` (a JS expression, for debugging a scene): its value goes in
        # the JSON line
        if self.job.get("report") and not hasattr(self, "_reported"):
            def got(v):
                self._reported = v
                self.write(img, settled)
            self.js(f"String({self.job['report']})", got)
            return
        report = getattr(self, "_reported", None)
        if hasattr(self, "_reported"):
            del self._reported
        w, h = int(self.job.get("width", WIDTH)), int(self.job.get("height", HEIGHT))
        if (w, h) != img.size:
            img = img.crop((0, 0, min(w, img.width), min(h, img.height)))
        img.save(self.job["out"])
        line = {"out": self.job["out"], "ok": True, "ms": round(self.elapsed() * 1000),
                "settled": settled, "width": img.width, "height": img.height}
        if report is not None:
            line["report"] = report
        print(json.dumps(line), flush=True)
        GLib.idle_add(self.next)

    def finish(self, ok, why):
        self.failures += 1
        print(json.dumps({"out": self.job["out"], "ok": ok, "error": why}), flush=True)
        GLib.idle_add(self.next)
        return False


def main():
    p = argparse.ArgumentParser(description="screenshot ewe Mobile's dev mock inside cage")
    p.add_argument("--url")
    p.add_argument("--out")
    p.add_argument("--width", type=int, default=WIDTH)
    p.add_argument("--height", type=int, default=HEIGHT)
    p.add_argument("--wait", type=float, default=1, help="seconds after the page is ready")
    p.add_argument("--pre", action="append", default=[], help="a snippet to run at document start (repeatable)")
    p.add_argument("--js", action="append", default=[], help="a snippet to run (repeatable)")
    p.add_argument("--step", type=float, default=0.6, help="seconds after each snippet")
    p.add_argument("--expect", help="a JS expression that must be true before the shot")
    p.add_argument("--version", default="", help="what the rail's foot says (the package's version)")
    p.add_argument("--jobs", help="a file of JSON lines, one shot each")
    p.add_argument("--settle", type=float, default=12, help="most seconds to wait for a still page")
    p.add_argument("--still-for", type=float, default=2, dest="still_for",
                   help="seconds the page must not change before the shot")
    a = p.parse_args()
    if a.jobs:
        with open(a.jobs) as f:
            jobs = [json.loads(line) for line in f if line.strip()]
    elif a.url and a.out:
        jobs = [{"url": a.url, "out": a.out, "width": a.width, "height": a.height, "wait": a.wait,
                 "pre": a.pre, "js": a.js, "step": a.step, "expect": a.expect, "version": a.version}]
    else:
        p.error("--url and --out, or --jobs")
    first = grab()  # the output's size (cage: one output, the window fills it)
    shooter = Shooter(jobs, a.settle, a.still_for, first.width, first.height)
    GLib.timeout_add(300, shooter.next)
    Gtk.main()
    sys.exit(1 if shooter.failures else 0)


if __name__ == "__main__":
    main()
