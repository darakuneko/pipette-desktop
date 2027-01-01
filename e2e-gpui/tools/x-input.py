# SPDX-License-Identifier: GPL-2.0-or-later
"""Input from the X server itself, for what the app's UI driver cannot give.

Usage: DISPLAY=:N python3 x-input.py warp X Y
       DISPLAY=:N python3 x-input.py keys [+]KEYCODE...

`warp` moves the server's own pointer: the driver moves only the pointer the
app sees, and where the server's pointer rests over a window, the app takes it
to be there. `keys` taps X keycodes in the focused window, "+" with Shift
held: a key of the driver has no keycode, so it has no position on the
keyboard.
"""

import ctypes
import sys
import time

SHIFT_KEYCODE = 50

xlib = ctypes.CDLL("libX11.so.6")
xlib.XOpenDisplay.restype = ctypes.c_void_p
xlib.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
xlib.XDefaultRootWindow.restype = ctypes.c_ulong
xlib.XWarpPointer.argtypes = (
    [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_ulong] + [ctypes.c_int] * 2 + [ctypes.c_uint] * 2 + [ctypes.c_int] * 2
)
xlib.XSync.argtypes = [ctypes.c_void_p, ctypes.c_int]
xlib.XCloseDisplay.argtypes = [ctypes.c_void_p]


def tap(display, keys):
    xtst = ctypes.CDLL("libXtst.so.6")
    xtst.XTestFakeKeyEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]

    def send(code, down):
        xtst.XTestFakeKeyEvent(display, code, down, 0)
        xlib.XSync(display, 0)
        # The app handles a key before the next one comes.
        time.sleep(0.08)

    for key in keys:
        shift = key.startswith("+")
        code = int(key.lstrip("+"))
        if shift:
            send(SHIFT_KEYCODE, 1)
        send(code, 1)
        send(code, 0)
        if shift:
            send(SHIFT_KEYCODE, 0)


def main():
    display = xlib.XOpenDisplay(None)
    if not display:
        sys.exit("no X display")
    command, args = sys.argv[1], sys.argv[2:]
    if command == "warp":
        root = xlib.XDefaultRootWindow(display)
        xlib.XWarpPointer(display, 0, root, 0, 0, 0, 0, int(args[0]), int(args[1]))
    elif command == "keys":
        tap(display, args)
    else:
        sys.exit("usage: x-input.py warp X Y | keys [+]KEYCODE...")
    xlib.XCloseDisplay(display)


main()
