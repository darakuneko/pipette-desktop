# SPDX-License-Identifier: GPL-2.0-or-later
"""A stand-in for the desktop's file chooser portal on a private session bus.

Usage: DBUS_SESSION_BUS_ADDRESS=... python3 file-chooser-portal.py DIR

Each OpenFile or SaveFile request is answered with the paths in DIR/next.txt,
one per line, and the file is removed. With no such file the request is
answered as cancelled. Title, suggested name and starting folder of every
request are appended to DIR/requests.log.
"""

import os
import sys

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

STATE = os.path.abspath(sys.argv[1])

dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
name = dbus.service.BusName("org.freedesktop.portal.Desktop", bus)


class Request(dbus.service.Object):
    @dbus.service.signal("org.freedesktop.portal.Request", signature="ua{sv}")
    def Response(self, code, results):
        pass

    @dbus.service.method("org.freedesktop.portal.Request")
    def Close(self):
        pass


class Portal(dbus.service.Object):
    def answer(self, sender, options, title):
        token = str(options.get("handle_token", "t"))
        path = "/org/freedesktop/portal/desktop/request/%s/%s" % (sender[1:].replace(".", "_"), token)
        request = Request(bus, path)

        def send():
            # A path as its bytes, with a NUL at the end.
            folder = os.fsdecode(bytes(options.get("current_folder", b"")).rstrip(b"\0"))
            with open(os.path.join(STATE, "requests.log"), "a") as log:
                log.write("%s | %s | %s\n" % (title, options.get("current_name", ""), folder))
            answer = os.path.join(STATE, "next.txt")
            if os.path.exists(answer):
                with open(answer) as file:
                    targets = [line for line in file.read().split("\n") if line]
                os.remove(answer)
                uris = dbus.Array([GLib.filename_to_uri(t, None) for t in targets], signature="s")
                request.Response(0, {"uris": uris})
            else:
                request.Response(1, {})
            request.remove_from_connection()
            return False

        # The caller subscribes to the request's path after this call returns.
        GLib.timeout_add(300, send)
        return dbus.ObjectPath(path)

    @dbus.service.method("org.freedesktop.portal.FileChooser", in_signature="ssa{sv}", out_signature="o", sender_keyword="sender")
    def OpenFile(self, parent, title, options, sender=None):
        return self.answer(sender, options, title)

    @dbus.service.method("org.freedesktop.portal.FileChooser", in_signature="ssa{sv}", out_signature="o", sender_keyword="sender")
    def SaveFile(self, parent, title, options, sender=None):
        return self.answer(sender, options, title)

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, interface, prop):
        return dbus.UInt32(4)

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        return {"version": dbus.UInt32(4)}


portal = Portal(bus, "/org/freedesktop/portal/desktop")
GLib.MainLoop().run()
