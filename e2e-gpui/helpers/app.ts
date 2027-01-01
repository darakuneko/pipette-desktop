// SPDX-License-Identifier: GPL-2.0-or-later
//
// The app (pipette-ui built with the `driver` and `dev-tools` features) on a
// test's desktop: started with the virtual keyboard only, driven through
// gpui-kit's UI driver by element id, and stopped as a signal stops it.

import { spawn, type ChildProcess } from 'node:child_process'
import { createWriteStream, existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import type { Desktop } from './desktop'
import { LineSocket } from './line-socket'
import { until } from './until'

const ROOT = join(import.meta.dirname, '..', '..')

/** The program: `PIPETTE_GPUI_BIN`, else the workspace's debug build. */
export function programPath(): string {
  const path = process.env.PIPETTE_GPUI_BIN ?? join(ROOT, 'src-tauri', 'target', 'debug', 'pipette')
  if (!existsSync(path)) throw new Error(`no program at ${path}: build pipette-ui with --features driver,dev-tools`)
  return path
}

/** No server listens there; a test with a fake says where it is. */
const NOWHERE = 'http://127.0.0.1:9'
/** How long a tap holds a key: a few reads of the matrix. */
const TAP_MS = 60

export interface Element {
  label: string | null
  value: string | null
  visible: boolean
  disabled: boolean | null
  checked?: boolean
  selected?: boolean
  focused: boolean
  bounds: { x: number; y: number; width: number; height: number }
  /** The ids from the window down to the element. */
  path?: string[]
}

let launches = 0

/** The apps not yet ended, for what is kept of a failed test. */
export const running = new Set<App>()

export class App {
  private output: string | null = null

  private constructor(
    readonly desktop: Desktop,
    /** The driver's socket, which an app that starts itself again takes too. */
    readonly driverPath: string,
    private readonly child: ChildProcess,
    private readonly driver: LineSocket | null,
    private readonly keys: LineSocket,
    private readonly read: () => string,
  ) {}

  /** Starts the app and waits for its window, unless `window` is false (a
   *  start into the tray). */
  static async launch(desktop: Desktop, extra: Record<string, string> = {}, window = true): Promise<App> {
    launches += 1
    const driverPath = join(desktop.root, `d${launches}.sock`)
    const keysPath = join(desktop.root, `k${launches}.sock`)
    const logPath = join(desktop.root, `app${launches}.log`)
    const log = createWriteStream(logPath)
    const child = spawn(programPath(), [], {
      env: {
        ...desktop.env,
        PIPETTE_USER_DATA_DIR: desktop.userData,
        PIPETTE_VIRTUAL_DEVICE: 'only',
        PIPETTE_E2E: '1',
        PIPETTE_DEV_KEYSTORE: 'file',
        // The app takes only a directory inside its userData directory.
        PIPETTE_DEV_AUTOSTART_DIR: join(desktop.userData, 'autostart'),
        PIPETTE_DEV_VIRTUAL_CONTROL: keysPath,
        PIPETTE_HUB_URL: NOWHERE,
        PIPETTE_NOTIFICATION_URL: NOWHERE,
        PIPETTE_UPDATER_MANIFEST_URL: NOWHERE,
        GPUI_KIT_DRIVER: `socket:${driverPath}`,
        GPUI_KIT_DRIVER_SIZE: '1440x1024',
        ...extra,
      },
      stdio: ['ignore', 'pipe', 'pipe'],
    })
    child.stdout?.pipe(log, { end: false })
    child.stderr?.pipe(log, { end: false })
    const read = (): string => (existsSync(logPath) ? readFileSync(logPath, 'utf8') : '')
    const connect = (what: string, path: string): Promise<LineSocket> =>
      until(what, async () => {
        if (child.exitCode !== null) return null
        return existsSync(path) ? await LineSocket.connect(path) : null
      })
    try {
      const keys = await connect('the virtual keyboard control', keysPath)
      // The driver starts with the first window.
      const driver = window ? await connect('the app window', driverPath) : null
      const app = new App(desktop, driverPath, child, driver, keys, read)
      running.add(app)
      return app
    } catch (err) {
      child.kill('SIGKILL')
      throw new Error(`${String(err)}\nthe app (exit ${child.exitCode}) wrote:\n${read().slice(-4000)}`)
    }
  }

  get pid(): number {
    return this.child.pid ?? 0
  }

  log(): string {
    return this.output ?? this.read()
  }

  private async send(line: string): Promise<Record<string, unknown>> {
    if (this.driver === null) throw new Error('the app was started without a window')
    return JSON.parse(await this.driver.send(line)) as Record<string, unknown>
  }

  private async command(line: string): Promise<void> {
    const reply = await this.send(line)
    if (reply.ok !== true) throw new Error(`${line}: ${JSON.stringify(reply)}`)
  }

  async find(id: string): Promise<Element | null> {
    return (await this.findAll(`id:${id}`))[0] ?? null
  }

  /** The elements the driver's selector names (`id:…`, `label:…`, `role:…`,
   *  `within=…`), in the order it lists them. */
  async findAll(selector: string): Promise<Element[]> {
    const reply = (await this.send(`find ${selector}`)) as { elements?: Element[] }
    return reply.elements ?? []
  }

  /** The element with the id, once it is shown. */
  shown(id: string, timeoutMs?: number): Promise<Element> {
    return until(`the element ${id}`, () => this.find(id), timeoutMs)
  }

  async gone(id: string): Promise<void> {
    await until(`${id} to go`, async () => (await this.find(id)) === null)
  }

  async exists(id: string): Promise<boolean> {
    return (await this.find(id)) !== null
  }

  /** The element once it passes `want`. */
  when(id: string, what: string, want: (element: Element) => boolean): Promise<Element> {
    return until(`${id} ${what}`, async () => {
      const found = await this.find(id)
      return found !== null && want(found) ? found : null
    })
  }

  async label(id: string): Promise<string> {
    return (await this.when(id, 'to have a label', (e) => e.label !== null)).label ?? ''
  }

  /** Clicks the element once it is shown and takes clicks. */
  async click(id: string): Promise<void> {
    await this.when(id, 'to take a click', (e) => e.disabled !== true)
    await until(`a click on ${id}`, async () => (await this.send(`click id:${id}`)).ok === true)
  }

  /** Clicks what ends the app, whose driver may be gone before it replies. */
  async clickToEnd(id: string): Promise<void> {
    await this.when(id, 'to take a click', (e) => e.disabled !== true)
    await this.send(`click id:${id}`).catch((err: unknown) => {
      if (!String(err).includes('the socket closed')) throw err
    })
  }

  /** Ends the app as a system does (a logout, the Dock's Quit), with no quit
   *  request before it: the quit sequence holds the window's thread. */
  async endBySystem(): Promise<void> {
    await this.send('quit').catch((err: unknown) => {
      if (!String(err).includes('the socket closed')) throw err
    })
  }

  async clickAt(x: number, y: number, count = 1): Promise<void> {
    await this.command(`click ${x} ${y}${count > 1 ? ` count=${count}` : ''}`)
  }

  /** Moves the pointer, or presses or releases the left button there. */
  async pointer(action: 'move' | 'down' | 'up', x: number, y: number): Promise<void> {
    await this.command(`${action} ${x} ${y}`)
  }

  /** The driver's windows: their size in logical pixels. */
  async windows(): Promise<Array<{ width: number; height: number }>> {
    return ((await this.send('windows')) as { windows: Array<{ width: number; height: number }> }).windows
  }

  async resize(width: number, height: number): Promise<void> {
    await this.command(`resize ${width} ${height}`)
  }

  async key(chord: string): Promise<void> {
    await this.command(`key ${chord}`)
  }

  async type(text: string): Promise<void> {
    await this.command(`type ${text}`)
  }

  async drag(from: [number, number], to: [number, number]): Promise<void> {
    await this.command(`drag ${from[0]} ${from[1]} to ${to[0]} ${to[1]}`)
  }

  /** Flips the switch at the right end of a settings row. */
  async toggle(row: string): Promise<void> {
    const { x, y, width, height } = (await this.shown(row)).bounds
    await this.clickAt(x + width - 34, y + height / 2)
  }

  /** Opens the Settings window of the device list on a tab. */
  async settings(tab: 'data' | 'tools' | 'about'): Promise<void> {
    await this.click('settings-button')
    await this.click(`settings-tab-${tab}`)
  }

  /** Chooses an option of a select that is `steps` below the chosen one. */
  async select(id: string, steps: number): Promise<void> {
    await this.click(id)
    for (let i = 0; i < Math.abs(steps); i += 1) await this.key(steps > 0 ? 'down' : 'up')
    await this.key('enter')
  }

  /** Types `keys` on the virtual keyboard's matrix as a person taps them: the
   *  app reads the matrix at its own pace, so each is held for a moment. */
  async tap(keys: Array<[number, number]>): Promise<void> {
    const moment = () => new Promise((done) => setTimeout(done, TAP_MS))
    for (const key of keys) {
      await this.keyboard({ press: key })
      await moment()
      await this.keyboard({ release: key })
      await moment()
    }
  }

  /** The centre of a key of the virtual keyboard's top row, whose keys are
   *  one unit wide. */
  async topKeyAt(column: number): Promise<[number, number]> {
    const board = (await this.shown('keymap-keyboard')).bounds
    return [board.x + 29 + 54 * column, board.y + 29]
  }

  /** A command of the virtual keyboard's keys. */
  async keyboard(command: Record<string, unknown>): Promise<{ unlocked: boolean }> {
    const reply = JSON.parse(await this.keys.send(JSON.stringify(command))) as { ok: boolean; unlocked: boolean }
    if (!reply.ok) throw new Error(`the virtual keyboard refused ${JSON.stringify(command)}`)
    return reply
  }

  /** Connects the virtual keyboard from the device list. */
  async connect(): Promise<void> {
    await this.click('device-button-0')
    await this.keyboardShown()
  }

  /** Waits for the keyboard's page, done with the keyboard: while it is being
   *  read or its files are downloaded, the page is drawn under an overlay that
   *  takes the clicks. */
  async keyboardShown(): Promise<void> {
    await this.shown('primary-pane')
    await this.shown('status-bar')
    await this.gone('connecting-overlay')
  }

  /** Holds the unlock keys until the dialog goes. */
  async unlock(): Promise<void> {
    await this.shown('unlock-dialog')
    await this.keyboard({ unlockCounterMax: 3 })
    await this.keyboard({ press: [0, 0] })
    await this.keyboard({ press: [0, 1] })
    await this.gone('unlock-dialog')
    await this.keyboard({ releaseAll: true })
  }

  private ran(): boolean {
    return this.child.exitCode !== null || this.child.signalCode !== null
  }

  /** Waits for the process to end and answers its exit code. */
  async ended(timeoutMs = 30_000): Promise<number | null> {
    await until('the app to end', () => this.ran(), timeoutMs)
    this.forget()
    return this.child.exitCode
  }

  /** SIGTERM, which runs the quit sequence; answers the exit code. */
  quit(): Promise<number | null> {
    this.child.kill('SIGTERM')
    return this.ended()
  }

  kill(): void {
    if (!this.ran()) this.child.kill('SIGKILL')
    this.forget()
  }

  private forget(): void {
    this.output ??= this.read()
    this.driver?.close()
    this.keys.close()
    running.delete(this)
  }
}
