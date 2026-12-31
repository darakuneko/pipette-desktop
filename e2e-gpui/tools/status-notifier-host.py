# SPDX-License-Identifier: GPL-2.0-or-later
"""A stand-in for the desktop's tray on a private session bus.

Usage: DBUS_SESSION_BUS_ADDRESS=... python3 status-notifier-host.py DIR

It owns the StatusNotifierWatcher name, says a host is there, and appends each
registered item to DIR/items.log. Start it before the app: an app that finds no
watcher shows its window instead of starting in the tray.
"""

import os
import sys

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

LOG = os.path.join(os.path.abspath(sys.argv[1]), "items.log")
IFACE = "org.kde.StatusNotifierWatcher"

dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()


class Watcher(dbus.service.Object):
    @dbus.service.method(IFACE, in_signature="s", sender_keyword="sender")
    def RegisterStatusNotifierItem(self, service, sender=None):
        with open(LOG, "a") as log:
            log.write("%s %s\n" % (service, sender))

    @dbus.service.method(IFACE, in_signature="s")
    def RegisterStatusNotifierHost(self, service):
        pass

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, interface, prop):
        return self.GetAll(interface)[prop]

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        return {
            "IsStatusNotifierHostRegistered": dbus.Boolean(True),
            "ProtocolVersion": dbus.Int32(0),
            "RegisteredStatusNotifierItems": dbus.Array([], signature="s"),
        }


name = dbus.service.BusName(IFACE, bus)
watcher = Watcher(bus, "/StatusNotifierWatcher")
GLib.MainLoop().run()
