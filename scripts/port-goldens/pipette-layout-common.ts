// SPDX-License-Identifier: GPL-2.0-or-later
// Shared helpers of the pipette-layout golden recorder.

import { writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { createElement, type ReactElement } from 'react'
import * as React from 'react'
import { renderToStaticMarkup } from 'react-dom/server'

// The renderer's .tsx files are compiled for the classic JSX runtime here.
Object.assign(globalThis, { React })

export const ROOT = resolve(fileURLToPath(import.meta.url), '../../..')
export const OUT_DIR = join(ROOT, 'src-tauri/crates/pipette-layout/tests/fixtures')

/** JSON keeps neither NaN, the infinities nor -0, so they are written as
 *  strings. */
function encodeNumber(_key: string, value: unknown): unknown {
  if (typeof value !== 'number') return value
  if (Object.is(value, -0)) return '-0'
  return Number.isFinite(value) ? value : String(value)
}

export function writeFixture(name: string, data: unknown): void {
  writeFileSync(join(OUT_DIR, name), `${JSON.stringify(data, encodeNumber)}\n`)
}

/** A small deterministic generator, so a re-run records the same inputs. */
export function random(seed: number): () => number {
  let state = seed >>> 0
  return () => {
    state = (state + 0x6d2b79f5) >>> 0
    let t = state
    t = Math.imul(t ^ (t >>> 15), t | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

export interface Element {
  tag: string
  attrs: Record<string, string>
  children: Element[]
  text: string
}

function unescapeText(s: string): string {
  return s
    .replaceAll('&lt;', '<')
    .replaceAll('&gt;', '>')
    .replaceAll('&quot;', '"')
    .replaceAll('&#x27;', "'")
    .replaceAll('&amp;', '&')
}

/** Renders a component to its static markup and reads it back as a tree. */
export function render(element: ReactElement): Element {
  const markup = renderToStaticMarkup(element)
  const root: Element = { tag: '', attrs: {}, children: [], text: '' }
  const stack = [root]
  const token = /<\/([\w-]+)>|<([\w-]+)((?:\s+[\w:-]+="[^"]*")*)\s*(\/?)>|([^<]+)/g
  for (const match of markup.matchAll(token)) {
    const [, closing, tag, rawAttrs, selfClosing, text] = match
    const top = stack[stack.length - 1]
    if (closing) {
      stack.pop()
    } else if (tag) {
      const attrs: Record<string, string> = {}
      for (const a of rawAttrs.matchAll(/([\w:-]+)="([^"]*)"/g)) attrs[a[1]] = unescapeText(a[2])
      const node: Element = { tag, attrs, children: [], text: '' }
      top.children.push(node)
      if (!selfClosing) stack.push(node)
    } else {
      top.text += unescapeText(text)
    }
  }
  return root.children[0]
}

export function renderInSvg(element: ReactElement): Element {
  return render(createElement('svg', null, element)).children[0]
}
