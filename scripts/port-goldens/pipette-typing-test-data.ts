// SPDX-License-Identifier: GPL-2.0-or-later
// Generates the romaji spelling tables of
// src-tauri/crates/pipette-typing-test (src/romaji/tables.rs) from
// src/renderer/typing-test/romaji-tables.ts.
//
//   npx tsx scripts/port-goldens/pipette-typing-test-data.ts

import { writeFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import {
  BASE_STYLES, KANA_TABLE, PUNCTUATION_TABLE, SPELLING_STYLES, type RomajiStyle,
} from '../../src/renderer/typing-test/romaji-tables'

const OUT = resolve(
  dirname(fileURLToPath(import.meta.url)),
  '../../src-tauri/crates/pipette-typing-test/src/romaji/tables.rs',
)

const VARIANT: Record<RomajiStyle, string> = {
  hepburn: 'Hepburn', kunrei: 'Kunrei', c: 'C', q: 'Q', digraph: 'Digraph',
  xSmall: 'XSmall', lSmall: 'LSmall', w: 'W', v: 'V', f: 'F', ye: 'Ye', xn: 'Xn', nApos: 'NApos',
}

const byCodePoint = (a: string, b: string): number => Buffer.from(a).compare(Buffer.from(b))
const str = (s: string): string => JSON.stringify(s)
const list = (items: readonly string[]): string => `&[${items.map(str).join(', ')}]`

const spellings = (table: Readonly<Record<string, readonly string[]>>): string =>
  Object.keys(table).sort(byCodePoint).map((k) => `    (${str(k)}, ${list(table[k])}),`).join('\n')

const styles = Object.entries(SPELLING_STYLES)
  .map(([key, style]) => {
    const [scope, pattern] = key.split('|')
    return { scope, pattern, style }
  })
  .sort((a, b) => byCodePoint(a.scope, b.scope) || byCodePoint(a.pattern, b.pattern))
  .map((e) => `    (${str(e.scope)}, ${str(e.pattern)}, RomajiStyle::${VARIANT[e.style]}),`)
  .join('\n')

writeFileSync(OUT, `// SPDX-License-Identifier: GPL-2.0-or-later
//! Generated from src/renderer/typing-test/romaji-tables.ts by
//! scripts/port-goldens/pipette-typing-test-data.ts. The kana spellings
//! follow the romaji table of mozc.

use crate::config::RomajiStyle;

/// The two base styles, one of which is always on.
pub const BASE_STYLES: [RomajiStyle; ${BASE_STYLES.length}] = [${BASE_STYLES.map((s) => `RomajiStyle::${VARIANT[s]}`).join(', ')}];

/// Each kana segment and its spellings, the canonical one first; sorted by
/// segment.
#[rustfmt::skip]
pub const KANA_TABLE: &[(&str, &[&str])] = &[
${spellings(KANA_TABLE)}
];

/// The punctuation of kana text and its spelling.
#[rustfmt::skip]
pub const PUNCTUATION_TABLE: &[(&str, &[&str])] = &[
${spellings(PUNCTUATION_TABLE)}
];

/// The style family of a spelling, as (segment, spelling, style); sorted.
#[rustfmt::skip]
pub const SPELLING_STYLES: &[(&str, &str, RomajiStyle)] = &[
${styles}
];
`)
