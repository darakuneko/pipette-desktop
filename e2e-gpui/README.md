# End-to-end tests of the GPUI app

Whole ways through the built program (`pipette-ui`) that unit tests cannot
show: restarts on the same data folder, the file dialog, the tray and a second
start, an end the system asks for, updates, Cloud Sync, the Hub and MCP.
Linux only.

## Run

Needs Xvfb, `dbus-daemon`, ImageMagick's `import`, `xwininfo`, and Python 3 with
`dbus-python` and PyGObject (`python3-dbus`, `python3-gi` on Debian and
Ubuntu).

```sh
(cd src-tauri && cargo build -p pipette-mcp)
(cd src-tauri && cargo build -p pipette-ui --features driver,dev-tools)
pnpm test:e2e-gpui
```

The two builds are separate commands: built in one, `pipette` came out without
the development tools. `PIPETTE_GPUI_BIN` names another `pipette`; the
`pipette-mcp` beside it is used.

## What a test gets

- `helpers/desktop.ts`: its own Xvfb (display 90 and up), D-Bus, `HOME` and data
  folder, the two stand-ins below, and an `xdg-open` that only notes the address.
- `helpers/app.ts`: the program with the virtual keyboard only
  (`PIPETTE_VIRTUAL_DEVICE=only`), driven by element id through gpui-kit's
  driver, and the virtual keyboard's keys through `PIPETTE_DEV_VIRTUAL_CONTROL`.
  Servers that a test does not fake point at a closed port.
- `helpers/session.ts`: a failed test leaves a picture of the screen and the
  apps' logs in `results/<test>/`.

Wait for what should happen with `until`, not for a length of time. Click and
type through the app's ids; an element needs to be observed by the driver to be
found.

## Stand-ins

- `tools/file-chooser-portal.py`: answers the next file dialog with the paths
  written to `$state/next.txt`, one per line, or cancels it when there is none.
  Each request is noted in `$state/requests.log`.
- `tools/status-notifier-host.py`: a tray that takes the app's icon. Start it
  before the app.
- `tools/tray-menu.py "$state" [LABEL]`: prints the tray item's tooltip and menu,
  and clicks the row labelled `LABEL`.

## The operation guide's screenshots

`doc-capture/` takes them from the program built as above. It also needs the
`en_US.UTF-8` locale, a Japanese font, and `libXtst` (`libxtst6`).

```sh
PIPETTE_DOC_SCREENSHOT_DIR="$(mktemp -d)" pnpm doc:screenshots
```

Without the variable the pictures go to `docs/screenshots`. The variable takes
only a directory inside the temporary directory. Each `*.capture.ts` has a
desktop and an app of its own, and writes names no other file writes. The
pictures are the window as the test's X server shows it, since gpui-kit's
driver cannot render one on Linux; `tools/x-input.py` moves the server's
pointer and types by keycode for the captures.

## The Tauri data folder

`fixtures/tauri-data` is a data folder written by the Tauri app of version
0.6.4. `tools/make-tauri-data-folder.e2e.ts` writes it again; its first lines
say how.
