// SPDX-License-Identifier: GPL-2.0-or-later
// Writes what pipette-password-strength bundles of zxcvbn-ts (its word lists
// and keyboard graphs) and records how the shipped app rates sync passwords
// (checkPasswordStrength of src/tauri-shim/api/sync-password.ts) for made-up
// ones, which the Rust port must rate the same. The samples come from a fixed
// seed. Run from the repository root:
//   npx tsx scripts/port-goldens/pipette-password-strength.ts

import { writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { deflateSync } from 'node:zlib'
import * as common from '@zxcvbn-ts/language-common'
import * as en from '@zxcvbn-ts/language-en'
import { ZxcvbnFactory } from '@zxcvbn-ts/core'
import { syncPasswordApi } from '../../src/tauri-shim/api/sync-password'

const SCRIPT = fileURLToPath(import.meta.url)
const ROOT = resolve(SCRIPT, '../../..')
const CRATE = join(ROOT, 'src-tauri/crates/pipette-password-strength')

/** The dictionaries in the order the checker reads them, which decides which
 *  of two equal readings of a password wins. */
const dictionaries: Record<string, (string | number)[]> = { ...common.dictionary, ...en.dictionary }
const graphs = common.adjacencyGraphs as Record<string, Record<string, (string | null)[]>>

/** Each list as a line `\t<name>` and then a word a line. */
function writeData(): void {
  const lines: string[] = []
  for (const [name, words] of Object.entries(dictionaries)) {
    lines.push(`\t${name}`)
    for (const word of words) {
      const text = String(word)
      if (/[\t\n\r]/.test(text)) throw new Error(`a word of ${name} cannot be written on a line`)
      lines.push(text)
    }
  }
  writeFileSync(join(CRATE, 'data/dictionaries.zz'), deflateSync(lines.join('\n'), { level: 9 }))
  writeFileSync(join(CRATE, 'data/adjacency-graphs.json'), `${JSON.stringify(graphs)}\n`)
}

// ---------- The samples ----------

/** The same made-up passwords on every run. */
let seed = 20260101
function random(bound: number): number {
  seed = (seed * 48271) % 2147483647
  return seed % bound
}
const pick = <T>(list: T[]): T => list[random(list.length)]

function chars(alphabet: string, length: number): string {
  const pool = [...alphabet]
  return Array.from({ length }, () => pick(pool)).join('')
}

const LOWER = 'abcdefghijklmnopqrstuvwxyz'
const UPPER = LOWER.toUpperCase()
const DIGITS = '0123456789'
const SYMBOLS = '!@#$%^&*()-_=+[]{};:,.<>/?|\\~\'"` '
const ALL = LOWER + UPPER + DIGITS + SYMBOLS
const HIRAGANA = 'あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわをん'
const OTHER = 'ÀÉÎÕÜßàéîõüÿ×÷¿µİΣσςЖжДд漢字パス🔑🐱１２Ａｂ　'

const LISTS = Object.values(dictionaries).map((words) => words.map(String))
const word = (): string => pick(pick(LISTS.filter((list) => list.length > 100)))
const anyWord = (): string => pick(pick(LISTS))
const diceware = LISTS[0]
const sequenceWords = LISTS.filter((list) => list.length < 100)

const capital = (text: string): string => text.charAt(0).toUpperCase() + text.slice(1)
const reversed = (text: string): string => [...text].reverse().join('')

const SUBSTITUTES: Record<string, string[]> = {
  a: ['4', '@'], b: ['8'], c: ['(', '{', '[', '<'], d: ['6', '|)'], e: ['3'], f: ['#'], g: ['6', '9', '&'],
  h: ['#', '|-|'], i: ['1', '!', '|'], k: ['<', '|<'], l: ['!', '1', '|', '7'], m: ['^^', 'nn', '2n'],
  n: ['//'], o: ['0', '()'], q: ['9'], u: ['|_|'], s: ['$', '5'], t: ['+', '7'], v: ['<', '>', '/'],
  w: ['^/', 'uu', 'vv', '2u', '2v'], x: ['%', '><'], z: ['2'],
}

function substituted(text: string, all: boolean): string {
  return [...text].map((c) => (SUBSTITUTES[c] && (all || random(2) === 0) ? pick(SUBSTITUTES[c]) : c)).join('')
}

/** A walk over the keys of a keyboard, shifted now and then. */
function walk(): string {
  const graph = pick(Object.values(graphs))
  let key = pick(Object.keys(graph))
  let out = key
  const length = 3 + random(12)
  let direction = random(8)
  while (out.length < length) {
    if (random(3) === 0) direction = random(8)
    const neighbors = graph[key] ?? []
    const next = neighbors[direction % Math.max(neighbors.length, 1)]
    if (!next) {
      direction += 1
      if (neighbors.every((n) => !n)) break
      continue
    }
    const shifted = next.length > 1 && random(6) === 0
    out += next.charAt(shifted ? 1 : 0)
    key = next.charAt(0)
  }
  return out
}

function date(): string {
  const day = 1 + random(31)
  const month = 1 + random(12)
  const year = 1900 + random(140)
  const two = (n: number): string => String(n).padStart(2, '0')
  const separator = pick(['', '', '-', '/', '.', '_', ' ', '\\'])
  return pick([
    [two(day), two(month), String(year)],
    [String(year), two(month), two(day)],
    [String(month), String(day), two(year % 100)],
    [two(month), two(day), two(year % 100)],
  ]).join(separator)
}

function phrase(words: () => string, count: number): string {
  const separator = pick([' ', ' ', '-', '_', '.', '', ',', '|', ':'])
  const list = Array.from({ length: count }, words)
  return (random(4) === 0 ? list.map(capital) : list).join(separator)
}

const GENERATORS: [number, () => string][] = [
  [200, () => word()],
  [200, () => `${word()}${random(1000)}`],
  [200, () => `${capital(word())}${pick(['', '!', '#', '.'])}${1950 + random(90)}${pick(['', '!', '?'])}`],
  [200, () => substituted(word(), random(2) === 0)],
  [100, () => `${capital(substituted(word(), false))}${random(100)}`],
  [100, () => reversed(word())],
  [60, () => `${reversed(word())}${word()}`],
  [200, () => phrase(word, 2)],
  [200, () => phrase(() => pick(diceware), 3)],
  [200, () => phrase(() => pick(diceware), 4)],
  [100, () => phrase(() => pick(diceware), 5)],
  [100, () => phrase(anyWord, 3)],
  [100, () => phrase(() => pick(pick(sequenceWords)), 2 + random(3))],
  [150, () => chars(ALL, 6 + random(9))],
  [150, () => chars(ALL, 15 + random(20))],
  [150, () => chars(LOWER, 4 + random(18))],
  [150, () => chars(LOWER + UPPER + DIGITS, 5 + random(14))],
  [80, () => chars(DIGITS, 3 + random(18))],
  [80, () => chars(SYMBOLS, 4 + random(14))],
  [200, () => walk()],
  [80, () => `${walk()}${walk()}`],
  [120, () => date()],
  [100, () => `${word()}${date()}`],
  [80, () => chars(pick([LOWER, DIGITS, ALL]), 1 + random(4)).repeat(2 + random(5))],
  [80, () => `${chars(LOWER, 2 + random(4)).repeat(2)}${word()}`],
  [80, () => {
    const start = 32 + random(80)
    const step = pick([1, 1, 2, -1, -2, 3, 5])
    return Array.from({ length: 3 + random(10) }, (_, i) => String.fromCharCode(Math.max(32, start + i * step))).join('')
  }],
  [100, () => chars(HIRAGANA, 2 + random(12))],
  [100, () => chars(OTHER + ALL, 2 + random(14))],
  [120, () => [word(), chars(SYMBOLS, 1), word(), chars(DIGITS, random(3))].join('')],
  [30, () => `${phrase(word, 2 + random(3))}${chars(ALL, random(30))}`.repeat(2 + random(4))],
  [6, () => chars(ALL, 90 + random(30))],
  [3, () => chars(ALL, 250 + random(20))],
  [3, () => phrase(() => pick(diceware), 40)],
]

async function main(): Promise<void> {
  writeData()

  const checker = new ZxcvbnFactory({ translations: en.translations, graphs, dictionary: dictionaries })
  const samples: string[] = []
  for (const [count, make] of GENERATORS) {
    for (let i = 0; i < count; i++) {
      // A line holds a password, so none of theirs is kept.
      const sample = make().replace(/[\n\r\t]/g, ' ')
      if (sample !== '') samples.push(sample)
    }
  }
  const lines: string[] = []
  const counts = [0, 0, 0, 0, 0]
  for (const password of samples) {
    const { score } = await syncPasswordApi.syncValidatePassword(password)
    const { guesses } = checker.check(password)
    counts[score] += 1
    // A lone half of a surrogate pair cannot be written as text.
    if (password.isWellFormed()) lines.push(`${score}\t${guesses.toPrecision(10)}\t${password}`)
  }
  const year = new Date().getFullYear()
  writeFileSync(join(CRATE, 'tests/fixtures/ratings.tsv'), `${year}\n${lines.join('\n')}\n`)

  // A few with their feedback, chosen by hand for the kinds of reading.
  const cases = []
  for (const password of CHOSEN) {
    const { score, feedback } = await syncPasswordApi.syncValidatePassword(password)
    cases.push({ password, score, feedback })
  }
  writeFileSync(join(CRATE, 'tests/fixtures/feedback.json'), `[\n${cases.map((c) => JSON.stringify(c)).join(',\n')}\n]\n`)
  console.log(`${lines.length} samples, by score ${counts.join(' ')}; ${cases.length} with feedback`)
}

/** Passwords whose feedback is recorded. */
const CHOSEN = [
  '', ' ', 'a', 'z9', '1234', '123456', '987654321', 'password', 'Password', 'PASSWORD', 'password1', 'passw0rd',
  'P@ssw0rd1!', 'drowssap', 'letmein', 'monkey', 'dragon', 'sunshine', 'qwerty', 'qwertyuiop', '1qaz2wsx',
  'zxcvbnm', 'qweasdzxc', '7894561230', 'edcrfvtgb', 'qsefthuko', 'aaaaaaaa', 'abababababab', 'abcabcabcabc',
  'abcdefgh', 'zyxwvuts', '13579135', '1987', '2024', '19870523', '23/05/1987', '2001-09-17', 'summer2025',
  'Winter2026!', 'july1999', 'michael', 'jennifer1', 'smith123', 'T0m@t0', 'tr0ub4dor&3', 'Tr0ub4dour&3',
  'correcthorsebatterystaple', 'correct horse battery staple', 'H0rs3Sh03!', 'elephant', 'Elephant42',
  'bl4ckb1rd', 'keyboard', 'pipette', 'onetwothree', 'monday-tuesday-wednesday', 'threetwoone', 'redBlueGreen',
  'パスワード', 'あいうえお', '吾輩は猫である名前はまだ無い', 'sakurasaku', 'arigatou', 'ＡＢＣｄｅｆ１２３', 'пароль',
  'contraseña', 'Straße2024', '🔑🔒🔑🔒', '🐱🐶🦊🐻🐼🐨', '        ', 'a b c d e f', 'k.3.j.9.x', 'dr|ow|ss|ap',
  'Factsheet2026!', 'Absently2026!', 'Rtyu45672026!', 'South-west2026!', 'eight-year-old', 'constructor',
  'x7#Kp2!vQ9@mL4', 'mZ8$wN3^hT6&rB1*', 'a'.repeat(100), 'password'.repeat(40), 'qwerty'.repeat(60),
  `${'a'.repeat(100)}Kz8#pQ2!vM5$xL9@nR4^tW7&`, '@4$5!1|7+0'.repeat(10),
]

await main()
