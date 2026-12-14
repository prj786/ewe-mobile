#!/usr/bin/env python3
"""Media players on THIS computer's (private, test) session bus, for
`ewe-mobile --watch-on-phone` (tests/send.sh). Each player is its own bus
connection, as real apps are; each answers MPRIS's GetAll/Get and logs
`Pause` to $STANDIN_CALL_LOG.

    standin-players.py <scene>

  browser   the ewe browser playing (Chromium MPRIS: no xesam:url, named
            chromium.instance$FAKE_BROWSER_PID) + Firefox paused on Vimeo
  firefox   only Firefox, paused on Vimeo at 1:30
  nourl     mpv playing a file — no web address
  none      no players at all
"""
import json
import os
import sys

import dbus
import dbus.bus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

DBusGMainLoop(set_as_default=True)
ADDRESS = os.environ["DBUS_SESSION_BUS_ADDRESS"]
ROOT = "org.mpris.MediaPlayer2"
PLAYER = "org.mpris.MediaPlayer2.Player"


def note(**kw):
    log = os.environ.get("STANDIN_CALL_LOG")
    if log:
        with open(log, "a") as f:
            f.write(json.dumps(kw) + "\n")


class Player(dbus.service.Object):
    def __init__(self, conn, tag, identity, status, meta, position):
        super().__init__(conn, "/org/mpris/MediaPlayer2")
        self.tag, self.identity, self.status, self.meta, self.position = tag, identity, status, meta, position

    def props(self, iface):
        if iface == ROOT:
            return {"Identity": dbus.String(self.identity), "CanQuit": False}
        return {
            "PlaybackStatus": dbus.String(self.status),
            "Metadata": dbus.Dictionary({k: dbus.String(v) for k, v in self.meta.items()}, signature="sv"),
            "Position": dbus.Int64(self.position),
        }

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="s", out_signature="a{sv}")
    def GetAll(self, iface):
        return self.props(iface)

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="ss", out_signature="v")
    def Get(self, iface, prop):
        return self.props(iface)[prop]

    @dbus.service.method(PLAYER, message_keyword="msg")
    def Pause(self, msg=None):
        note(call="Pause", player=self.tag, sig=msg.get_signature())


def player(name, *args):
    conn = dbus.bus.BusConnection(ADDRESS)
    return conn, dbus.service.BusName(name, conn), Player(conn, *args)


scene = sys.argv[1] if len(sys.argv) > 1 else "none"
keep = []
vimeo = ("org.mpris.MediaPlayer2.firefox.instance_1_9", "firefox", "Mozilla Firefox", "Paused",
         {"xesam:title": "Big Buck Bunny", "xesam:url": "https://vimeo.com/76979871"}, 90_400_000)
if scene == "browser":
    pid = os.environ.get("FAKE_BROWSER_PID", "4242")
    keep.append(player(f"org.mpris.MediaPlayer2.chromium.instance{pid}", "ewe-browser", "Chromium", "Playing",
                       {"xesam:title": "Suliko"}, 61_500_000))
    keep.append(player(*vimeo))
elif scene == "firefox":
    keep.append(player(*vimeo))
elif scene == "nourl":
    keep.append(player("org.mpris.MediaPlayer2.mpv", "mpv", "mpv Media Player", "Playing",
                       {"xesam:title": "home video.mkv", "xesam:url": "file:///home/you/home%20video.mkv"}, 3_000_000))
print("players up", flush=True)
GLib.MainLoop().run()
