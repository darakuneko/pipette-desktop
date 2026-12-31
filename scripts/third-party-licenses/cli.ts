// SPDX-License-Identifier: GPL-2.0-or-later
// Writes THIRD-PARTY-LICENSES.txt, the list the released packages carry. It
// reads the crates' sources from Cargo's registry and reaches no network:
// run `cargo fetch --locked` in src-tauri first.
//
// Run: pnpm run licenses:third-party

import { execFileSync } from 'node:child_process'
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join, relative, resolve, sep } from 'node:path'

import { REPO_ROOT } from '../script-vitest-config'
import { type Crate, crateKey, type Files, generate, parseTree } from './generate'
import { COMPONENTS, OUTPUT, RELEASE, TABLES } from './tables'

const SRC_TAURI = join(REPO_ROOT, 'src-tauri')
const VENDOR = join(SRC_TAURI, 'vendor') + sep

interface MetadataPackage {
  name: string
  version: string
  license: string | null
  license_file: string | null
  repository: string | null
  authors: string[]
  source: string | null
  manifest_path: string
}

function cargo(args: string[]): string {
  return execFileSync('cargo', [...args, '--locked', '--offline'], {
    cwd: SRC_TAURI,
    encoding: 'utf8',
    maxBuffer: 256 * 1024 * 1024,
  })
}

/**
 * The third-party crates of the released programs. `cargo tree` picks them:
 * it leaves out build and development dependencies and proc macros, none of
 * which is in a program, and the features only development dependencies turn
 * on, which the resolve graph of `cargo metadata` counts in. `cargo
 * metadata` tells what each crate is.
 */
function releasedCrates(): Crate[] {
  const released = new Set<string>()
  const packages = new Map<string, MetadataPackage>()
  for (const target of Object.values(RELEASE.targets)) {
    for (const name of RELEASE.packages) {
      const tree = cargo(['tree', '-p', name, '--target', target, '-e', 'normal,no-proc-macro', '--prefix', 'none', '-f', '{p}'])
      for (const key of parseTree(tree)) released.add(key)
    }
    const metadata = JSON.parse(cargo(['metadata', '--format-version', '1', '--filter-platform', target])) as {
      packages: MetadataPackage[]
    }
    for (const found of metadata.packages) {
      const key = crateKey(found)
      const other = packages.get(key)
      if (other !== undefined && other.source !== found.source) throw new Error(`${key} comes from two sources`)
      packages.set(key, found)
    }
  }

  const crates: Crate[] = []
  for (const key of released) {
    const found = packages.get(key)
    if (found === undefined) throw new Error(`cargo metadata does not know ${key}`)
    const dir = dirname(found.manifest_path)
    const modified = found.source === null && dir.startsWith(VENDOR)
    // A path crate outside vendor/ is one of this workspace.
    if (found.source === null && !modified) continue
    crates.push({
      name: found.name,
      version: found.version,
      license: found.license,
      licenseFile: found.license_file,
      repository: found.repository,
      authors: found.authors,
      dir,
      modified,
    })
  }
  return crates
}

const FILES: Files = {
  list: (dir) =>
    readdirSync(dir, { recursive: true, withFileTypes: true })
      .filter((entry) => !entry.isDirectory())
      .map((entry) => relative(dir, join(entry.parentPath, entry.name)).split(sep).join('/')),
  read: (path) => {
    const bytes = readFileSync(path)
    try {
      return new TextDecoder('utf-8', { fatal: true }).decode(bytes)
    } catch {
      return bytes.toString('latin1')
    }
  },
}

const out = resolve(REPO_ROOT, OUTPUT)
const crates = releasedCrates()
const text = generate({ crates, components: COMPONENTS, tables: TABLES, files: FILES, root: REPO_ROOT })
mkdirSync(dirname(out), { recursive: true })
writeFileSync(out, text)
console.log(`[third-party-licenses] ${out}: ${crates.length} crates, ${COMPONENTS.length} others, ${Buffer.byteLength(text)} bytes`)
