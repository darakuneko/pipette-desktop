// SPDX-License-Identifier: GPL-2.0-or-later
// The Windows installer's build, without makensis: what it is told, and what
// can be checked of its scripts by reading them.

import { readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { describe, expect, it } from 'vitest'

import { REPO_ROOT } from '../script-vitest-config'
import { compareVersions } from '../update-manifest/version'
import {
  checkMakensisVersion,
  estimatedSizeKib,
  findMakensis,
  makensisArgs,
  packedFiles,
  SCRIPT,
  unknownConstants,
  versionWithBuild,
} from './installer'

const WINDOWS = join(REPO_ROOT, 'crates/pipette-ui/packaging/windows')

/** A script of the installer without its comment lines. */
function code(name: string): string {
  return readFileSync(join(WINDOWS, name), 'utf8')
    .split('\n')
    .filter((line) => !line.trimStart().startsWith(';'))
    .join('\n')
}

const INSTALLER_SCRIPTS = ['installer.nsi', 'utils.nsh', 'semver.nsh', 'remove-v04.nsh']
const installerCode = INSTALLER_SCRIPTS.map(code).join('\n')

function matches(text: string, pattern: RegExp): string[] {
  return [...new Set([...text.matchAll(pattern)].map((match) => match[1]))].sort()
}

const build = (sizeOf: (path: string) => number = () => 1024) =>
  makensisArgs({ root: '/repo', releaseDir: '/repo/target/release', out: '/repo/dist/out.exe', version: '0.8.0-beta.2', sizeOf })

describe('the command line of makensis', () => {
  it('names every file and value that changes from build to build', () => {
    const args = build()
    expect(args.slice(0, 3)).toEqual(['-V3', '-INPUTCHARSET', 'UTF8'])
    expect(args.at(-1)).toBe(join('/repo', SCRIPT))
    expect(args).toContain('-DVERSION=0.8.0-beta.2')
    expect(args).toContain('-DVERSION_WITH_BUILD=0.8.0.0')
    expect(args).toContain('-DESTIMATED_SIZE=4')
    expect(args).toContain(`-DMAIN_BINARY_SRC=${resolve('/repo/target/release/pipette.exe')}`)
    expect(args).toContain(`-DSIDECAR_SRC=${resolve('/repo/target/release/pipette-mcp.exe')}`)
    expect(args).toContain(`-DLICENSE_SRC=${join('/repo', 'LICENSE')}`)
    expect(args).toContain(`-DNOTICES_SRC=${join('/repo', 'dist/THIRD-PARTY-LICENSES.txt')}`)
    expect(args).toContain(`-DICON_SRC=${join('/repo', 'build/icon.ico')}`)
    expect(args).toContain(`-DOUTFILE=${resolve('/repo/dist/out.exe')}`)
  })

  it('defines what the script requires and nothing else', () => {
    const required = matches(code('installer.nsi'), /^!ifndef (\w+)$/gm)
    const given = build()
      .filter((arg) => arg.startsWith('-D'))
      .map((arg) => arg.slice(2, arg.indexOf('=')))
      .sort()
    expect(given).toEqual(required)
  })

  it('fails on a file that is not there', () => {
    const without = (name: string) => (path: string) => {
      if (path.endsWith(name)) throw new Error('ENOENT')
      return 1
    }
    for (const name of [...Object.values(packedFiles('/repo', '/repo/target/release')), 'icon.ico']) {
      expect(() => build(without(name))).toThrow(`${name.split('/').at(-1)} not found`)
    }
  })
})

describe('versionWithBuild', () => {
  it('gives the four numbers of the version resource', () => {
    expect(versionWithBuild('0.7.0')).toBe('0.7.0.0')
    expect(versionWithBuild('0.8.0-beta.2')).toBe('0.8.0.0')
    expect(versionWithBuild('1.2.3+45')).toBe('1.2.3.45')
    expect(versionWithBuild('1.2.3+build.4')).toBe('1.2.3.0')
    expect(() => versionWithBuild('1.2')).toThrow('not a version')
    expect(() => versionWithBuild('1.2.70000')).toThrow('above 65535')
  })
})

describe('estimatedSizeKib', () => {
  it('adds the sizes before it rounds down', () => {
    expect(estimatedSizeKib([1023, 1, 1500])).toBe(2)
    expect(estimatedSizeKib([])).toBe(0)
  })
})

describe('makensis', () => {
  it('is the one named, found on the search path, or where its installer puts it', () => {
    expect(findMakensis({ MAKENSIS: '/x/makensis' }, () => false, 'linux')).toBe('/x/makensis')
    expect(findMakensis({ PATH: '/a:/b' }, (path) => path === join('/b', 'makensis'), 'linux')).toBe(join('/b', 'makensis'))
    const installed = join('C:\\Program Files (x86)', 'NSIS', 'makensis.exe')
    expect(findMakensis({ Path: 'C:\\a;C:\\b' }, (path) => path === installed, 'win32')).toBe(installed)
    expect(() => findMakensis({ PATH: '/a' }, () => false, 'linux')).toThrow('makensis not found')
  })

  it('must be 3.10 or newer', () => {
    for (const version of ['v3.10', 'v3.11\n', 'v3.10.1', 'v4.0']) expect(() => checkMakensisVersion(version)).not.toThrow()
    for (const version of ['v3.09', 'v2.51']) expect(() => checkMakensisVersion(version)).toThrow('older')
    expect(() => checkMakensisVersion('unknown')).toThrow('names no version')
  })

  it("is held to its warnings about what nothing defines", () => {
    const log = 'Processing\nwarning 6000: unknown variable/constant "{NAME}" detected, ignoring\nwarning 6001: other\n'
    expect(unknownConstants(log)).toEqual(['warning 6000: unknown variable/constant "{NAME}" detected, ignoring'])
    expect(unknownConstants('Output: "x.exe"')).toEqual([])
  })
})

describe("the installer's scripts", () => {
  it('have a text for each name they use, and use each text', () => {
    const texts = matches(code('english.nsh'), /^LangString (\w+) /gm)
    expect(matches(installerCode, /\$\((\w+)\)/g)).toEqual(texts)
  })

  it('call no plug-in but those NSIS comes with', () => {
    // A plug-in call starts its line; System and nsDialogs are NSIS's own.
    expect(matches(installerCode, /^\s*(\w+)::\w+/gm)).toEqual(['System', 'nsDialogs'])
  })

  it('compare versions as the release scripts do', () => {
    const cases = [...code('semver-test.nsi').matchAll(/!insertmacro EXPECT "([^"]*)" "([^"]*)" (-?\d)/g)]
    expect(cases.length).toBeGreaterThan(15)
    for (const [, a, b, wanted] of cases) {
      // An installation that names no version has no place in the release
      // scripts' order.
      expect(b === '' ? 1 : compareVersions(a, b), `${a} against ${b}`).toBe(Number(wanted))
    }
  })
})
