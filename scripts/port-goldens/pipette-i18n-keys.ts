// SPDX-License-Identifier: GPL-2.0-or-later
// Records the translation keys the TypeScript sources use, for the
// pipette-i18n crate. Run from the repository root:
//   npx tsx scripts/port-goldens/pipette-i18n-keys.ts

import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import ts from 'typescript'
import english from '../../src-tauri/crates/pipette-ui/locales/english.json'

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
const OUT = join(ROOT, 'src-tauri/crates/pipette-i18n/tests/fixtures/keys-used.json')
const NAMESPACES = new Set(Object.keys(english).filter((k) => k !== 'name' && k !== 'version'))

function sources(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const path = join(dir, e.name)
    if (e.isDirectory()) return e.name === '__tests__' ? [] : sources(path)
    return /\.tsx?$/.test(e.name) && !/\.(test|d)\.tsx?$/.test(e.name) ? [path] : []
  })
}

/** Keys written out whole: the first argument of `t`, `i18nKey`, and any
 *  string that starts with a namespace of english.json (lookup tables). */
const literals = new Set<string>()
/** Template keys, each substitution written as `*`. */
const templates = new Set<string>()

function looksLikeKey(text: string): boolean {
  const parts = text.split('.')
  return parts.length > 1 && NAMESPACES.has(parts[0]) && parts.every((p) => /^[\w-]+$/.test(p))
}

function templateText(node: ts.TemplateExpression): string {
  return node.head.text + node.templateSpans.map((s) => `*${s.literal.text}`).join('')
}

/** The key a first argument of `t` writes out; other expressions are not
 *  known before they run. */
function visitKey(arg: ts.Expression): void {
  if (ts.isStringLiteralLike(arg)) literals.add(arg.text)
  else if (ts.isTemplateExpression(arg)) templates.add(templateText(arg))
  else if (ts.isConditionalExpression(arg)) {
    visitKey(arg.whenTrue)
    visitKey(arg.whenFalse)
  }
}

for (const file of [...sources(join(ROOT, 'src/renderer')), ...sources(join(ROOT, 'src/shared'))]) {
  const tree = ts.createSourceFile(file, readFileSync(file, 'utf-8'), ts.ScriptTarget.Latest, true)
  const visit = (node: ts.Node): void => {
    if (ts.isCallExpression(node)) {
      const callee = node.expression.getText()
      const [first] = node.arguments
      if (first && (callee === 't' || callee === 'i18n.t' || callee === 'i18next.t')) visitKey(first)
    }
    if (ts.isJsxAttribute(node) && node.name.getText() === 'i18nKey' && node.initializer && ts.isStringLiteral(node.initializer)) {
      literals.add(node.initializer.text)
    }
    if (ts.isStringLiteralLike(node) && looksLikeKey(node.text)) literals.add(node.text)
    if (ts.isTemplateExpression(node)) {
      const text = templateText(node)
      if (NAMESPACES.has(text.split('.')[0]) && text.includes('.') && !text.includes(' ')) templates.add(text)
    }
    ts.forEachChild(node, visit)
  }
  visit(tree)
}

const sorted = (set: Set<string>): string[] => [...set].sort()
writeFileSync(OUT, `${JSON.stringify({
  literals: sorted(literals),
  templates: sorted(templates),
}, null, 1)}\n`)

const has = (key: string): boolean => {
  let node: unknown = english
  for (const part of key.split('.')) {
    if (!node || typeof node !== 'object') return false
    node = (node as Record<string, unknown>)[part]
  }
  return node !== undefined || hasPlural(key)
}
function hasPlural(key: string): boolean {
  const parts = key.split('.')
  const last = parts.pop() as string
  let node: unknown = english
  for (const part of parts) node = (node as Record<string, unknown> | undefined)?.[part]
  return !!node && typeof node === 'object' && `${last}_other` in node
}
console.log('literals', literals.size, 'templates', templates.size)
console.log('not in english.json:', sorted(literals).filter((k) => !has(k)))
