// SPDX-License-Identifier: GPL-2.0-or-later
// Runs the renderer's Analyze tests and the golden scenarios with the Analyze
// functions wrapped by the recorder. Used by pipette-analyze.ts only.

import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vitest/config'
import type { Plugin } from 'vite'

const ROOT = resolve(fileURLToPath(import.meta.url), '../../..')
const RECORDER = resolve(ROOT, 'scripts/port-goldens/pipette-analyze-recorder.ts')

const ANALYZE = 'src/renderer/components/analyze'
const WRAPPED = [
  ...[
    'analyze-activity', 'analyze-activity-calendar', 'analyze-activity-format', 'analyze-bigram-classes',
    'analyze-bigram-finger', 'analyze-bigram-format', 'analyze-bigram-heatmap', 'analyze-bigram-word-position',
    'analyze-bucket', 'analyze-duration', 'analyze-ergonomics', 'analyze-ergonomics-curve', 'analyze-error-proxy',
    'analyze-export-helpers', 'analyze-histogram', 'analyze-layer-usage', 'analyze-loading-phase',
    'analyze-rollover', 'analyze-sessions', 'analyze-snapshot-codes', 'analyze-streak-goal',
    'analyze-tapping-term', 'analyze-tapping-term-cells', 'analyze-typing-profile', 'analyze-typist-cluster',
    'analyze-weekly-report', 'analyze-wpm', 'clamp-range', 'filter-labels', 'finger-colors',
    'key-heatmap-helpers', 'keymap-snapshot-builder',
  ].map((name) => `${ANALYZE}/${name}.ts`),
  'src/shared/analyze-filter-defaults.ts',
  'src/shared/types/analyze-filters.ts',
  'src/renderer/utils/chart-palette.ts',
]

/** Functions too small or too often called to be worth recording. */
const SKIPPED = new Set([
  'computeWpm', 'isWpmQualified', 'formatWpm', 'foldHist', 'emptyHistTotal', 'allOn', 'categoryRowClass',
  'pickBuilders', 'isOwnScope', 'isAllScope', 'isHashScope', 'includesAs', 'isNonNegativeInt', 'isPositiveInt',
  'zeroFingerCounts', 'zeroHandCounts', 'zeroRowCounts', 'isValidAnalyzeFilterSettings',
])

function recordCalls(): Plugin {
  return {
    name: 'record-analyze-calls',
    enforce: 'pre',
    transform(code, id) {
      const path = id.split('?')[0]
      const keycodes = path.endsWith('src/shared/keycodes/keycodes-utils.ts')
      const file = WRAPPED.find((w) => path === resolve(ROOT, w))
      if (file === undefined && !keycodes) return null
      const names = keycodes
        ? ['setProtocol', 'recreateKeyboardKeycodes']
        : [...code.matchAll(/^export function ([A-Za-z0-9_]+)/gm)].map((m) => m[1]).filter((n) => !SKIPPED.has(n))
      const module = keycodes ? 'keycodes' : path.slice(path.lastIndexOf('/') + 1, -'.ts'.length)
      const lines = names.map((n) => `${n} = __goldenWrap(${JSON.stringify(module)}, ${JSON.stringify(n)}, ${n})`)
      return {
        code: `import { wrap as __goldenWrap } from ${JSON.stringify(RECORDER)}\n${code}\n${lines.join('\n')}\n`,
        map: null,
      }
    },
  }
}

export default defineConfig({
  root: ROOT,
  plugins: [recordCalls(), react()],
  define: {
    __APP_VERSION__: JSON.stringify('0.1.0'),
    __BUILD_TIME__: JSON.stringify('1970-01-01T00:00:00.000Z'),
  },
  test: {
    include: [
      `${ANALYZE}/__tests__/**/*.test.{ts,tsx}`,
      'scripts/port-goldens/pipette-analyze-scenarios*.ts',
    ],
    setupFiles: ['src/renderer/__tests__/setup.ts', 'scripts/port-goldens/pipette-analyze-setup.ts'],
    env: { TZ: 'Asia/Tokyo' },
    maxWorkers: 4,
    // Loading the whole renderer takes long on a busy machine.
    hookTimeout: 90_000,
    testTimeout: 90_000,
    clearMocks: true,
    restoreMocks: true,
  },
})
