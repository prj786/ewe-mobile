"""More of the stand-in kdeconnectd (tests/standin-daemon.py) for
tests/send.sh: the phone's `share`, `mprisremote` and `ping`, the phone's
player as kdeconnectd mirrors it onto the session bus (an MPRIS name that
must never be taken for one of this PC's players), and an ear for the
runcommand plugin's `configChanged` signal.

Every call and that signal are appended to $STANDIN_CALL_LOG as one JSON
line each, with the signature the call arrived with (the real daemon is Qt
and refuses a call whose types are not exactly its own).

  STANDIN_MEDIA   JSON: the mprisremote properties (player, title, artist,
                  position, isPlaying, length, playerList); default: nothing
  STANDIN_AWAY=1  the phone is paired but not in reach
  STANDIN_PAUSE_FAILS=1  the phone's player refuses Pause
"""
import json
import os

import dbus
import dbus.exceptions
import dbus.service

SHARE = "org.kde.kdeconnect.device.share"
MPRIS_REMOTE = "org.kde.kdeconnect.device.mprisremote"
PING = "org.kde.kdeconnect.device.ping"


def note(**kw):
    log = os.environ.get("STANDIN_CALL_LOG")
    if log:
        with open(log, "a") as f:
            f.write(json.dumps(kw) + "\n")


class Share(dbus.service.Object):
    @dbus.service.method(SHARE, in_signature="as", message_keyword="msg")
    def shareUrls(self, urls, msg=None):
        note(call="shareUrls", sig=msg.get_signature(), urls=[str(u) for u in urls])

    @dbus.service.method(SHARE, in_signature="s", message_keyword="msg")
    def shareUrl(self, url, msg=None):
        note(call="shareUrl", sig=msg.get_signature(), url=str(url))

    @dbus.service.method(SHARE, in_signature="s", message_keyword="msg")
    def shareText(self, text, msg=None):
        note(call="shareText", sig=msg.get_signature(), text=str(text))


class MprisRemote(dbus.service.Object):
    def __init__(self, conn, path, media):
        super().__init__(conn, path)
        self.media = media

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="s", out_signature="a{sv}")
    def GetAll(self, iface):
        m = self.media
        return {
            "player": dbus.String(m.get("player", "")),
            "playerList": dbus.Array(m.get("playerList", [m["player"]] if m.get("player") else []), signature="s"),
            "title": dbus.String(m.get("title", "")),
            "artist": dbus.String(m.get("artist", "")),
            "album": dbus.String(m.get("album", "")),
            "isPlaying": dbus.Boolean(m.get("isPlaying", False)),
            "canSeek": dbus.Boolean(True),
            "position": dbus.Int32(m.get("position", 0)),
            "length": dbus.Int32(m.get("length", 0)),
            "volume": dbus.Int32(50),
            "localAlbumArtUrl": dbus.String(""),
        }

    @dbus.service.method(MPRIS_REMOTE, in_signature="s", message_keyword="msg")
    def sendAction(self, action, msg=None):
        note(call="sendAction", sig=msg.get_signature(), action=str(action))
        if action == "Pause":
            if os.environ.get("STANDIN_PAUSE_FAILS") == "1":
                raise dbus.exceptions.DBusException("the phone didn't answer", name="org.kde.kdeconnect.Error")
            # a phone stops a little after it is asked: it reports where it
            # really stopped, 3 s on from what was read before
            if self.media.get("isPlaying"):
                self.media["position"] = self.media.get("position", 0) + 3000
            self.media["isPlaying"] = False
        elif action == "Play":
            self.media["isPlaying"] = True


class Ping(dbus.service.Object):
    # the daemon also has sendPing() with no argument; ewe Mobile sends text
    @dbus.service.method(PING, in_signature="s", message_keyword="msg")
    def sendPing(self, text, msg=None):
        note(call="sendPing", sig=msg.get_signature(), text=str(text))


class PhonePlayer(dbus.service.Object):
    """kdeconnectd's copy of the phone's player on this bus — playing, with
    a URL: if ewe Mobile took it for a PC player, --watch-on-phone would
    send the phone its own video."""

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="s", out_signature="a{sv}")
    def GetAll(self, iface):
        meta = dbus.Dictionary({"xesam:title": dbus.String("On the phone"),
                                "xesam:url": dbus.String("https://www.youtube.com/watch?v=phonephone1")}, signature="sv")
        return {"PlaybackStatus": dbus.String("Playing"), "Metadata": meta, "Position": dbus.Int64(5_000_000)}

    @dbus.service.method("org.mpris.MediaPlayer2.Player", message_keyword="msg")
    def Pause(self, msg=None):
        note(call="Pause", player="kdeconnect")


def start(bus, device_cls, dev_path):
    """Called by the stand-in once its objects are up."""
    if os.environ.get("STANDIN_AWAY") == "1":
        device_cls.PROPS["isReachable"] = False
    media = json.loads(os.environ.get("STANDIN_MEDIA") or "{}")
    keep = [
        Share(bus, dev_path + "/share"),
        MprisRemote(bus, dev_path + "/mprisremote", media),
        Ping(bus, dev_path + "/ping"),
        dbus.service.BusName("org.mpris.MediaPlayer2.kdeconnect.mpris_000001", bus),
        PhonePlayer(bus, "/org/mpris/MediaPlayer2"),
    ]
    bus.add_signal_receiver(
        lambda *a, **kw: note(signal="configChanged", path=str(kw.get("path"))),
        signal_name="configChanged",
        dbus_interface="org.kde.kdeconnect.config",
        path_keyword="path",
    )
    return keep
