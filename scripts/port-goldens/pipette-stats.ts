// SPDX-License-Identifier: GPL-2.0-or-later
// Records the goldens of the pipette-stats crate from the TypeScript modules.
// Run from the repository root:
//   npx tsx scripts/port-goldens/pipette-stats.ts

import { mkdirSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import {
  DURATION_BUCKET_UPPER_BOUNDS_MS,
  DURATION_BUCKET_CENTERS_MS,
  DURATION_BUCKET_SYNTHETIC_TOP_UPPER_MS,
  durationBucketLowerBoundMs,
} from '../../src/shared/duration-buckets'
import { computeKspc, formatKspc } from '../../src/shared/kspc'
import { OBSERVATION_HOLE_MS } from '../../src/shared/typing-analytics-timing'
import * as benchmarks from '../../src/shared/typing-benchmarks'
import * as format from '../../src/renderer/components/analyze/analyze-format'
import { computeWpm, formatWpm, isWpmQualified } from '../../src/renderer/components/analyze/analyze-wpm'
import {
  GRANULARITIES,
  pickBucketMs,
  snapBucketStartLocal,
} from '../../src/renderer/components/analyze/analyze-bucket'
import { benchmarkPosition } from '../../src/renderer/components/analyze/analyze-benchmark'
import {
  formatDate,
  formatDateShort,
  formatDateTime,
} from '../../src/renderer/components/editors/store-modal-shared'
import {
  materialLabel,
  resultAvgHoldMs,
  resultKpm,
  resultKspc,
  typingTestResultMaterialLabel,
} from '../../src/renderer/typing-test/result-builder'
import { errorClassGroup, sumErrorClassGroups } from '../../src/renderer/typing-test/error-classify'
import type { TypingTestResult } from '../../src/shared/types/pipette-settings'

const OUT = join(dirname(fileURLToPath(import.meta.url)), '../../src-tauri/crates/pipette-stats/tests/fixtures')

function write(name: string, data: unknown): void {
  mkdirSync(OUT, { recursive: true })
  writeFileSync(join(OUT, `${name}.json`), `${JSON.stringify(data)}\n`)
}

let seed = 20261231
function random(): number {
  seed = (seed * 48271) % 2147483647
  return seed / 2147483647
}

const NUMBERS = [
  0, 1, -1, 0.5, 1.5, 2.5, -0.5, -2.5, 0.05, 0.15, 0.25, 0.35, 0.45, 1.005, 1.0005, 1.0015, 1.25,
  1.35, 2.675, 0.125, 0.375, 12.3449, 12.345, 99.95, 100, 999.9995, 1000, 1234, 9999.5, 10000,
  12345.6789, 999999, 1234567, 1234567.8915, 1e-7, 4.9e-324, 0.49999999999999994, 1e15 + 0.5,
  -1234567.5, -0.0001,
]
for (let i = 0; i < 300; i += 1) NUMBERS.push(Math.round(random() * 1e7) / 10 ** Math.floor(random() * 6))

write('numbers', NUMBERS.map((n) => ({
  n,
  round: Math.round(n),
  fixed: [0, 1, 2, 3].map((d) => n.toFixed(d)),
  text: `${n}`,
})))

const LOCALES = ['en-US', 'en-GB', 'ja-JP', 'zh-CN', 'ko-KR', 'de-DE', 'fr-FR', 'es-ES', 'it-IT', 'pt-BR', 'ru-RU']
const LOCALE_DATES = [Date.UTC(2026, 0, 5, 12), Date.UTC(2026, 10, 23, 12), Date.UTC(2027, 11, 31, 12)]
process.env.TZ = 'UTC'
write('locales', LOCALES.map((locale) => ({
  locale,
  numbers: NUMBERS.filter((_, i) => i < 80).map((n) => [n, n.toLocaleString(locale)]),
  dates: LOCALE_DATES.map((ms) => [ms, new Date(ms).toLocaleDateString(locale)]),
})))

const DURATIONS = [-1, 0, 1, 999, 1000, 45_000, 59_999, 60_000, 90_500, 3_599_999, 3_600_000, 5_025_000, 90_061_000, 1.5]
const SECONDS = [0, 1, 9, 10, 59, 60, 61, 90, 600, 3599, 3600, 12.5]
const SAMPLES = [
  [],
  [{ value: 3, weight: 0 }],
  [{ value: 10, weight: 1 }],
  [{ value: 30, weight: 2 }, { value: 10, weight: 1 }, { value: 20, weight: 1 }],
  [{ value: 10, weight: 1 }, { value: 20, weight: 1 }],
  [{ value: 5, weight: 3 }, { value: 5, weight: 1 }, { value: 1, weight: 4 }],
]
for (let i = 0; i < 30; i += 1) {
  SAMPLES.push(Array.from({ length: 1 + Math.floor(random() * 12) }, () => ({
    value: Math.floor(random() * 20) + random(),
    weight: Math.floor(random() * 5),
  })))
}
const BINS = [{ toMs: 100 }, { toMs: 200 }, { toMs: null }]
const CLOSED_BINS = [{ toMs: 100 }, { toMs: 200 }]

write('format', {
  activeDuration: DURATIONS.map((v) => [v, format.formatActiveDuration(v)]),
  duration: SECONDS.map((v) => [v, format.formatDuration(v)]),
  share: NUMBERS.map((v) => [v, format.formatSharePercent(v), format.formatPercentLabel(v), format.formatSignedPercent(v), format.fmtMs(v), formatWpm(v)]),
  weightedMedian: SAMPLES.map((s) => [s, format.weightedMedian(s)]),
  median: SAMPLES.map((s) => [s.map((x) => x.value), format.median(s.map((x) => x.value))]),
  hourLabel: Array.from({ length: 24 }, (_, h) => format.formatHourLabel(h)),
  bucketIndex: [-1, 0, 99, 100, 101, 199, 200, 1000].map((v) => [v, format.findBucketIndex(BINS, v), format.findBucketIndex(CLOSED_BINS, v)]),
})

const COUNTS = [-1, 0, 1, 2, 5, 60, 1000, 12345]
write('wpm', COUNTS.flatMap((keystrokes) => [-1, 0, 1, 1000, 59_999, 60_000, 3_600_000].map((activeMs) => {
  const wpm = computeWpm(keystrokes, activeMs)
  return { keystrokes, activeMs, wpm, qualified: [0, 60_000].map((min) => isWpmQualified(keystrokes, activeMs, wpm, min)) }
})))

write('shared', {
  observationHoleMs: OBSERVATION_HOLE_MS,
  durationBounds: DURATION_BUCKET_UPPER_BOUNDS_MS,
  durationCenters: DURATION_BUCKET_CENTERS_MS,
  durationTop: DURATION_BUCKET_SYNTHETIC_TOP_UPPER_MS,
  durationLower: DURATION_BUCKET_CENTERS_MS.map((_, i) => durationBucketLowerBoundMs(i)),
  kspc: [[0, 0], [10, 0], [-1, 5], [5, -1], [0, 5], [117, 100], [1005, 1000], [1.125, 1]]
    .map(([k, c]) => {
      const v = computeKspc(k, c)
      return [k, c, v, v === null ? null : formatKspc(v)]
    }),
  stats: Object.fromEntries(Object.entries(benchmarks).filter(([k]) => k.startsWith('BENCHMARK_'))),
  centroids: benchmarks.TYPIST_CLUSTER_CENTROIDS,
  positions: [
    ...[-10, 0, 20, 41.46, 41.45, 51.56, 61.66, 61.67, 81.86, 81.87, 200].map((v) => [v, 51.56, 20.20]),
    [1, 1, 0], [1, 1, -1], [1.5, 1, 1], [2.5, 1, 1], [-0.5, 1, 1], [-1.5, 1, 1],
  ].map(([v, mean, sd]) => [v, mean, sd, benchmarkPosition(v, { mean, sd })]),
})

const ZONES = [
  'UTC', 'Asia/Tokyo', 'America/New_York', 'Europe/London', 'Australia/Lord_Howe',
  'America/Santiago', 'America/Havana', 'Asia/Kathmandu', 'Pacific/Chatham',
]
// The daylight saving days of a past year, for a zone whose later rules differ
// between releases of the time zone data.
const HAVANA_DAYS = ['2025-03-08', '2025-03-09', '2025-03-10', '2025-11-01', '2025-11-02', '2025-11-03']
const BUCKETS = [...GRANULARITIES, 7 * 60_000, 90_000, 2 * 86_400_000]

write('zones', ZONES.map((zone) => {
  process.env.TZ = zone
  const times: number[] = []
  const havana = zone === 'America/Havana'
  const clockDays = havana
    ? HAVANA_DAYS
    : ['2026-01-01', '2026-03-08', '2026-03-29', '2026-04-05', '2026-09-06', '2026-10-04', '2026-10-25', '2026-11-01']
  for (const day of clockDays) {
    const start = Date.parse(`${day}T00:00:00Z`)
    for (const offset of [-15, -12, -9, -5, -2, -1, 0, 1, 2, 3, 4, 5, 6, 7, 9, 12, 15, 23, 24, 25]) {
      times.push(start + offset * 3_600_000 + Math.floor(random() * 3_600) * 1000)
    }
    times.push(start, start - 1, start + 1)
  }
  return {
    zone,
    snaps: times.map((ms) => [ms, BUCKETS.map((b) => snapBucketStartLocal(ms, b))]),
    labels: times.slice(0, 60).map((ms) => {
      const iso = new Date(ms).toISOString()
      return [ms, iso, format.formatBucketAxisLabel(ms, 60_000), format.formatBucketAxisLabel(ms, 86_400_000), formatDate(iso), formatDateTime(ms), formatDateShort(ms)]
    }),
    parses: [
      ...(havana
        ? ['2025-03-09T00:30:00', '2025-11-02T00:30:00', '2025-12-31', '2025-12-31T23:59:59Z']
        : [
            '2026-03-08T02:30:00', '2026-11-01T01:30:00', '2026-03-29T01:30:00', '2026-10-04T02:15:00',
            '2026-09-06T00:30:00', '2026-12-31T23:59:59', '2026-12-31', '2026-12-31T23:59:59Z',
            '2026-12-31T23:59:59.500+09:00',
          ]),
      'garbage',
    ].map((text) => [text, Date.parse(text), formatDate(text)]),
  }
}))

process.env.TZ = 'UTC'
write('buckets', {
  granularities: GRANULARITIES,
  pick: [0, 1, 60_000, 3_600_000, 86_400_000, 7 * 86_400_000, 30 * 86_400_000, 365 * 86_400_000, 3 * 3_600_000, 120 * 60_000, 40 * 180_000]
    .concat(Array.from({ length: 200 }, () => Math.floor(random() ** 3 * 4e10)))
    .flatMap((span) => [40, 1, 0, 100].map((target) => [span, target, pickBucketMs({ fromMs: 1000, toMs: 1000 + span }, target)])),
})

const BASE: TypingTestResult = {
  date: '2026-05-01T10:00:00.000Z', wpm: 60, accuracy: 97.5, wordCount: 25, correctChars: 250,
  incorrectChars: 5, durationSeconds: 47,
}
const RESULTS: TypingTestResult[] = [
  BASE,
  { ...BASE, durationSeconds: 0 },
  { ...BASE, mode: 'words', language: 'english', runId: 'r1', kspcKeystrokes: 130, kspcChars: 100 },
  { ...BASE, mode: 'time', holdSumMs: 1234.5, holdSamples: 10, errorSubstitutions: 1, errorOmissions: 2, errorInsertions: 3, errorTargetChars: 100 },
  { ...BASE, mode: 'fileImport', fileImportTextName: 'Momotaro', language: 'english' },
  { ...BASE, mode: 'fileImport' },
  { ...BASE, mode: 'tatoeba', language: 'jpn', romajiInput: true },
  { ...BASE, mode: 'quote', errorSubstitutions: 4, errorOmissions: 0, errorInsertions: 1, errorTargetChars: 50, holdSumMs: 5, holdSamples: 0 },
  { ...BASE, errorSubstitutions: 4, errorOmissions: 0, errorInsertions: 1 },
  { ...BASE, correctChars: 111, durationSeconds: 37 },
]

write('results', {
  results: RESULTS.map((r) => ({
    value: r,
    label: typingTestResultMaterialLabel(r),
    kpm: resultKpm(r),
    kspc: resultKspc(r),
    hold: resultAvgHoldMs(r),
    group: errorClassGroup(r),
  })),
  sums: [[], [BASE], RESULTS, [RESULTS[3], RESULTS[7]]].map((list) => ({ results: list, total: sumErrorClassGroups(list) })),
  materials: [['words', 'english', undefined], ['fileImport', '', 'a'], ['tatoeba', '', 'x'], ['time', '', undefined]]
    .map(([mode, language, name]) => [mode, language, name ?? null, materialLabel(mode as string, language as string, name as string | undefined)]),
})
