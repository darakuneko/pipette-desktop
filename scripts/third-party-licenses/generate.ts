// SPDX-License-Identifier: GPL-2.0-or-later
// The text of THIRD-PARTY-LICENSES.txt from the crates in the programs and
// the other software, fonts and data in the packages. The same input gives
// the same bytes on every system: everything is ordered by code points, and
// the texts are written with LF line ends.

import { join } from 'node:path'

export interface Crate {
  name: string
  version: string
  /** The SPDX expression of the manifest. */
  license: string | null
  /** The manifest's `license-file`, relative to `dir`. */
  licenseFile: string | null
  repository: string | null
  authors: string[]
  /** The folder of the crate's source. */
  dir: string
  /** A copy kept in this repository with changes of its own. */
  modified: boolean
}

/** Software, fonts or data in the packages that is no crate. */
export interface Component {
  name: string
  license: string
  source: string
  /** The released packages that carry it. */
  packages: string
  /** The notices and licence texts, relative to the repository root. */
  files: string[]
}

export interface Tables {
  /**
   * The crates that ship no licence file, by name: the licence of their
   * expression whose standard text stands for them.
   */
  withoutLicenseFile: Record<string, { use: string }>
  /** Folders of a crate's source whose code is in no released program. */
  skippedDirs: Record<string, string[]>
  /** The standard text of each licence, relative to the repository root. */
  standardTexts: Record<string, string>
}

export interface Files {
  /** Every file under `dir`, as paths relative to it with `/`. */
  list(dir: string): string[]
  read(path: string): string
}

export interface Input {
  crates: Crate[]
  components: Component[]
  tables: Tables
  files: Files
  /** The repository root. */
  root: string
}

/** Orders by code points, the same on every system. */
function compare(a: string, b: string): number {
  if (a < b) return -1
  return a > b ? 1 : 0
}

export function crateKey(crate: { name: string; version: string }): string {
  return `${crate.name}@${crate.version}`
}

/** The crates `cargo tree --prefix none -f {p}` prints, as `name@version`. */
export function parseTree(output: string): Set<string> {
  const crates = new Set<string>()
  for (const line of output.split(/\r?\n/)) {
    if (line === '') continue
    const match = /^([A-Za-z0-9_-]+) v(\d[^ ]*)/.exec(line)
    if (match === null) throw new Error(`cargo tree printed a line that names no crate: ${line}`)
    crates.add(crateKey({ name: match[1], version: match[2] }))
  }
  return crates
}

const LICENSE_NAME = /(^|[-_.])(licen[cs]e|copying|copyright|notice|unlicense|patents|ofl)([-_.]|$)/i
/** Folders of tests, examples and benchmarks, none of which is built. */
const UNBUILT_DIR = /^(target|test|testdata|test_fonts|examples|benches|.*tests)$/i
const NOT_A_TEXT = /\.(rs|py|c|h|sh|js|json|toml|yml|svg|png|jpg|spdx)$/i

/** Whether the file at `path` of a crate holds a licence or a notice. */
export function isLicenseFile(path: string): boolean {
  const parts = path.split('/')
  const name = parts.pop() ?? ''
  if (parts.some((part) => UNBUILT_DIR.test(part)) || NOT_A_TEXT.test(name)) return false
  return LICENSE_NAME.test(name) || parts.some((part) => /^licen[cs]es$/i.test(part))
}

/** Whether `path` grants a licence to the whole crate: a NOTICE, a
 *  COPYRIGHT line or the licence of code it bundles does not. */
function isOwnLicense(path: string): boolean {
  const parts = path.split('/')
  if (parts.length === 1) return /(licen[cs]e|copying|unlicense|ofl)/i.test(parts[0])
  return parts.length === 2 && /^licen[cs]es$/i.test(parts[0])
}

export function spdxIds(expression: string): string[] {
  return expression.split(/[\s()/]+/).filter((id) => id !== '' && !/^(OR|AND|WITH)$/.test(id))
}

/** `text` with LF line ends and without a byte order mark, trailing blanks
 *  and surrounding empty lines. */
export function normalizeText(text: string): string {
  return text
    .replace(/^﻿/, '')
    .replace(/\r\n?/g, '\n')
    .replace(/[ \t]+$/gm, '')
    .replace(/^\n+/, '')
    .replace(/\n+$/, '')
}

interface Text {
  number: number
  body: string
  users: string[]
}

/** The texts of the file, each printed once. Texts that differ only in
 *  their blanks are one. */
class Texts {
  private readonly byWords = new Map<string, Text>()

  add(body: string, user: string): number {
    const words = body.replace(/\s+/g, ' ').trim()
    let text = this.byWords.get(words)
    if (text === undefined) {
      text = { number: this.byWords.size + 1, body, users: [] }
      this.byWords.set(words, text)
    }
    text.users.push(user)
    return text.number
  }

  all(): Text[] {
    return [...this.byWords.values()]
  }
}

interface Entry {
  title: string
  fields: [string, string][]
  texts: string[]
}

function crateEntry(crate: Crate, input: Input, texts: Texts): Entry {
  const title = `${crate.name} ${crate.version}`
  const skipped = input.tables.skippedDirs[crate.name] ?? []
  const found = input.files
    .list(crate.dir)
    .filter((path) => isLicenseFile(path) && !skipped.some((dir) => path.startsWith(`${dir}/`)))
  if (crate.licenseFile !== null && !found.includes(crate.licenseFile)) found.push(crate.licenseFile)
  found.sort(compare)

  const read = (path: string, user: string): number => texts.add(normalizeText(input.files.read(path)), user)
  const refs = found.map((path) => `[${read(join(crate.dir, path), `${title} (${path})`)}] ${path}`)
  const fields: [string, string][] = [
    ['Licence', crate.license ?? `see ${crate.licenseFile}`],
    ['Source', crate.repository ?? `https://crates.io/crates/${crate.name}/${crate.version}`],
  ]

  if (crate.licenseFile === null && !found.some(isOwnLicense)) {
    const entry = input.tables.withoutLicenseFile[crate.name]
    const problem = (why: string): Error =>
      new Error(`${title} (${crate.license ?? 'no licence expression'}, ${crate.dir}) has no licence file, ${why}`)
    if (entry === undefined) throw problem('and tables.ts does not list it: add it to withoutLicenseFile')
    const expression = crate.license ?? ''
    if (!spdxIds(expression).includes(entry.use) || /\sAND\s/.test(expression)) {
      throw problem(`and the standard ${entry.use} text does not cover its expression`)
    }
    const standard = input.tables.standardTexts[entry.use]
    if (standard === undefined) throw problem(`and tables.ts has no standard ${entry.use} text`)
    const number = read(join(input.root, standard), `${title} (standard ${entry.use} text)`)
    refs.push(`[${number}] standard ${entry.use} text (the crate ships no licence file)`)
    fields.push(['Authors', crate.authors.join(', ') || 'the crate names no copyright holder'])
  }

  return { title: crate.modified ? `${title} (modified)` : title, fields, texts: refs }
}

function componentEntry(component: Component, input: Input, texts: Texts): Entry {
  const refs = component.files.map((path) => {
    const name = path.slice(path.lastIndexOf('/') + 1)
    const body = normalizeText(input.files.read(join(input.root, path)))
    return `[${texts.add(body, component.name)}] ${name}`
  })
  return {
    title: component.name,
    fields: [
      ['Licence', component.license],
      ['Source', component.source],
      ['In', component.packages],
    ],
    texts: refs,
  }
}

const RULE = '='.repeat(78)
const THIN_RULE = '-'.repeat(78)

function renderEntry(entry: Entry): string {
  const fields = entry.fields.map(([name, value]) => `  ${`${name}:`.padEnd(11)}${value}`)
  return [entry.title, ...fields, ...entry.texts.map((text) => `  Text:      ${text}`)].join('\n')
}

export function generate(input: Input): string {
  const texts = new Texts()
  const crates = [...input.crates]
    .sort((a, b) => compare(a.name, b.name) || compare(a.version, b.version))
    .map((crate) => crateEntry(crate, input, texts))
  const components = input.components.map((component) => componentEntry(component, input, texts))

  const section = (title: string): string => `${RULE}\n${title}\n${RULE}`
  const blocks = [
    'THIRD-PARTY SOFTWARE IN PIPETTE',
    'Pipette is free software under the GNU General Public License: see the file\n' +
      'LICENSE that comes with it. Its released packages also hold the software,\n' +
      'fonts and data of others that this file lists, with their copyright notices\n' +
      'and licence texts. One list covers the packages of all systems, so a part\n' +
      'of it may be of another system than yours.\n\n' +
      'A number such as [1] refers to a text in part 3.',
    section(`1. Rust crates (${crates.length})`),
    ...crates.map(renderEntry),
    section(`2. Other software, fonts and data (${components.length})`),
    ...components.map(renderEntry),
    section(`3. Notices and licence texts (${texts.all().length})`),
    ...texts.all().map((text) => {
      const users = text.users.map((user) => `  ${user}`).join('\n')
      return `${THIN_RULE}\n[${text.number}] Used by:\n${users}\n${THIN_RULE}\n\n${text.body}`
    }),
  ]
  return `${blocks.join('\n\n')}\n`
}
