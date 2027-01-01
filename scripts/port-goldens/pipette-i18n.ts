// SPDX-License-Identifier: GPL-2.0-or-later
// Records the goldens of the pipette-i18n crate from the app's i18next
// instance. Run from the repository root:
//   npx tsx --tsconfig tsconfig.renderer.json scripts/port-goldens/pipette-i18n.ts

import { readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { createElement, isValidElement, type ReactElement, type ReactNode } from 'react'
import { TransWithoutContext } from 'react-i18next'
import i18n from '../../src/renderer/i18n/index'
import { packResourceBundleId, syncBundlesWithStore } from '../../src/renderer/i18n/dynamic-bundles'
import english from '../../src-tauri/crates/pipette-ui/locales/english.json'
import {
  buildSubsetFromKeys,
  computeCoverage,
  flattenTranslations,
} from '../../src/shared/i18n/coverage'

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
const OUT = join(ROOT, 'src-tauri/crates/pipette-i18n/tests/fixtures/i18next.json')

type Json = string | number | boolean | null | Json[] | { [key: string]: Json }
type Args = Record<string, string | number | undefined>

// ---------- Packs ----------

/** A pack of the shapes the sample packs do not have. */
const ODD_PACK: Json = {
  name: 'Odd',
  version: '0.1.0',
  common: {
    save: { deep: 'not a string' },
    cancel: '',
    close: null,
    delete: 7,
    confirm: true,
    importSummary: 'plain {{count}}/{{success}}',
    importBatchFailed_zero: 'zero {{count}}',
    importBatchHubSyncFailed_one: 'pack one {{count}}',
    findOnHubHint: 'a <hub>b</hub> c <hub></hub> 1 < 2',
  },
  keycodeTooltip: { layer: 'a string where English has an object' },
  editor: { typingTest: { consent: { collectedItems: ['only {{n}}', ''], notCollectedItems: ['1', '2', '3', '4', '5', '6', '7', '8', '9 $t(x.hello)'] } } },
  constructor: { top: 'dropped' },
  x: {
    constructor: 'kept below the top',
    hello: 'hello',
    greet: 'hi {{name}}',
    unescaped: '{{- name}} / {{ name }} / {{name}}',
    formats: '{{count, number}} {{name, uppercase}} {{name, list}} {{missing, number}} {{name,}}',
    twice: '{{x}}{{x}} {{}} {{ }} {{a.b}} {{{name}}} {{name}}}} {{na\nme}} {{name',
    ref: '[$t(x.hello)] [$t(common.ok)] [$t(x.greet)]',
    refMissing: '[$t(x.nope)] [$t(x)] [$t(x.list)] [$t(x.number)]',
    number: 12.5,
    list: ['a', 'b'],
    echo: ['{{n}}', 'b'],
    self: 'me $t(x.self)',
    pingA: 'A $t(x.pingB)',
    pingB: 'B $t(x.pingA)',
    refOpen: '$t() $t( $t(x.hello) $t(x.hello',
    refColon: '$t(translation:x.hello) $t(other:x.hello) $t(common:{{name}})',
    refCount: '{{count}} $t(analyze.unit.keys) $t(x.unit)',
    unit: 'unit',
    unit_one: 'unit_one',
    unit_other: 'unit_other',
    unit_zero: 'unit_zero',
    hubs: '<hub>x</hub> y <hub></hub> z <hub>{{name}}</hub> <hub>w</hub>',
    markup2: 'no tags {{name}}',
    markupEmpty: '',
  },
}

// Messages of random pieces, from a fixed seed.
let seed = 0x1897
const pick = <T>(list: readonly T[]): T => {
  seed = (Math.imul(seed, 1103515245) + 12345) >>> 0
  return list[(seed >>> 16) % list.length]
}
const word = (pieces: readonly string[], most: number): string =>
  Array.from({ length: 1 + pick([...Array(most).keys()]) }, () => pick(pieces)).join('')

// A reference is a whole piece, and names a key whose message holds no
// reference back.
const MESSAGE_PIECES = [
  '{{', '{{', '}}', '}}', '{', '}', '{{-', '-', ' ', ' ', 'name', 'count', 'n', ',', 'number', ')', '"', "'", ':',
  'x.hello', 'x.greet', 'common.ok', 'x.nope', '1', '\n', '\u3000', '.', '$', '`', 'é', 'あ', '😀',
  // Whole placeholders and references, so that many messages resolve.
  '{{name}}', '{{count}}', '{{n}}', '{{ name }}', '{{- name}}', '{{n, number}}', '$t(x.hello)', '$t(x.greet)',
  '$t(app.fileCount)', '$t(common)', '$t(x.nope)', '$t(common.ok)',
]
const randomPack = ODD_PACK as { x: Record<string, Json> }
const RANDOM_MESSAGES = 700
for (let i = 0; i < RANDOM_MESSAGES; i++) randomPack.x[`r${String(i)}`] = word(MESSAGE_PIECES, 14)

const sampleDir = join(ROOT, 'sample-packs/i18n')
const packs: { id: string; file?: string; body: Json }[] = [
  ...readdirSync(sampleDir).filter((f) => f.endsWith('.json')).sort().map((file, i) => ({
    id: `0000000${String(i)}-1111-4222-8333-444455556666`,
    file,
    body: JSON.parse(readFileSync(join(sampleDir, file), 'utf-8')) as Json,
  })),
  { id: 'aaaaaaaa-1111-4222-8333-444455556666', body: ODD_PACK },
]

// The bundles are registered by the app's own code, from a stub of the store.
Object.assign(globalThis, {
  window: {
    vialAPI: {
      i18nPackList: async () => ({ success: true, data: packs.map((p) => ({ id: p.id, enabled: true })) }),
      i18nPackGet: async (id: string) => ({ success: true, data: { pack: packs.find((p) => p.id === id)?.body } }),
    },
  },
})

// ---------- Cases ----------

interface Case {
  key: string
  args: Args
  list?: boolean
}

const cases: Case[] = []
const add = (key: string, args: Args = {}): void => { cases.push({ key, args }) }

const flat = flattenTranslations(english)
const COUNTS = [0, 1, 2, 5, 21]
const names = (text: string): string[] => [...new Set([...text.matchAll(/\{\{(.*?)\}\}/g)].map((m) => m[1].trim()))]
const pluralBases = new Set<string>()

for (const [key, value] of Object.entries(flat)) {
  add(key)
  const plural = /^(.*)_(one|other)$/.exec(key)
  if (plural) pluralBases.add(plural[1])
  const found = names(value)
  if (found.length === 0) continue
  add(key, Object.fromEntries(found.map((n) => [n, `<${n}>`])))
  add(key, { [found[0]]: 'first only' })
  add(key, Object.fromEntries(found.map((n, i) => [n, i % 2 === 0 ? undefined : i])))
  // Values that hold placeholders, references and replacement patterns.
  add(key, Object.fromEntries(found.map((n, i) => [n, `{{${found[(i + 1) % found.length]}}}`])))
  add(key, Object.fromEntries(found.map((n) => [n, '$t(common.save) {x} }} {{- y}} $& $$'])))
  if (found.includes('count') || value.includes('$t(')) {
    const others = Object.fromEntries(found.map((n) => [n, `<${n}>`]))
    for (const count of COUNTS) add(key, { ...others, count })
    add(key, { ...others, count: '1' })
  }
}

for (const key of [...pluralBases, 'app.fileCount', 'analyze.unit.keys', 'x.unit', 'x.refCount', 'common.importBatchFailed', 'common.importBatchHubSyncFailed', 'common.importSummary']) {
  add(key)
  for (const count of [...COUNTS, -1, 1.5, 1234567, 1e21, 0.1 + 0.2, Number.NaN]) {
    add(key, { count, success: 1, failure: 0 })
  }
  add(key, { count: '1' })
  add(key, { count: undefined })
}

const oddFlat = flattenTranslations(ODD_PACK)
const isRandom = (key: string): boolean => /^x\.r\d+$/.test(key)
for (let i = 0; i < RANDOM_MESSAGES; i++) {
  add(`x.r${String(i)}`)
  add(`x.r${String(i)}`, { name: pick(MESSAGE_PIECES).replace('$t(', ''), count: pick([0, 1, 2]) })
  add(`x.r${String(i)}`, { name: pick([undefined, 'N', '{{count}}', '{{name}}']), n: pick(MESSAGE_PIECES) })
}
for (const key of [...Object.keys(oddFlat).filter((k) => !isRandom(k)), 'x.constructor', 'constructor.top', 'x.number', 'x.list', 'x.list.0', 'x.list.7', 'x', 'x.nope', 'x.self', 'common.save.deep', 'common.close', 'common.delete', 'common.confirm', 'keycodeTooltip.layer', 'keycodeTooltip.layer.LT']) {
  add(key)
  add(key, { name: 'N', count: 1, x: '{{x}} {{name}}' })
  // A value that brings a reference into a referenced message leaves it
  // unresolved in the crate, so such messages take a placeholder instead.
  const nested = String(oddFlat[key]).includes('$t(')
  add(key, { name: nested ? '{{count}}' : '$t(x.hello)', count: 0 })
  add(key, { name: undefined, count: 2, x: nested ? '{{name}}' : '$t(x.hello)' })
}

for (const key of ['', 'nope', 'nope.nope', 'common', 'common.', '.', 'a..b', 'common.save.extra', 'Something failed.', 'Failed: reason', 'a:b:c', 'translation:common.ok', 'other:common.ok', ':common.ok', 'common.ok:', 'key {{name}} $t(common.ok)', '$t(common.ok): x', 'name', 'version', 'editor.typingTest.consent.collectedItems.0', 'editor.typingTest.consent.collectedItems.9']) {
  add(key, { name: 'N' })
}

for (const key of ['nope.key', 'common.ok', 'common.cancel', 'x.nope']) {
  for (const defaultValue of ['', 'Default {{name}} $t(common.ok)', undefined]) {
    add(key, { defaultValue, name: 'N' })
    add(key, { defaultValue, name: 'N', count: 1 })
    add(key, { defaultValue, count: 0 })
  }
}

const listKeys = ['editor.typingTest.consent.collectedItems', 'editor.typingTest.consent.notCollectedItems', 'x.list', 'common.ok', 'common', 'nope.list']
for (const key of listKeys) {
  cases.push({ key, args: { n: 'N' }, list: true })
}
// An item whose message is its own key is written as the list holds it.
cases.push({ key: 'x.echo', args: { n: 'x.echo.0' }, list: true })

// ---------- Recording ----------

type Span = { t: string } | { tag: string; children: Span[] }

function spans(node: ReactNode): Span[] {
  if (node === null || node === undefined) return []
  if (Array.isArray(node)) return node.flatMap(spans)
  if (isValidElement(node)) {
    const element = node as ReactElement<{ children?: ReactNode }>
    const tag = element.type === 'x-hub' ? 'hub' : String(element.type)
    return [{ tag, children: spans(element.props.children) }]
  }
  return [{ t: String(node) }]
}

function run(c: Case): Json {
  const t = i18n.t.bind(i18n) as (key: string, options: object) => unknown
  if (c.list) {
    const result = t(c.key, { ...c.args, returnObjects: true })
    return Array.isArray(result) ? result.map(String) : null
  }
  return String(t(c.key, { ...c.args }))
}

const RICH_KEYS = ['common.findOnHubHint', 'common.ok', 'nope.rich', 'x.hubs', 'x.markup2', 'x.markupEmpty', 'x.number']
const richArgs: Args[] = [{}, { name: 'N', count: 2 }]
const richCases = RICH_KEYS.flatMap((key) => richArgs.map((args) => ({ key, args })))

function rich(key: string, args: Args): Span[] {
  // Typed loosely: the key is not a literal.
  const trans = TransWithoutContext as unknown as (props: object) => ReactNode
  return spans(trans({ i18nKey: key, i18n, values: args, components: { hub: createElement('x-hub') } }))
}

function encode(args: Args): Json {
  return Object.entries(args).map(([name, value]) => {
    if (value === undefined) return [name, 'u', '']
    return [name, typeof value === 'number' ? 'n' : 's', String(value)]
  })
}

// ---------- Coverage ----------

const deep = (levels: number): Json => (levels === 0 ? 'leaf' : { k: deep(levels - 1) })
const BASE: Json = { version: '0.1.0', name: 'English', a: { b: 'B', c: 'C' }, d: 'D', version_: 'kept', nested: { name: 'kept', version: 'kept' } }
/** A baseline with more keys than the default sample holds. */
const MANY: Json = {
  name: 'English',
  version: '0.1.0',
  many: Object.fromEntries(Array.from({ length: 250 }, (_, i) => [`k${String(i)}`, `v${String(i)}`])),
}
const coveragePairs: { pack: Json; base: Json; limit?: number }[] = [
  { pack: { name: 'JA', a: { b: 'x', c: 'y' }, d: 'z' }, base: BASE },
  { pack: { name: 'JA', a: { b: 'x' } }, base: BASE },
  { pack: { a: { b: 'x', c: 'y' }, d: 'z', extra: 'X', toString: 'T', valueOf: { x: 'y' }, zz: ['l', 1, 'm'] }, base: BASE },
  { pack: {}, base: {} },
  { pack: null, base: BASE },
  { pack: [], base: 'text' },
  { pack: { a: 'flat', d: 1, e: null, f: true, g: [] }, base: BASE },
  { pack: JSON.parse('{"__proto__":{"x":"y"},"a":{"constructor":"c","prototype":"p","b":"B"}}') as Json, base: BASE },
  { pack: { deep: deep(20) }, base: { deep: deep(20), other: deep(15), more: deep(16) } },
  { pack: { 'a.b': 'dotted', 'b': '1', '10': 'n', '2': 'n' }, base: BASE, limit: 2 },
  { pack: { '\uffff': 'x', '\u{10000}': 'x' }, base: { '\u{10000}z': 'x', '\uffffz': 'x' } },
  { pack: { a: 'x' }, base: BASE, limit: 0 },
  { pack: MANY, base: MANY },
  { pack: {}, base: MANY },
  { pack: {}, base: MANY, limit: Number.POSITIVE_INFINITY },
  { pack: MANY, base: {}, limit: Number.POSITIVE_INFINITY },
]

const subsetCases: { base: Json; keys: string[] }[] = [
  { base: BASE, keys: ['d', 'a.c', 'a.b', 'name', 'version', 'nested.name', 'a.nope', 'nope', 'a.b.c', ''] },
  { base: BASE, keys: ['a', 'a.b'] },
  { base: BASE, keys: ['__proto__.x', 'a.constructor', 'a'] },
  { base: { list: ['1'], o: { n: null, f: 0 } }, keys: ['list', 'list.0', 'o.n', 'o.f', 'o.n.x'] },
  { base: null, keys: ['a'] },
  { base: MANY, keys: Array.from({ length: 30 }, (_, i) => `many.k${String(i * 9)}`) },
]

async function main(): Promise<void> {
  await syncBundlesWithStore()
  const languages = ['builtin:en', ...packs.map((p) => packResourceBundleId(p.id))]
  const results: Json[] = []
  const richResults: Json[] = []
  let englishOutputs: Json[] = []
  for (const language of languages) {
    await i18n.changeLanguage(language)
    const outputs = cases.map(run)
    // A pack's output that is the English one is written as `true`.
    if (language === 'builtin:en') englishOutputs = outputs
    results.push(language === 'builtin:en'
      ? outputs
      : outputs.map((out, i) => (JSON.stringify(out) === JSON.stringify(englishOutputs[i]) ? true : out)))
    richResults.push(richCases.map((c) => rich(c.key, c.args) as unknown as Json))
  }

  const fixture = {
    packs: packs.map((p) => (p.file ? { id: p.id, file: p.file } : { id: p.id, body: p.body })),
    cases: cases.map((c) => ({ key: c.key, args: encode(c.args), ...(c.list ? { list: true } : {}) })),
    results,
    rich: {
      cases: richCases.map((c) => ({ key: c.key, args: encode(c.args) })),
      results: richResults,
    },
    // A limit of `null` lists every key.
    coverage: coveragePairs.map((c) => ({
      pack: c.pack,
      base: c.base,
      limit: c.limit ?? 200,
      result: computeCoverage(c.pack, c.base, { sampleLimit: c.limit }) as unknown as Json,
    })),
    subsets: subsetCases.map((c) => ({
      base: c.base,
      keys: c.keys,
      result: JSON.stringify(buildSubsetFromKeys(c.base, c.keys)),
    })),
    flatten: flattenTranslations(ODD_PACK),
  }
  writeFileSync(OUT, `${JSON.stringify(fixture)}\n`)
  console.log('languages', languages.length, 'cases', cases.length, 'rich', richCases.length)
}

void main()
