// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
// The pipette settings members over the mocked Tauri IPC: a patch reads,
// merges and writes back naming the etag it read, starts over when the
// write answers `conflict`, and gives up after MAX_PATCH_ATTEMPTS; the
// patches of one keyboard run one at a time from read to write.

import { afterEach, describe, expect, it, vi } from 'vitest'
import { act, cleanup, renderHook, waitFor } from '@testing-library/react'
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { DEFAULT_APP_CONFIG } from '../../shared/types/app-config'
import type { TypingTestResult } from '../../shared/types/pipette-settings'
import { validateIpcPrefs, type ValidatedPrefs } from '../../renderer/hooks/device-prefs-validate'
import { useAnalyzeFilters } from '../../renderer/hooks/useAnalyzeFilters'
import type { RomajiDetailSettings, TypingTestConfig } from '../../renderer/typing-test/types'
import { sanitizeTypingTestResult } from '../../renderer/typing-test/typing-test-result-sanitize'
import { TYPING_TEST_CONFIG_FIELDS } from '../../shared/typing-test-config-rules'
import { appConfigApi } from '../api/app-config'
import { MAX_PATCH_ATTEMPTS, settingsApi } from '../api/settings'

afterEach(() => {
  cleanup()
  clearMocks()
  vi.restoreAllMocks()
  vi.useRealTimers()
})

async function settle(): Promise<void> {
  for (let i = 0; i < 20; i++) await Promise.resolve()
}

type Args = Record<string, unknown>

const RESULT: TypingTestResult = {
  date: '2026-01-01T00:00:00.000Z', wpm: 60, accuracy: 90, wordCount: 30,
  correctChars: 100, incorrectChars: 5, durationSeconds: 30,
}

/** A backend holding each uid's file text, whose writes compare etags as
 *  the Rust one does (the etag is the text itself here). `log` records
 *  each command with its uid. */
function storeBackend(files: Record<string, string> = {}, config = DEFAULT_APP_CONFIG) {
  const log: string[] = []
  const written: Record<string, string[]> = {}
  const etagOf = (uid: string): string => files[uid] ?? 'absent'
  mockIPC((cmd, payload) => {
    const a = (payload ?? {}) as Args
    log.push(`${cmd}${a.uid !== undefined ? ` ${String(a.uid)}` : ''}`)
    switch (cmd) {
      case 'app_config_get_all': return config
      case 'pipette_settings_read': {
        const uid = a.uid as string
        return { content: files[uid] ?? null, etag: etagOf(uid) }
      }
      case 'pipette_settings_write': {
        const uid = a.uid as string
        if (a.etag !== etagOf(uid)) return 'conflict'
        files[uid] = a.content as string
        ;(written[uid] ??= []).push(a.content as string)
        return 'written'
      }
      case 'pipette_settings_ensure_dir': return null
      default: throw new Error(`unexpected command ${cmd}`)
    }
  })
  return { files, log, written }
}

const T = '2026-10-16T12:00:00.000Z'

function atFixedTime(): void {
  vi.useFakeTimers({ toFake: ['Date'] })
  vi.setSystemTime(new Date(T))
}

describe('pipetteSettingsPatch', () => {
  it('starts a new file from the app-wide defaults', async () => {
    atFixedTime()
    const { files, log } = storeBackend({}, { ...DEFAULT_APP_CONFIG, defaultKeyboardLayout: 'dvorak', defaultAutoAdvance: false })
    await expect(settingsApi.pipetteSettingsPatch('0xA', { _rev: 1, layerNames: ['Base'] })).resolves.toEqual({ success: true })
    expect(files['0xA']).toBe(`{"_rev":1,"keyboardLayout":"dvorak","autoAdvance":false,"layerNames":["Base"],"_updatedAt":"${T}"}`)
    expect(log).toEqual(['pipette_settings_read 0xA', 'app_config_get_all', 'pipette_settings_write 0xA'])
  })

  it('merges into the stored settings without asking for the app config', async () => {
    atFixedTime()
    const { files, log } = storeBackend({ '0xA': '{"_rev":1,"keyboardLayout":"german","autoAdvance":true,"layerNames":[],"extra":1}' })
    await settingsApi.pipetteSettingsPatch('0xA', { autoAdvance: false, keymapScale: 1.5 })
    expect(files['0xA']).toBe(`{"_rev":1,"keyboardLayout":"german","autoAdvance":false,"keymapScale":1.5,"layerNames":[],"extra":1,"_updatedAt":"${T}"}`)
    expect(log).toEqual(['pipette_settings_read 0xA', 'pipette_settings_write 0xA'])
  })

  it('starts over from a new read when the file changed since the read', async () => {
    const backend = storeBackend({ '0xA': '{"_rev":1,"keyboardLayout":"qwerty","autoAdvance":true}' })
    let changed = false
    mockIPC((cmd, payload) => {
      const a = payload as Args
      if (cmd === 'pipette_settings_read' && !changed) {
        changed = true
        const read = { content: backend.files['0xA'], etag: backend.files['0xA'] }
        // A sync merge lands between the read and the write.
        backend.files['0xA'] = '{"_rev":1,"keyboardLayout":"colemak","autoAdvance":true}'
        return read
      }
      if (cmd === 'pipette_settings_read') return { content: backend.files['0xA'], etag: backend.files['0xA'] }
      if (cmd === 'pipette_settings_write') {
        backend.log.push(`write ${String(a.etag === backend.files['0xA'])}`)
        if (a.etag !== backend.files['0xA']) return 'conflict'
        backend.files['0xA'] = a.content as string
        return 'written'
      }
      throw new Error(`unexpected command ${cmd}`)
    })
    await expect(settingsApi.pipetteSettingsPatch('0xA', { autoAdvance: false })).resolves.toEqual({ success: true })
    expect(backend.log).toEqual(['write false', 'write true'])
    expect(JSON.parse(backend.files['0xA'])).toMatchObject({ keyboardLayout: 'colemak', autoAdvance: false })
  })

  it('gives up after MAX_PATCH_ATTEMPTS conflicts', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {})
    const log: string[] = []
    mockIPC((cmd) => {
      log.push(cmd)
      if (cmd === 'pipette_settings_read') return { content: '{"keyboardLayout":"qwerty","autoAdvance":true}', etag: 'e' }
      if (cmd === 'pipette_settings_write') return 'conflict'
      throw new Error(`unexpected command ${cmd}`)
    })
    await expect(settingsApi.pipetteSettingsPatch('0xA', { quickSelect: true })).resolves.toEqual({
      success: false,
      error: 'Error: Settings changed while being written',
    })
    expect(log.filter((cmd) => cmd === 'pipette_settings_write')).toHaveLength(MAX_PATCH_ATTEMPTS)
    expect(log.filter((cmd) => cmd === 'pipette_settings_read')).toHaveLength(MAX_PATCH_ATTEMPTS)
    expect(error).toHaveBeenCalledTimes(1)
  })

  it('starts a new file from the defaults the app config sets made before it leave', async () => {
    atFixedTime()
    let config = { ...DEFAULT_APP_CONFIG }
    let releaseSet = (): void => {}
    let file: string | null = null
    const log: string[] = []
    mockIPC((cmd, payload) => {
      const a = payload as Args
      log.push(cmd)
      switch (cmd) {
        case 'app_config_set':
          return new Promise<null>((resolve) => {
            releaseSet = () => {
              config = { ...config, [a.key as string]: JSON.parse(a.value as string) }
              resolve(null)
            }
          })
        case 'app_config_get_all': return config
        case 'pipette_settings_read': return { content: file, etag: file ?? 'absent' }
        case 'pipette_settings_write':
          file = a.content as string
          return 'written'
        default: throw new Error(`unexpected command ${cmd}`)
      }
    })
    const set = appConfigApi.appConfigSet('defaultKeyboardLayout', 'colemak')
    const patched = settingsApi.pipetteSettingsPatch('0xA', { quickSelect: true })
    await settle()
    expect(log).toEqual(['app_config_set', 'pipette_settings_read'])
    releaseSet()
    await set
    await expect(patched).resolves.toEqual({ success: true })
    expect(JSON.parse(file ?? 'null')).toMatchObject({ keyboardLayout: 'colemak' })
  })

  it('reads the app config once however many times a missing file conflicts', async () => {
    let writes = 0
    const log: string[] = []
    mockIPC((cmd) => {
      log.push(cmd)
      if (cmd === 'app_config_get_all') return DEFAULT_APP_CONFIG
      if (cmd === 'pipette_settings_read') return { content: null, etag: 'absent' }
      if (cmd === 'pipette_settings_write') return ++writes < 3 ? 'conflict' : 'written'
      throw new Error(`unexpected command ${cmd}`)
    })
    await expect(settingsApi.pipetteSettingsPatch('0xA', { quickSelect: true })).resolves.toEqual({ success: true })
    expect(log.filter((cmd) => cmd === 'app_config_get_all')).toHaveLength(1)
    expect(writes).toBe(3)
  })

  it('refuses settings the patch makes invalid without writing', async () => {
    const { log } = storeBackend({ '0xA': '{"_rev":1,"keyboardLayout":"qwerty","autoAdvance":true}' })
    await expect(settingsApi.pipetteSettingsPatch('0xA', { keyboardLayout: 5 as unknown as string })).resolves.toEqual({
      success: false,
      error: 'Error: Invalid prefs',
    })
    expect(log).toEqual(['pipette_settings_read 0xA'])
  })

  it('refuses an unsafe uid before a patch that is not an object, without a command', async () => {
    const { log } = storeBackend()
    await expect(settingsApi.pipetteSettingsPatch('..', null as never)).resolves.toEqual({ success: false, error: 'Error: Invalid uid' })
    await expect(settingsApi.pipetteSettingsPatch('0xA', [] as never)).resolves.toEqual({ success: false, error: 'Error: Invalid patch' })
    expect(log).toEqual([])
  })

  it('answers a failed write as the handler answers a thrown error', async () => {
    mockIPC((cmd) => {
      if (cmd === 'pipette_settings_read') return { content: '{"keyboardLayout":"qwerty","autoAdvance":true}', etag: 'e' }
      throw 'disk full'
    })
    await expect(settingsApi.pipetteSettingsPatch('0xA', { quickSelect: true })).resolves.toEqual({
      success: false,
      error: 'Error: disk full',
    })
  })

  it('runs the patches of one keyboard from read to write one at a time, in call order', async () => {
    const releases: (() => void)[] = []
    const files: Record<string, string> = {}
    const log: string[] = []
    mockIPC((cmd, payload) => {
      const a = payload as Args
      const uid = a.uid as string
      log.push(`start ${cmd} ${uid}`)
      return new Promise((resolve) => {
        releases.push(() => {
          log.push(`end ${cmd} ${uid}`)
          if (cmd === 'pipette_settings_read') resolve({ content: files[uid] ?? '{"keyboardLayout":"q","autoAdvance":true}', etag: 'e' })
          else {
            files[uid] = a.content as string
            resolve('written')
          }
        })
      })
    })
    const first = settingsApi.pipetteSettingsPatch('0xA', { layerNames: ['one'] })
    const second = settingsApi.pipetteSettingsPatch('0xA', { quickSelect: true })
    const other = settingsApi.pipetteSettingsPatch('0xB', { quickSelect: false })
    await settle()
    expect(log).toEqual(['start pipette_settings_read 0xA', 'start pipette_settings_read 0xB'])
    while (releases.length > 0) {
      releases.shift()?.()
      await settle()
    }
    await Promise.all([first, second, other])
    const forA = log.filter((line) => line.endsWith('0xA'))
    expect(forA).toEqual([
      'start pipette_settings_read 0xA', 'end pipette_settings_read 0xA',
      'start pipette_settings_write 0xA', 'end pipette_settings_write 0xA',
      'start pipette_settings_read 0xA', 'end pipette_settings_read 0xA',
      'start pipette_settings_write 0xA', 'end pipette_settings_write 0xA',
    ])
    expect(JSON.parse(files['0xA'])).toMatchObject({ layerNames: ['one'], quickSelect: true })
  })

  it('applies the patch as it was when the member was called', async () => {
    const { files } = storeBackend({ '0xA': '{"keyboardLayout":"qwerty","autoAdvance":true}' })
    const patch = { layerNames: ['before'] }
    const done = settingsApi.pipetteSettingsPatch('0xA', patch)
    patch.layerNames.push('after')
    await done
    expect(JSON.parse(files['0xA']).layerNames).toEqual(['before'])
  })
})

// A file written in place of a damaged one must not outrank the copy on
// Drive until the sync has merged the two (pipette-sync).
describe('pipetteSettingsPatch over a damaged file', () => {
  it('writes no time, and the names of the fields changed since with the time of the change', async () => {
    atFixedTime()
    const { files } = storeBackend({ '0xA': '{"_rev":1,' })
    await settingsApi.pipetteSettingsPatch('0xA', { _rev: 1, keymapScale: 1.5 })
    expect(JSON.parse(files['0xA'])).toEqual({
      _rev: 1, keyboardLayout: 'qwerty', autoAdvance: true, layerNames: [], keymapScale: 1.5,
      _afterDamage: { fields: ['keymapScale'], at: T },
    })

    await settingsApi.pipetteSettingsPatch('0xA', { _rev: 1, keymapScale: 1.2, analyze: { showBenchmark: false } })
    const stored = JSON.parse(files['0xA']) as Record<string, unknown>
    expect(stored._afterDamage).toEqual({ fields: ['keymapScale', 'analyze.showBenchmark'], at: T })
    expect(stored).not.toHaveProperty('_updatedAt')
  })

  // A version that does not know the marker writes a time and keeps it.
  it('drops a marker that stands beside a time', async () => {
    atFixedTime()
    const { files } = storeBackend({ '0xA': '{"_rev":1,"keyboardLayout":"german","autoAdvance":true,"_afterDamage":{"fields":["autoAdvance"],"at":"x"},"_updatedAt":"2026-01-01T00:00:00.000Z"}' })
    await settingsApi.pipetteSettingsPatch('0xA', { _rev: 1, keymapScale: 1.5 })
    const stored = JSON.parse(files['0xA']) as Record<string, unknown>
    expect(stored).not.toHaveProperty('_afterDamage')
    expect(stored._updatedAt).toBe(T)
  })

  // The lists of this patch were made without the stored ones, which the merge
  // that landed between the read and the write has brought back.
  it.each<[string, string]>([
    ['a damaged', '{"_rev":1,'],
    ['a marked', '{"_rev":1,"keyboardLayout":"qwerty","autoAdvance":true,"_afterDamage":{"fields":[],"at":"x"}}'],
  ])('adds the lists when the merge lands after %s file was read', async (_name, before) => {
    const merged = {
      _rev: 1, keyboardLayout: 'german', autoAdvance: false, layerNames: ['Base', 'Nav'],
      typingTestResults: [{ ...RESULT, date: '2026-01-01T00:00:00.000Z' }],
      // Not readable, and kept as it is.
      layerHoverPreviewDelayMs: 'soon',
      viewMatrix: { '0,0': { row: 3, col: 3 } },
      analyze: { fingerAssignments: { '0,0': 'left-pinky' } },
      _updatedAt: '2026-10-01T00:00:00.000Z',
    }
    let content = before
    let reads = 0
    mockIPC((cmd, payload) => {
      const a = payload as Args
      if (cmd === 'app_config_get_all') return DEFAULT_APP_CONFIG
      if (cmd === 'pipette_settings_read') {
        const read = { content, etag: content }
        if (++reads === 1) content = JSON.stringify(merged)
        return read
      }
      if (cmd === 'pipette_settings_write') {
        if (a.etag !== content) return 'conflict'
        content = a.content as string
        return 'written'
      }
      throw new Error(`unexpected command ${cmd}`)
    })
    const added = { ...RESULT, date: '2026-02-02T00:00:00.000Z' }
    await expect(settingsApi.pipetteSettingsPatch('0xA', {
      _rev: 1,
      layerNames: ['', 'Sym'],
      typingTestResults: [added],
      viewMatrix: null,
      analyze: { fingerAssignments: { '0,1': 'left-ring' } },
    })).resolves.toEqual({ success: true })

    const stored = JSON.parse(content) as typeof merged
    expect(stored.layerNames).toEqual(['Base', 'Sym'])
    expect(stored.typingTestResults.map((r) => r.date)).toEqual([added.date, merged.typingTestResults[0].date])
    expect(stored.viewMatrix).toEqual(merged.viewMatrix)
    expect(stored.analyze.fingerAssignments).toEqual({ '0,0': 'left-pinky', '0,1': 'left-ring' })
  })

  it('takes a stored list with an entry that cannot be read', async () => {
    let content = '{"_rev":1,'
    const good = { ...RESULT, date: '2026-01-01T00:00:00.000Z' }
    let reads = 0
    mockIPC((cmd, payload) => {
      const a = payload as Args
      if (cmd === 'app_config_get_all') return DEFAULT_APP_CONFIG
      if (cmd === 'pipette_settings_read') {
        const read = { content, etag: content }
        if (++reads === 1) {
          content = JSON.stringify({
            _rev: 1, keyboardLayout: 'german', autoAdvance: false, layerNames: [],
            typingTestResults: [null, good, { date: 5 }], _updatedAt: '2026-10-01T00:00:00.000Z',
          })
        }
        return read
      }
      if (a.etag !== content) return 'conflict'
      content = a.content as string
      return 'written'
    })
    const added = { ...RESULT, date: '2026-02-02T00:00:00.000Z' }
    await expect(settingsApi.pipetteSettingsPatch('0xA', { _rev: 1, typingTestResults: [added] }))
      .resolves.toEqual({ success: true })

    const { typingTestResults } = JSON.parse(content) as { typingTestResults: unknown[] }
    expect(typingTestResults.filter((r) => (r as { date?: unknown } | null)?.date === 5)).toHaveLength(1)
    expect(typingTestResults).toContainEqual(added)
    expect(typingTestResults).toContainEqual(good)
  })

  it('keeps the time of an import in the marker', async () => {
    const base = '2026-03-01T00:00:00.000Z'
    const { files } = storeBackend({
      '0xA': `{"_rev":1,"keyboardLayout":"german","autoAdvance":true,"_afterDamage":{"fields":["layerNames"],"at":"x","base":"${base}"}}`,
    })
    await settingsApi.pipetteSettingsPatch('0xA', { _rev: 1, keymapScale: 1.5 })
    expect(JSON.parse(files['0xA'])).toMatchObject({ _afterDamage: { fields: ['layerNames', 'keymapScale'], base } })
  })

  it('marks no new file and no healthy one', async () => {
    atFixedTime()
    const { files } = storeBackend({ '0xB': '{"_rev":1,"keyboardLayout":"german","autoAdvance":true}' })
    await settingsApi.pipetteSettingsPatch('0xA', { _rev: 1, keymapScale: 1.5 })
    await settingsApi.pipetteSettingsPatch('0xB', { _rev: 1, keymapScale: 1.5 })
    for (const uid of ['0xA', '0xB']) {
      const stored = JSON.parse(files[uid]) as Record<string, unknown>
      expect(stored).not.toHaveProperty('_afterDamage')
      expect(stored._updatedAt).toBe(T)
    }
  })
})

describe('pipetteSettingsGet', () => {
  it('reads the settings through the content rules', async () => {
    const { log } = storeBackend(
      { '0xA': '{"keyboardLayout":"german","autoAdvance":false,"unknown":1}', '0xB': '{"keyboardLayout":5}', '0xC': 'not json', '0xE': '[1]' },
      { ...DEFAULT_APP_CONFIG, defaultKeyboardLayout: 'dvorak', defaultAutoAdvance: false },
    )
    await expect(settingsApi.pipetteSettingsGet('0xA')).resolves.toMatchObject({ _rev: 1, keyboardLayout: 'german', autoAdvance: false, layerNames: [] })
    expect(await settingsApi.pipetteSettingsGet('0xA')).not.toHaveProperty('unknown')
    expect(log).not.toContain('app_config_get_all')
    await expect(settingsApi.pipetteSettingsGet('0xB')).resolves.toMatchObject({ keyboardLayout: 'dvorak', autoAdvance: false })
    expect(log).toContain('app_config_get_all')
    await expect(settingsApi.pipetteSettingsGet('0xE')).resolves.toBeNull()
    await expect(settingsApi.pipetteSettingsGet('0xC')).resolves.toBeNull()
    await expect(settingsApi.pipetteSettingsGet('0xD')).resolves.toBeNull()
  })

  it('answers null for an unsafe uid without a command', async () => {
    const { log } = storeBackend()
    await expect(settingsApi.pipetteSettingsGet('a/b')).resolves.toBeNull()
    expect(log).toEqual([])
  })

  // A file that could not be read is not one that is not there.
  it('fails for a failed read', async () => {
    mockIPC(() => { throw 'boom' })
    await expect(settingsApi.pipetteSettingsGet('0xA')).rejects.toThrow('boom')
  })
})

describe('pipetteSettingsEnsureDir', () => {
  it('answers success, or the failure as the handler answers it', async () => {
    storeBackend()
    await expect(settingsApi.pipetteSettingsEnsureDir('0xA')).resolves.toEqual({ success: true })
    mockIPC(() => { throw 'Invalid uid' })
    await expect(settingsApi.pipetteSettingsEnsureDir('..')).resolves.toEqual({ success: false, error: 'Error: Invalid uid' })
  })
})

describe('pipetteSettingsListAllTypingResults', () => {
  it('pools the typing test results of every settings file with its keyboard name', async () => {
    const result = (wpm: number) => ({ date: '2026-01-01T00:00:00.000Z', wpm, accuracy: 90, wordCount: 10, correctChars: 50, incorrectChars: 1, durationSeconds: 15 })
    mockIPC((cmd) => {
      if (cmd !== 'pipette_settings_read_all') throw new Error(cmd)
      return [
        { uid: 'a', name: 'Board A', content: JSON.stringify({ keyboardLayout: 'q', autoAdvance: true, typingTestResults: [result(1), result(2)] }) },
        { uid: 'b', name: 'b', content: JSON.stringify({ keyboardLayout: 'q', autoAdvance: true }) },
        { uid: 'c', name: 'Board C', content: JSON.stringify({ keyboardLayout: 5, typingTestResults: [result(3), { date: 'x' }] }) },
        { uid: 'd', name: 'Board D', content: JSON.stringify({ keyboardLayout: 'q', autoAdvance: true, typingTestResults: [result(4)] }) },
        { uid: 'e', name: 'Board E', content: '[]' },
      ]
    })
    const pooled = await settingsApi.pipetteSettingsListAllTypingResults()
    expect(pooled.map((r) => [r.wpm, r.keyboardName])).toEqual([[1, 'Board A'], [2, 'Board A'], [3, 'Board C'], [4, 'Board D']])
  })

  it('names a keyboard known only by its uid after the product the typing analytics recorded', async () => {
    const result = { date: '2026-01-01T00:00:00.000Z', wpm: 7, accuracy: 90, wordCount: 10, correctChars: 50, incorrectChars: 1, durationSeconds: 15 }
    const content = JSON.stringify({ keyboardLayout: 'q', autoAdvance: true, typingTestResults: [result] })
    const commands: string[] = []
    mockIPC((cmd) => {
      commands.push(cmd)
      if (cmd === 'pipette_settings_read_all') {
        return [
          { uid: 'a', name: 'Board A', content },
          { uid: 'b', name: null, content },
          { uid: 'c', name: null, content },
          { uid: 'd', name: null, content },
          // A snapshot name that equals the uid still names the keyboard.
          { uid: 'e', name: 'e', content },
        ]
      }
      if (cmd === 'typing_analytics_list_keyboards') {
        return [
          { uid: 'a', productName: 'Recorded A', vendorId: 1, productId: 2 },
          { uid: 'b', productName: 'Recorded B', vendorId: 1, productId: 2 },
          { uid: 'c', productName: '', vendorId: 1, productId: 2 },
          { uid: 'e', productName: 'Recorded E', vendorId: 1, productId: 2 },
        ]
      }
      throw new Error(cmd)
    })
    const pooled = await settingsApi.pipetteSettingsListAllTypingResults()
    expect(pooled.map((r) => r.keyboardName)).toEqual(['Board A', 'Recorded B', 'c', 'd', 'e'])
    expect(commands).toEqual(['pipette_settings_read_all', 'typing_analytics_list_keyboards'])
  })

  it('keeps the uid when the typing analytics cannot answer', async () => {
    const result = { date: '2026-01-01T00:00:00.000Z', wpm: 7, accuracy: 90, wordCount: 10, correctChars: 50, incorrectChars: 1, durationSeconds: 15 }
    mockIPC((cmd) => {
      if (cmd === 'pipette_settings_read_all') {
        return [{ uid: 'b', name: null, content: JSON.stringify({ keyboardLayout: 'q', autoAdvance: true, typingTestResults: [result] }) }]
      }
      throw new Error(cmd)
    })
    const pooled = await settingsApi.pipetteSettingsListAllTypingResults()
    expect(pooled.map((r) => r.keyboardName)).toEqual(['b'])
  })
})

describe('a settings file with values a read cannot use', () => {
  const LAYERS = ['Base', 'Fn', 'Num', 'Sym']
  const newerFile = JSON.stringify({
    _rev: 1,
    keyboardLayout: 'jis',
    autoAdvance: true,
    layerNames: LAYERS,
    analyze: { goalDays: 3, filters: { heatmap: { normalization: 'zScore' } } },
  })
  const stored = (files: Record<string, string>): Record<string, unknown> =>
    JSON.parse(files['0xA']) as Record<string, unknown>

  it('reads every other field and keeps the whole file through an unrelated patch', async () => {
    atFixedTime()
    const { files } = storeBackend({ '0xA': newerFile })
    await expect(settingsApi.pipetteSettingsGet('0xA')).resolves.toMatchObject({
      keyboardLayout: 'jis', layerNames: LAYERS, analyze: { goalDays: 3 },
    })
    await expect(settingsApi.pipetteSettingsPatch('0xA', { _rev: 1, quickSelect: true })).resolves.toEqual({ success: true })
    expect(stored(files)).toEqual({ ...JSON.parse(newerFile), quickSelect: true, _updatedAt: T })
  })

  it('keeps it through an edit of another filter, and replaces it on an edit of its own', async () => {
    const { files, written } = storeBackend({ '0xA': newerFile })
    Object.defineProperty(window, 'vialAPI', { value: settingsApi, writable: true, configurable: true })
    const heatmap = (): unknown => (stored(files).analyze as { filters: { heatmap: unknown } }).filters.heatmap
    const { result } = renderHook(() => useAnalyzeFilters('0xA'))
    await waitFor(() => expect(result.current.ready).toBe(true))
    expect(result.current.filters.heatmap.normalization).toBe('absolute')

    act(() => result.current.setWpm({ viewMode: 'timeOfDay' }))
    await waitFor(() => expect(written['0xA']).toHaveLength(1))
    expect(heatmap()).toMatchObject({ normalization: 'zScore' })

    act(() => result.current.setHeatmap({ normalization: 'perHour' }))
    await waitFor(() => expect(written['0xA']).toHaveLength(2))
    expect(heatmap()).toMatchObject({ normalization: 'perHour' })
    expect(stored(files)).toMatchObject({ layerNames: LAYERS, analyze: { goalDays: 3 } })
  })

  it('keeps what the typing test results hold while the renderer rewrites them', async () => {
    const result = (day: number, extra: Record<string, unknown> = {}): TypingTestResult & Record<string, unknown> => ({
      date: `2026-01-0${day}T00:00:00.000Z`, wpm: day, accuracy: 90, wordCount: 10,
      correctChars: 50, incorrectChars: 1, durationSeconds: 15, ...extra,
    })
    const kept = result(1, { name: 'first', mistakes: 'many', newMetric: 3, weakSpotTrainingMode: true })
    const odd = { date: 5 }
    const { files } = storeBackend({
      '0xA': JSON.stringify({ keyboardLayout: 'q', autoAdvance: true, typingTestResults: [kept, odd, result(2)] }),
    })
    const shown = async (): Promise<TypingTestResult[]> =>
      ((await settingsApi.pipetteSettingsGet('0xA'))?.typingTestResults ?? []).map(sanitizeTypingTestResult)
    const save = async (next: TypingTestResult[]): Promise<unknown[]> => {
      await expect(settingsApi.pipetteSettingsPatch('0xA', { typingTestResults: next })).resolves.toEqual({ success: true })
      return stored(files).typingTestResults as unknown[]
    }
    expect((await shown()).map((r) => r.wpm)).toEqual([1, 2])

    await expect(save([result(3), ...await shown()])).resolves.toEqual([result(3), odd, kept, result(2)])

    const renamed = (await shown()).map((r) => (r.wpm === 1 ? { ...r, name: undefined } : r))
    const { name: _name, ...unnamed } = kept
    await expect(save(renamed)).resolves.toEqual([result(3), odd, unnamed, result(2)])

    await expect(save((await shown()).filter((r) => r.wpm !== 1))).resolves.toEqual([result(3), odd, result(2)])
    await expect(save([])).resolves.toEqual([odd])
  })

  it('keeps what a typing test config holds while the user edits it', async () => {
    const config = {
      mode: 'words', wordCount: 30, punctuation: false, numbers: false, newerOption: 5, romajiInput: 'auto',
      romaji: { caseStyle: 'future', guideStyles: ['kunrei', 'newStyle'], guideWordCount: 2, newer: 1 },
      weakSpot: { missThreshold: 7, biasRatio: 0.6, newerKnob: 2 },
    }
    const { files } = storeBackend({ '0xA': JSON.stringify({ keyboardLayout: 'q', autoAdvance: true, typingTestConfig: config }) })
    const shown = async (): Promise<Extract<TypingTestConfig, { mode: 'words' }>> => {
      const prefs = validateIpcPrefs(await settingsApi.pipetteSettingsGet('0xA'), 'q', true, true, 'ansi', 'split', false) as ValidatedPrefs
      return prefs.typingTestConfig as Extract<TypingTestConfig, { mode: 'words' }>
    }
    const save = async (next: TypingTestConfig): Promise<unknown> => {
      await expect(settingsApi.pipetteSettingsPatch('0xA', { typingTestConfig: next as Record<string, unknown> })).resolves.toEqual({ success: true })
      return stored(files).typingTestConfig
    }
    expect(await shown()).toEqual({
      mode: 'words', wordCount: 30, punctuation: false, numbers: false,
      romaji: { guideStyles: ['kunrei'], guideLineCount: 2 }, weakSpot: { biasRatio: 0.6 },
    })

    // Only the older name of the guide setting changes besides the edit.
    const { guideWordCount: _old, ...romaji } = config.romaji
    const edited = { ...config, numbers: true, romaji: { ...romaji, guideLineCount: 2 } }
    await expect(save({ ...await shown(), numbers: true })).resolves.toEqual(edited)

    // The modals leave a key at its default out.
    const { romaji: _romaji, weakSpot: _weakSpot, ...cleared } = await shown()
    await expect(save(cleared)).resolves.toEqual({
      ...edited,
      romaji: { caseStyle: 'future', guideStyles: ['newStyle'], newer: 1 },
      weakSpot: { missThreshold: 7, newerKnob: 2 },
    })
    await expect(save({ ...cleared, romaji: { caseStyle: 'upper' } })).resolves.toMatchObject({
      romaji: { caseStyle: 'upper', guideStyles: ['newStyle'], newer: 1 },
    })
  })

  it('knows every key of a typing test config', () => {
    // A key missing here would stay in the file after the user cleared it;
    // the types make that a compile error.
    type KeysOf<T> = T extends unknown ? keyof T : never
    const known = TYPING_TEST_CONFIG_FIELDS satisfies Record<KeysOf<TypingTestConfig>, unknown>
    expect(known.romaji.fields satisfies Record<keyof RomajiDetailSettings, unknown>).toHaveProperty('caseStyle')
  })

  it('fills a missing required field from the app config and keeps an invalid one', async () => {
    atFixedTime()
    const config = { ...DEFAULT_APP_CONFIG, defaultKeyboardLayout: 'colemak', defaultAutoAdvance: false }
    const { files } = storeBackend({ '0xA': '{}', '0xB': '{"keyboardLayout":5}', '0xC': '[1]' }, config)
    for (const uid of ['0xA', '0xB', '0xC']) await settingsApi.pipetteSettingsPatch(uid, { quickSelect: true })
    expect(files['0xA']).toBe(`{"_rev":1,"keyboardLayout":"colemak","autoAdvance":false,"quickSelect":true,"layerNames":[],"_updatedAt":"${T}"}`)
    expect(files['0xB']).toBe(`{"_rev":1,"keyboardLayout":5,"autoAdvance":false,"quickSelect":true,"layerNames":[],"_updatedAt":"${T}"}`)
    // Holds no settings, so the file written in its place waits for Drive's.
    expect(files['0xC']).toBe('{"_rev":1,"keyboardLayout":"colemak","autoAdvance":false,"layerNames":[],"quickSelect":true,"_afterDamage":{"fields":["quickSelect"],"at":"' + T + '"}}')
  })

  it.each<[string, Parameters<typeof settingsApi.pipetteSettingsPatch>[1]]>([
    ['a null required field', { autoAdvance: null }],
    ['an odd filter', { analyze: { filters: { heatmap: { normalization: 'zScore' as 'absolute' } } } }],
    ['an odd result', { typingTestResults: [{ date: 'x' } as TypingTestResult] }],
  ])('writes nothing for a patch with %s', async (_name, patch) => {
    const { files } = storeBackend({ '0xA': newerFile })
    await expect(settingsApi.pipetteSettingsPatch('0xA', patch)).resolves.toEqual({ success: false, error: 'Error: Invalid prefs' })
    expect(files['0xA']).toBe(newerFile)
  })
})
