// SPDX-License-Identifier: GPL-2.0-or-later
// Records the History table of the Typing Test as it renders: the rows each
// tab, filter, period and sort show, the CSV they export and the condition
// list. Used by pipette-typing-test-runs.ts.

import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react'
import { createElement } from 'react'
import { vi } from 'vitest'
import { TypingTestHistory } from '../../src/renderer/typing-test/TypingTestHistory'
import type { TypingTestResult } from '../../src/shared/types/pipette-settings'

const NOW = Date.UTC(2025, 2, 31, 18, 45, 12, 345)

export const TEXT_METAS = [
  { id: 'aozora-1', name: 'Kokoro', source: { provider: 'aozora', workId: 'w1' } },
  { id: 'file-1', name: 'code.py' },
  { id: 'file-2', name: 'x', source: { provider: 'other', workId: 'w2' } },
]

/** Results of every kind, newest first, with ties and awkward fields. */
export function historyResults(): TypingTestResult[] {
  const modes: Partial<TypingTestResult>[] = [
    { mode: 'words', mode2: 30, language: 'english', punctuation: true, numbers: false },
    { mode: 'time', mode2: 60, language: 'japanese_hiragana', romajiInput: true },
    { mode: 'quote', mode2: 'short', language: 'english' },
    { mode: 'fileImport', mode2: 'aozora-1', fileImportTextName: 'こころ, "一"', language: 'english' },
    { mode: 'fileImport', mode2: 'file-1', fileImportTextName: '=SUM(A1)', language: 'english' },
    { mode: 'fileImport', mode2: 'file-2', language: 'english' },
    { mode: 'fileImport', mode2: 'gone', fileImportTextName: ' \t-dash\nline', language: 'english' },
    { mode: 'tatoeba', mode2: 'english|lines|5', language: 'english' },
    { mode: 'tatoeba', mode2: 'french|time|60', language: 'french' },
    { mode: 'tatoeba', mode2: 'german', language: 'german' },
    { language: 'english' },
    { mode: 'custom' as 'words', mode2: 'old', language: 'english' },
    { mode: 'words', mode2: 15, language: 'japanese_hiragana', kanaInput: true, weakSpotTrainingMode: true },
  ]
  const days = [0, 0.5, 6.9, 7, 7.1, 27, 28, 29, 31, 32, 60, 89, 91, 200, 364, 365, 366, 800]
  return Array.from({ length: 60 }, (_, i): TypingTestResult => ({
    date: new Date(NOW - days[i % days.length] * 86_400_000 - i * 1000).toISOString(),
    wpm: [40, 55, 55, 70, 33][i % 5],
    accuracy: [90, 100, 100, 87][i % 4],
    wordCount: 30,
    correctChars: [120, 0, 333][i % 3],
    incorrectChars: i % 7,
    durationSeconds: [30, 0, 61, 15][i % 4],
    rawWpm: i % 2 === 0 ? 50 : undefined,
    consistency: i % 3 === 0 ? 77 : undefined,
    isPb: i % 5 === 0 ? true : i % 5 === 1 ? false : undefined,
    name: ['', '@home', 'a,b', 'Plain', undefined, '+1', undefined][i % 7],
    ...(i % 4 === 0 ? { kspcKeystrokes: 125 + i, kspcChars: 100 } : {}),
    ...(i % 5 === 2 ? { holdSumMs: 1000 + i * 7, holdSamples: 8 } : {}),
    ...(i % 6 === 3 ? { errorSubstitutions: 1, errorOmissions: 2, errorInsertions: 0, errorTargetChars: 90 } : {}),
    ...modes[i % modes.length],
  }))
}

export async function recordHistory(): Promise<unknown> {
  vi.useFakeTimers({ toFake: ['Date'] })
  vi.setSystemTime(NOW)
  window.vialAPI = {
    typingTestTextStoreList: vi.fn(async () => ({ success: true, data: TEXT_METAS })),
  } as unknown as typeof window.vialAPI
  const results = historyResults()
  const exports: [string, string][] = []
  render(createElement(TypingTestHistory, { results, onRename: () => {}, onExportCsv: (csv: string, slug: string) => exports.push([csv, slug]) }))
  await act(async () => {})

  const select = async (testId: string, value: string): Promise<void> => {
    await act(async () => { fireEvent.change(screen.getByTestId(testId), { target: { value } }) })
  }
  const options = (testId: string): { value: string; label: string }[] =>
    screen.queryByTestId(testId)
      ? within(screen.getByTestId(testId)).getAllByRole('option').map((o) => ({ value: (o as HTMLOptionElement).value, label: o.textContent ?? '' }))
      : []
  const rows = (): string[] => screen.queryAllByTestId(/^history-name-/).map((e) => e.getAttribute('data-testid')!.slice('history-name-'.length))

  const views: unknown[] = []
  let sort = { column: 'date', direction: 'desc' }
  const capture = (tab: string, mode: string, text: string, period: string): void => {
    exports.length = 0
    const button = screen.queryByTestId('history-export-csv')
    if (button) fireEvent.click(button)
    views.push({
      tab, mode, text, period, ...sort, rows: rows(), csv: exports[0]?.[0] ?? null, slug: exports[0]?.[1] ?? null,
      texts: options('history-filter-text').slice(1),
    })
  }
  for (const period of ['1w', '1m', '3m', '1y', 'all']) {
    await select('history-filter-period', period)
    for (const tab of ['monkeytype', 'tatoeba', 'aozora', 'text']) {
      await select('history-filter-source', tab)
      if (tab === 'monkeytype') {
        for (const mode of ['all', 'words', 'time', 'quote']) {
          await select('history-filter-mode', mode)
          capture(tab, mode, 'all', period)
        }
        await select('history-filter-mode', 'all')
      } else {
        const texts = options('history-filter-text').map((o) => o.value)
        for (const text of texts.length > 0 ? texts : ['all']) {
          if (texts.length > 0) await select('history-filter-text', text)
          capture(tab, 'all', text, period)
        }
        if (texts.length > 0) await select('history-filter-text', 'all')
      }
    }
  }
  // Sorting, on the tab with the most rows.
  await select('history-filter-source', 'monkeytype')
  const headers = [
    ['date', 'editor.typingTest.history.date'], ['wpm', 'editor.typingTest.wpm'], ['kpm', 'editor.typingTest.kpm'],
    ['accuracy', 'editor.typingTest.accuracy'], ['avgHold', 'editor.typingTest.history.avgHoldAbbr'],
    ['mode', 'editor.typingTest.history.mode'], ['duration', 'editor.typingTest.time'],
  ]
  for (const [column, label] of headers) {
    for (let click = 0; click < 2; click++) {
      const header = screen.getAllByRole('button').find((b) => (b.textContent ?? '').replace(/ [▲▼]$/, '') === label)!
      await act(async () => { fireEvent.click(header) })
      sort = { column, direction: sort.column === column && sort.direction === 'desc' ? 'asc' : 'desc' }
      capture('monkeytype', 'all', 'all', 'all')
    }
  }
  const conditions: unknown[] = []
  await act(async () => { fireEvent.click(screen.getByTestId('history-view-tab-analysis')) })
  for (const tab of ['monkeytype', 'tatoeba', 'aozora', 'text']) {
    await select('history-filter-source', tab)
    conditions.push({ tab, options: options('history-condition-filter') })
  }
  cleanup()
  vi.useRealTimers()
  const sources = Object.fromEntries(TEXT_METAS.flatMap((m) => (m.source ? [[m.id, m.source.provider]] : [])))
  return { now: NOW, results, sources, views, conditions }
}
