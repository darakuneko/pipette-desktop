// SPDX-License-Identifier: GPL-2.0-or-later
// Shared fixtures for the MCP tool tests: a 2x2 keyboard, a keymap
// snapshot of it, and a window.vialAPI whose analytics answers are
// canned. The raw-data channels the tools must never use throw, and the
// answers carry marker strings (an app name, a run id, a session id) a
// tool output must never contain.

import { vi } from 'vitest'
import { emptyState, type KeyboardState } from '../../hooks/keyboard-types'
import type { KleKey } from '../../../shared/kle/types'
import type { TypingKeymapSnapshot } from '../../../shared/types/typing-analytics'
import { buildKeymapSnapshot } from '../../components/analyze/keymap-snapshot-builder'
import type { McpKeyboard, McpToolContext } from '../tools/context'

export const NOW = Date.parse('2026-06-15T12:00:00')
export const UID = '0xAABB'
export const SECRET_APP = 'secret-app-name'
export const SECRET_RUN = 'secret-run-id'
export const SECRET_SESSION = 'secret-session-id'

export function key(row: number, col: number, extra: Partial<KleKey> = {}): KleKey {
  return {
    x: col, y: row, width: 1, height: 1, x2: 0, y2: 0, width2: 1, height2: 1,
    rotation: 0, rotationX: 0, rotationY: 0, color: '', labels: [], textColor: [], textSize: [],
    row, col, encoderIdx: -1, encoderDir: -1, layoutIndex: -1, layoutOption: -1,
    decal: false, nub: false, stepped: false, ghost: false, ...extra,
  }
}

export const KEYS = [key(0, 0), key(0, 1), key(1, 0), key(1, 1)]

/** KC_A KC_B / KC_C LT1(KC_SPACE) on layer 0; KC_1 at (0,0) on layer 1. */
export function keyboardState(): KeyboardState {
  return {
    ...emptyState(),
    uid: UID,
    vialProtocol: 6,
    viaProtocol: 9,
    definition: { name: 'Test Board', matrix: { rows: 2, cols: 2 }, layouts: { keymap: [] }, lighting: 'none' },
    layout: { keys: KEYS },
    layers: 2,
    rows: 2,
    cols: 2,
    keymap: new Map([
      ['0,0,0', 0x04], ['0,0,1', 0x05], ['0,1,0', 0x06], ['0,1,1', 0x412c],
      ['1,0,0', 0x1e], ['1,0,1', 0x01], ['1,1,0', 0x01], ['1,1,1', 0x01],
    ]),
    unlockStatus: { unlocked: false, inProgress: false, keys: [] },
    unlockStatusKnown: true,
    layerNames: ['Base', 'Num'],
    macroCount: 1,
    parsedMacros: [[{ type: 'text', text: 'Hi' }, { type: 'tap', keycodes: [0x04] }]],
  }
}

export function testKeyboard(state: KeyboardState = keyboardState()): McpKeyboard {
  return {
    state,
    deviceName: 'Test Board USB',
  }
}

export function testContext(keyboard: McpKeyboard | null = testKeyboard()): McpToolContext {
  return { keyboard: () => keyboard, now: () => NOW }
}

/** What the keyboard above records as its keymap snapshot. */
export const SNAPSHOT: TypingKeymapSnapshot = {
  ...(buildKeymapSnapshot(keyboardState(), NOW - 1000) as Omit<TypingKeymapSnapshot, 'machineHash'>),
  machineHash: 'hash',
}

const day = (offset: number) => {
  const d = new Date(NOW)
  d.setDate(d.getDate() - offset)
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
}

/** The raw-data channels (per app, per run, the export): never called. */
export const FORBIDDEN_API = [
  'typingAnalyticsListAppsForRange',
  'typingAnalyticsGetAppUsageForRange',
  'typingAnalyticsGetWpmByAppForRange',
  'typingAnalyticsListTypingTestsForRange',
  'typingAnalyticsListTypingTestRunsForRange',
  'typingAnalyticsExport',
]

function answers(): Record<string, unknown> {
  const daily = [0, 1, 2, 8, 9].map((offset) => ({ date: day(offset), keystrokes: 2000, activeMs: 600_000 }))
  const minute = NOW - 60 * 60 * 1000
  return {
    typingAnalyticsListKeyboards: [{ uid: UID, productName: 'Test Board', vendorId: 1, productId: 2 }],
    typingAnalyticsListItems: daily,
    typingAnalyticsListItemsLocal: daily,
    typingAnalyticsGetPeakRecords: {
      peakWpm: { value: 80.123, atMs: minute },
      lowestWpm: null,
      peakKeystrokesPerMin: { value: 400, atMs: minute },
      peakKeystrokesPerDay: { value: 2000, day: day(0) },
      longestSession: { durationMs: 1_200_000, startedAtMs: minute },
    },
    typingAnalyticsListSessions: [
      { id: SECRET_SESSION, startMs: minute, endMs: minute + 600_000 },
      { id: `${SECRET_SESSION}-2`, startMs: minute + 700_000, endMs: minute + 1_000_000 },
    ],
    typingAnalyticsListBksMinute: [{ minuteMs: minute, backspaceCount: 10 }],
    typingAnalyticsListMinuteStats: [{
      minuteMs: minute, keystrokes: 200, activeMs: 60_000,
      intervalMinMs: null, intervalP25Ms: null, intervalP50Ms: null, intervalP75Ms: null, intervalMaxMs: null,
    }],
    typingAnalyticsListMinuteStatsLocal: [],
    typingAnalyticsGetKeymapSnapshotForRange: SNAPSHOT,
    typingAnalyticsGetMatrixHeatmapForRange: { '0,0': { total: 50, tap: 0, hold: 0 }, '1,1': { total: 20, tap: 15, hold: 5 } },
    typingAnalyticsGetBigramAggregateForRange: {
      view: 'top',
      entries: [
        { ngramId: '4_5', count: 40, hist: [], avgIki: 150, sd: null },
        { ngramId: '4_4', count: 25, hist: [], avgIki: 210.55, sd: null },
      ],
      truncated: false,
    },
    typingAnalyticsListRolloverMinutes: [{ minuteTs: minute, oc: 1, on: 4 }],
    typingAnalyticsListDurationCells: [],
    typingAnalyticsListLayerUsage: [{ layer: 0, keystrokes: 900 }, { layer: 1, keystrokes: 100 }],
    typingAnalyticsListMatrixCells: [{ layer: 0, row: 1, col: 1, count: 20, tap: 15, hold: 5 }],
    typingAnalyticsListMatrixCellsLocal: [{ layer: 0, row: 1, col: 1, count: 20, tap: 15, hold: 5 }],
    typingAnalyticsGetLayoutComparisonForRange: {
      sourceLayoutId: 'current',
      targets: [
        { layoutId: 'current', totalEvents: 70, skippedEvents: 0, skipRate: 0, handBalance: { left: 0.71428, right: 0.28571 }, cellCounts: { '0,0': 50 } },
        { layoutId: 'candidate', totalEvents: 60, skippedEvents: 10, skipRate: 0.142857, homeRowStay: 0.5 },
      ],
    },
    pipetteSettingsGet: {
      layerNames: ['Base', 'Num'],
      analyze: { goalDays: 2, goalKeystrokes: 1000, fingerAssignments: {} },
      // Never surfaced by a tool.
      typingTestResults: [{ runId: SECRET_RUN, appName: SECRET_APP }],
    },
    mcpBackupList: { success: true, entries: [{ id: '1', label: 'MCP: set_keys', savedAt: 1 }] },
    snapshotStoreList: {
      success: true,
      entries: [
        { id: 's1', label: 'Before', filename: 'f', savedAt: '2026-06-01T00:00:00.000Z' },
        { id: 's2', label: 'Gone', filename: 'g', savedAt: '2026-06-02T00:00:00.000Z', deletedAt: '2026-06-03T00:00:00.000Z' },
      ],
    },
    snapshotStoreLoad: {
      success: true,
      data: JSON.stringify({ keymap: { '0,0,0': 0x04, '0,0,1': 0x07, '0,1,0': 0x06, '0,1,1': 0x412c }, vialProtocol: 6 }),
    },
  }
}

export type ApiMock = Record<string, ReturnType<typeof vi.fn>>

/** Installs window.vialAPI: canned answers by method name (the `*Local`
 *  and `*ForHash` variants fall back to the all-devices answer), the
 *  forbidden channels throw, anything else resolves to an empty list. */
export function installApi(overrides: Record<string, unknown> = {}): ApiMock {
  const canned = { ...answers(), ...overrides }
  const mocks: ApiMock = {}
  const api = new Proxy(mocks, {
    get(target, name) {
      if (typeof name !== 'string') return undefined
      if (!target[name]) {
        target[name] = vi.fn(async () => {
          if (FORBIDDEN_API.includes(name)) throw new Error(`forbidden call ${name}`)
          const base = name.replace(/(Local|ForHash)$/, '')
          if (Object.hasOwn(canned, name)) return canned[name]
          if (Object.hasOwn(canned, base)) return canned[base]
          return []
        })
      }
      return target[name]
    },
  })
  Object.defineProperty(window, 'vialAPI', { value: api, configurable: true, writable: true })
  return mocks
}
