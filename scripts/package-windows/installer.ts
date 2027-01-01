// SPDX-License-Identifier: GPL-2.0-or-later
// The Windows installer from a release build: what makensis is told about
// crates/pipette-ui/packaging/windows/installer.nsi, and running it.

import { join, resolve } from 'node:path'

/** The installer's script, from the repository root. */
export const SCRIPT = 'crates/pipette-ui/packaging/windows/installer.nsi'

/** The installer written, from the repository root: the release's file name,
 *  which the update manifest names too. */
export const OUTPUT = 'dist/Pipette-win-x64.exe'

/** The oldest makensis that compiles the script: the one of the
 *  windows-2022 runner. */
export const MINIMUM_MAKENSIS = [3, 10] as const

const VERSION = /^(\d+)\.(\d+)\.(\d+)(?:-[0-9A-Za-z.-]+)?(?:\+([0-9A-Za-z.-]+))?$/

/** `version` as the four numbers of a Windows version resource: a numeric
 *  build part is the fourth, and a pre-release part is left out. */
export function versionWithBuild(version: string): string {
  const match = VERSION.exec(version)
  if (!match) throw new Error(`${JSON.stringify(version)} is not a version`)
  const [, major, minor, patch, build] = match
  const fourth = build !== undefined && /^\d+$/.test(build) ? build : '0'
  const fields = [major, minor, patch, fourth].map(Number)
  if (fields.some((field) => field > 65535)) throw new Error(`${version} has a field above 65535`)
  return fields.join('.')
}

/** The size of the packed files as the installed apps list counts it. */
export function estimatedSizeKib(bytes: readonly number[]): number {
  return Math.floor(bytes.reduce((sum, size) => sum + size, 0) / 1024)
}

/** The files the installer packs, by the define the script takes each as. */
export function packedFiles(root: string, releaseDir: string): Record<string, string> {
  return {
    MAIN_BINARY_SRC: resolve(releaseDir, 'pipette.exe'),
    SIDECAR_SRC: resolve(releaseDir, 'pipette-mcp.exe'),
    LICENSE_SRC: join(root, 'LICENSE'),
    // Written by `pnpm run licenses:third-party`.
    NOTICES_SRC: join(root, 'dist', 'THIRD-PARTY-LICENSES.txt'),
  }
}

export interface Build {
  root: string
  releaseDir: string
  out: string
  version: string
  /** The size of a file; throws when there is none. */
  sizeOf: (path: string) => number
}

/** The command line of makensis. */
export function makensisArgs({ root, releaseDir, out, version, sizeOf }: Build): string[] {
  const icon = join(root, 'build', 'icon.ico')
  const files = packedFiles(root, releaseDir)
  const size = (path: string): number => {
    try {
      return sizeOf(path)
    } catch {
      throw new Error(`${path} not found`)
    }
  }
  size(icon)
  const defines = {
    VERSION: version,
    VERSION_WITH_BUILD: versionWithBuild(version),
    ESTIMATED_SIZE: String(estimatedSizeKib(Object.values(files).map(size))),
    ...files,
    ICON_SRC: icon,
    OUTFILE: resolve(out),
  }
  return [
    '-V3',
    // The script's texts are UTF-8 without a byte order mark.
    '-INPUTCHARSET',
    'UTF8',
    ...Object.entries(defines).map(([name, value]) => `-D${name}=${value}`),
    join(root, SCRIPT),
  ]
}

/** Where makensis is: `MAKENSIS`, else on the search path, else where its
 *  installer puts it. */
export function findMakensis(
  env: Record<string, string | undefined>,
  exists: (path: string) => boolean,
  platform: NodeJS.Platform,
): string {
  if (env.MAKENSIS) return env.MAKENSIS
  const windows = platform === 'win32'
  const name = windows ? 'makensis.exe' : 'makensis'
  const directories = (env.PATH ?? env.Path ?? '').split(windows ? ';' : ':').filter(Boolean)
  if (windows) directories.push(join(env['ProgramFiles(x86)'] ?? 'C:\\Program Files (x86)', 'NSIS'))
  const found = directories.map((directory) => join(directory, name)).find(exists)
  if (found === undefined) {
    const minimum = MINIMUM_MAKENSIS.join('.')
    throw new Error(`makensis not found: install NSIS ${minimum} or newer, or set MAKENSIS`)
  }
  return found
}

/** Throws unless `output`, of `makensis -VERSION`, names a version that
 *  compiles the script. */
export function checkMakensisVersion(output: string): void {
  const match = /^v(\d+)\.(\d+)/.exec(output.trim())
  const minimum = MINIMUM_MAKENSIS.join('.')
  if (!match) throw new Error(`makensis names no version: ${JSON.stringify(output.trim())}`)
  const [major, minor] = [Number(match[1]), Number(match[2])]
  const [wantedMajor, wantedMinor] = MINIMUM_MAKENSIS
  if (major < wantedMajor || (major === wantedMajor && minor < wantedMinor)) {
    throw new Error(`makensis ${output.trim()} is older than ${minimum}`)
  }
}

/** The lines of a build's log about a `${…}` that nothing defines: makensis
 *  only warns, and packs the text as it stands. */
export function unknownConstants(log: string): string[] {
  return log.split('\n').filter((line) => line.includes('unknown variable/constant'))
}
