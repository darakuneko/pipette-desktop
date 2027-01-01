// SPDX-License-Identifier: GPL-2.0-or-later
//
// The only places the capture writes: the userData directory of a capture's
// desktop, which must be a temporary directory away from any real
// configuration directory, and the screenshot directory, which is
// docs/screenshots or a directory inside the temporary directory.

import { lstatSync, realpathSync, unlinkSync } from 'node:fs'
import { homedir, tmpdir } from 'node:os'
import { basename, dirname, isAbsolute, join, relative, resolve, sep } from 'node:path'

const PROJECT_ROOT = resolve(import.meta.dirname, '..', '..')

/** `path` with every symbolic link resolved, the part that does not exist
 *  yet appended as it is (the app creates the directory). Throws when an
 *  existing part cannot be resolved, a dangling link among them. */
function resolveExisting(path: string): string {
  const missing: string[] = []
  let existing = path
  for (;;) {
    try {
      lstatSync(existing)
      break
    } catch {
      const parent = dirname(existing)
      if (parent === existing) throw new Error(`no part of ${path} exists`)
      missing.unshift(basename(existing))
      existing = parent
    }
  }
  return join(realpathSync(existing), ...missing)
}

/** Whether `path` is `dir` or inside it; both already resolved. */
function isWithin(path: string, dir: string): boolean {
  const rel = relative(dir, path)
  return rel === '' || (rel !== '..' && !rel.startsWith(`..${sep}`) && !isAbsolute(rel))
}

/** The screenshots the operation guide shows. */
export const DOCS_SCREENSHOT_DIR = join(PROJECT_ROOT, 'docs', 'screenshots')

/** Names another screenshot directory, for a run that must not change the
 *  committed screenshots. */
export const SCREENSHOT_DIR_VARIABLE = 'PIPETTE_DOC_SCREENSHOT_DIR'

/** Where {@link screenshotDir} looks: the project and its
 *  docs/screenshots, and the system's temporary directory. */
export interface ScreenshotDirPlaces {
  projectRoot: string
  docsDir: string
  tempDir: string
}

const DEFAULT_PLACES: ScreenshotDirPlaces = {
  projectRoot: PROJECT_ROOT,
  docsDir: DOCS_SCREENSHOT_DIR,
  tempDir: tmpdir(),
}

/** The directory the screenshots go to, symbolic links resolved:
 *  docs/screenshots, or the absolute path in
 *  {@link SCREENSHOT_DIR_VARIABLE} when it is docs/screenshots or inside
 *  the temporary directory. docs/screenshots must resolve inside the
 *  project, and neither may resolve inside a real configuration directory
 *  ({@link realConfigDirs}). Anything else throws. */
export function screenshotDir(env: NodeJS.ProcessEnv = process.env, places: ScreenshotDirPlaces = DEFAULT_PLACES): string {
  const docs = resolveExisting(places.docsDir)
  if (!isWithin(docs, realpathSync(places.projectRoot))) {
    throw new Error(`${places.docsDir} resolves outside the project, to ${docs}`)
  }
  const wanted = env[SCREENSHOT_DIR_VARIABLE]
  let resolved = docs
  if (wanted !== undefined && wanted !== '') {
    if (!isAbsolute(wanted)) throw new Error(`${SCREENSHOT_DIR_VARIABLE} must be an absolute path, not ${wanted}`)
    resolved = resolveExisting(resolve(wanted))
    const temp = realpathSync(places.tempDir)
    if (resolved !== docs && (resolved === temp || !isWithin(resolved, temp))) {
      throw new Error(`${SCREENSHOT_DIR_VARIABLE} must be docs/screenshots or inside ${temp}, not ${wanted} (${resolved})`)
    }
  }
  assertOutsideRealConfig(resolved, env, 'the screenshot directory')
  return resolved
}

/** The path a screenshot named `filename` is written to in `dir` (a
 *  {@link screenshotDir} result). A symbolic link already at that name is
 *  removed first, so the write makes a new file there instead of writing
 *  through the link; any other non-file there throws. */
export function screenshotPath(dir: string, filename: string): string {
  if (filename !== basename(filename) || filename === '' || filename === '.' || filename === '..') {
    throw new Error(`a screenshot name must be a plain file name, not ${filename}`)
  }
  const path = join(dir, filename)
  let stat
  try {
    stat = lstatSync(path)
  } catch {
    return path
  }
  if (stat.isSymbolicLink()) unlinkSync(path)
  else if (!stat.isFile()) throw new Error(`${path} exists and is not a file`)
  return path
}

/** The configuration directories of the user (where the installed app
 *  keeps its userData), for the home and configuration directories of this
 *  process and of `env`. */
function realConfigDirs(env: NodeJS.ProcessEnv = process.env): string[] {
  const homes = [homedir(), env.HOME, process.env.HOME]
  const configs = [env.XDG_CONFIG_HOME, process.env.XDG_CONFIG_HOME]
  const dirs = [
    ...homes.filter((home): home is string => !!home && isAbsolute(home)).map((home) => join(home, '.config')),
    ...configs.filter((config): config is string => !!config && isAbsolute(config)),
  ]
  return [...new Set(dirs)]
}

/** Throws unless `userDataDir`, symbolic links resolved, is strictly inside
 *  `tempDir` and inside none of {@link realConfigDirs}. Returns the
 *  resolved path. */
export function assertCaptureUserData(
  userDataDir: string,
  env: NodeJS.ProcessEnv = process.env,
  tempDir: string = tmpdir(),
): string {
  const resolved = resolveExisting(resolve(userDataDir))
  assertOutsideRealConfig(resolved, env, "the capture's userData directory")
  const temp = realpathSync(tempDir)
  if (resolved === temp || !isWithin(resolved, temp)) {
    throw new Error(`the capture's userData directory ${resolved} is not inside the temporary directory ${temp}`)
  }
  return resolved
}

/** Throws when `resolved` (symbolic links resolved) is inside one of
 *  {@link realConfigDirs}. */
function assertOutsideRealConfig(resolved: string, env: NodeJS.ProcessEnv, what: string): void {
  for (const dir of realConfigDirs(env)) {
    let real = resolve(dir)
    try {
      real = resolveExisting(real)
    } catch {
      // A part of it cannot be resolved (a dangling link): compared as written.
    }
    if (isWithin(resolved, real)) {
      throw new Error(`${what} ${resolved} is inside the real configuration directory ${real}`)
    }
  }
}
