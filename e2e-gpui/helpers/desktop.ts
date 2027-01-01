// SPDX-License-Identifier: GPL-2.0-or-later
//
// A desktop of a test's own: a virtual X server numbered from 90, a private
// session bus with stand-ins for the file chooser portal and the tray
// (tools/), a temporary home and data folder, and an `xdg-open` that only
// writes down what it was asked to open. Nothing of the real session is
// reached: the environment is built from nothing, so no Wayland socket,
// display or bus of the person running the tests is in it.

import { execFile, spawn, type ChildProcess } from 'node:child_process'
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { promisify } from 'node:util'
import { until } from './until'

const run = promisify(execFile)
const TOOLS = join(import.meta.dirname, '..', 'tools')
const FIRST_DISPLAY = 90
const DISPLAYS = 110

export interface Desktop {
  /** The test's folder; everything below goes with it. */
  root: string
  /** The app's data folder, empty at first. */
  userData: string
  /** Where the stand-ins read what to answer and write what they saw. */
  state: string
  /** The environment of a program on this desktop. */
  env: Record<string, string>
  /** The next file dialog is answered with these paths. */
  chooseFiles: (...paths: string[]) => void
  /** The file dialogs asked for, oldest first: the name offered, and the
   *  folder to start in, empty when that is left to the desktop. */
  fileDialogs: () => Array<{ name: string; folder: string }>
  /** A picture of the whole screen, or of one window by its X id
   *  (ImageMagick's `import`). */
  screenshot: (path: string, window?: number) => Promise<void>
  /** The addresses the app asked to open, oldest first. */
  opened: () => string[]
  close: () => Promise<void>
}

/** The processes whose environment names `userData`: the apps of a desktop,
 *  also one an app started itself. */
export function appsOf(userData: string): number[] {
  const marker = `PIPETTE_USER_DATA_DIR=${userData}\0`
  return readdirSync('/proc')
    .filter((name) => /^\d+$/.test(name))
    .filter((name) => {
      try {
        return readFileSync(`/proc/${name}/environ`, 'utf8').includes(marker)
      } catch {
        // Gone, or another user's.
        return false
      }
    })
    .map(Number)
}

async function startXvfb(screen: string): Promise<{ display: string; server: ChildProcess }> {
  // Workers start at once: each begins at a number of its own.
  const offset = (process.pid * 7) % DISPLAYS
  for (let i = 0; i < DISPLAYS; i += 1) {
    const number = FIRST_DISPLAY + ((offset + i) % DISPLAYS)
    if (existsSync(`/tmp/.X11-unix/X${number}`) || existsSync(`/tmp/.X${number}-lock`)) continue
    const server = spawn('Xvfb', [`:${number}`, '-screen', '0', screen, '-nolisten', 'tcp'], {
      stdio: 'ignore',
    })
    // The lock names the server that holds the display: another worker's may
    // have taken the number first, and its socket would look like this one's.
    const holds = (): boolean => {
      const lock = `/tmp/.X${number}-lock`
      return existsSync(lock) && Number(readFileSync(lock, 'utf8')) === server.pid
    }
    const state = await until(
      `the X server :${number}`,
      () => {
        if (server.exitCode !== null) return 'gone'
        return holds() && existsSync(`/tmp/.X11-unix/X${number}`) ? 'up' : null
      },
      10_000,
    )
    if (state === 'up') return { display: `:${number}`, server }
  }
  throw new Error(`no free display from :${FIRST_DISPLAY}`)
}

/** A private session bus and its address. */
async function startBus(): Promise<{ address: string; daemon: ChildProcess }> {
  const daemon = spawn('dbus-daemon', ['--session', '--nofork', '--print-address=1'], {
    stdio: ['ignore', 'pipe', 'ignore'],
  })
  let printed = ''
  daemon.stdout?.on('data', (chunk: Buffer) => {
    printed += chunk.toString()
  })
  const address = await until('the session bus', () => (printed.includes('\n') ? printed.split('\n')[0] : null))
  return { address, daemon }
}

async function owned(name: string, env: Record<string, string>): Promise<boolean> {
  const call = ['--session', '--print-reply', '--dest=org.freedesktop.DBus', '/org/freedesktop/DBus']
  const { stdout } = await run('dbus-send', [...call, 'org.freedesktop.DBus.NameHasOwner', `string:${name}`], { env })
  return stdout.includes('boolean true')
}

/** The window's default size, so that the app's window fills the screen. */
const SCREEN = '1440x1024x24'

export async function openDesktop(screen = SCREEN): Promise<Desktop> {
  // Short, as the sockets below it have a length limit.
  const root = mkdtempSync(join(tmpdir(), 'pg-'))
  const [userData, state, home, bin] = ['data', 'state', 'home', 'bin'].map((name) => {
    const path = join(root, name)
    mkdirSync(path, { mode: 0o700 })
    return path
  })
  const openedLog = join(state, 'opened.log')
  const opener = join(bin, 'xdg-open')
  writeFileSync(opener, `#!/bin/sh\nprintf '%s\\n' "$1" >>'${openedLog}'\n`)
  chmodSync(opener, 0o755)

  const children: ChildProcess[] = []
  const close = async (): Promise<void> => {
    for (const pid of appsOf(userData)) process.kill(pid, 'SIGKILL')
    for (const child of [...children].reverse()) {
      if (child.exitCode !== null || child.signalCode !== null) continue
      const ended = new Promise((done) => child.once('exit', done))
      child.kill('SIGTERM')
      await ended
    }
    rmSync(root, { recursive: true, force: true })
  }
  try {
    const { display, server } = await startXvfb(screen)
    children.push(server)
    const { address, daemon } = await startBus()
    children.push(daemon)
    const env: Record<string, string> = {
      PATH: `${bin}:${process.env.PATH ?? ''}`,
      HOME: home,
      XDG_CONFIG_HOME: join(home, '.config'),
      XDG_DATA_HOME: join(home, '.local', 'share'),
      XDG_CACHE_HOME: join(home, '.cache'),
      LANG: 'C.UTF-8',
      DISPLAY: display,
      XDG_SESSION_TYPE: 'x11',
      GDK_BACKEND: 'x11',
      GSETTINGS_BACKEND: 'memory',
      DBUS_SESSION_BUS_ADDRESS: address,
    }
    for (const tool of ['file-chooser-portal.py', 'status-notifier-host.py']) {
      children.push(spawn('python3', [join(TOOLS, tool), state], { env, stdio: 'ignore' }))
    }
    await until('the stand-ins on the bus', async () =>
      (await owned('org.freedesktop.portal.Desktop', env)) && (await owned('org.kde.StatusNotifierWatcher', env)),
    )
    return {
      root,
      userData,
      state,
      env,
      chooseFiles: (...paths) => writeFileSync(join(state, 'next.txt'), `${paths.join('\n')}\n`),
      fileDialogs: () => {
        const log = join(state, 'requests.log')
        const lines = existsSync(log) ? readFileSync(log, 'utf8').split('\n').filter(Boolean) : []
        return lines.map((line) => line.split(' | ')).map(([, name, folder]) => ({ name, folder }))
      },
      screenshot: async (path, window) => {
        const target = window === undefined ? 'root' : `0x${window.toString(16)}`
        await run('import', ['-display', display, '-window', target, '-depth', '8', `png24:${path}`], { env })
      },
      opened: () => (existsSync(openedLog) ? readFileSync(openedLog, 'utf8').split('\n').filter(Boolean) : []),
      close,
    }
  } catch (err) {
    await close()
    throw err
  }
}
