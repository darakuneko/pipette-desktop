# SPDX-License-Identifier: GPL-2.0-or-later
"""Reads the last tray item registered at status-notifier-host.py.

Usage: DBUS_SESSION_BUS_ADDRESS=... python3 tray-menu.py DIR [LABEL]

Prints one JSON object with the title, the tooltip and the menu rows. With
LABEL, the row of that label is then clicked.
"""

import json
import os
import sys

import dbus

with open(os.path.join(sys.argv[1], "items.log")) as log:
    _, sender = [line for line in log.read().split("\n") if line][-1].split()

bus = dbus.SessionBus()
item = bus.get_object(sender, "/StatusNotifierItem")
props = dbus.Interface(item, dbus.PROPERTIES_IFACE).GetAll("org.kde.StatusNotifierItem")
menu = dbus.Interface(bus.get_object(sender, props["Menu"]), "com.canonical.dbusmenu")
_, layout = menu.GetLayout(0, -1, [])
rows = [
    {
        "id": int(row),
        "label": str(p.get("label", p.get("type", ""))),
        "enabled": bool(p.get("enabled", True)),
    }
    for row, p, _ in layout[2]
]
tooltip = props.get("ToolTip")
print(json.dumps({"title": str(props.get("Title")), "tooltip": str(tooltip[2]) if tooltip else None, "menu": rows}, ensure_ascii=False))

if len(sys.argv) > 2:
    found = [row for row in rows if row["label"] == sys.argv[2]]
    if not found:
        sys.exit("no menu row labelled %r" % sys.argv[2])
    menu.Event(found[0]["id"], "clicked", dbus.String(""), 0)
