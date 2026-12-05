// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from 'vitest'
import type { KeyboardState } from '../../hooks/keyboard-types'
import type { McpApprovalRequest } from '../approval-store'
import { REJECTED, STALE, SWITCHED } from '../run-approved-write'
import { setFingerAssignment, setKeys, setLayerName } from '../tools/keymap-write'
import { listBackups, restoreSnapshot, saveSnapshot } from '../tools/restore'
import type { McpKeyboard, McpKeyboardActions, McpToolContext } from '../tools/context'
import { installApi, keyboardState, NOW, UID, type ApiMock } from './mcp-tools-fixtures'

interface Harness {
  context: McpToolContext
  actions: { [K in keyof McpKeyboardActions]: Mock<McpKeyboardActions[K]> }
  approve: ReturnType<typeof vi.fn>
  clearKeymapHistory: ReturnType<typeof vi.fn>
  order: string[]
  /** Replaces the connected keyboard (null: disconnected). */
  setState: (state: KeyboardState | null) => void
  state: () => KeyboardState | null
}

function harness(initial: KeyboardState = keyboardState(), approved = true): Harness {
  let current: KeyboardState | null = initial
  const order: string[] = []
  const actions = {
    setKeysBulk: vi.fn(async (entries: { layer: number; row: number; col: number; keycode: number }[]) => {
      order.push('write')
      if (!current) return
      const keymap = new Map(current.keymap)
      for (const e of entries) keymap.set(`${e.layer},${e.row},${e.col}`, e.keycode)
      current = { ...current, keymap }
    }),
    setLayerName: vi.fn((layer: number, name: string) => {
      order.push('write')
      if (!current) return
      const layerNames = [...current.layerNames]
      layerNames[layer] = name
      current = { ...current, layerNames }
    }),
    applyVilFile: vi.fn(async () => {
      order.push('write')
      return { ok: true as const }
    }),
    serialize: vi.fn(() => ({
      version: 2, uid: UID, keymap: Object.fromEntries(current?.keymap ?? []), encoderLayout: {}, macros: [],
      layoutOptions: 0, tapDance: [], combo: [], keyOverride: [], altRepeatKey: [], qmkSettings: {}, vialProtocol: 6,
      definition: initial.definition ?? undefined,
    })),
    requestUnlock: vi.fn(() => order.push('unlock')),
    waitForUnlock: vi.fn(async () => {}),
    rejectPendingUnlock: vi.fn(),
  }
  const approve = vi.fn(async (_request: McpApprovalRequest) => {
    order.push('approve')
    return approved
  })
  const clearKeymapHistory = vi.fn(() => order.push('clearHistory'))
  const context: McpToolContext = {
    keyboard: (): McpKeyboard | null => (current ? { state: current, deviceName: 'Test Board USB' } : null),
    now: () => NOW,
    writer: { actions: () => actions, approve, clearKeymapHistory },
  }
  return {
    context, actions: actions as unknown as Harness['actions'], approve, clearKeymapHistory, order,
    setState: (state) => { current = state },
    state: () => current,
  }
}

let api: ApiMock

beforeEach(() => {
  installApi()
  // The mock fills its methods in on first access through window.vialAPI.
  api = window.vialAPI as unknown as ApiMock
  api.mcpBackupSave.mockImplementation(async () => {
    order?.push('backup')
    return { success: true, entry: { id: '100', label: 'MCP: x', savedAt: NOW } }
  })
})

let order: string[] | undefined

afterEach(() => {
  order = undefined
  vi.useRealTimers()
})

function run(h: Harness) {
  order = h.order
  return h
}

describe('set_keys', () => {
  it('shows old and new QMK ids, backs up, writes and clears the editor history', async () => {
    const h = run(harness())
    const result = await setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_Z' }] }, h.context)
    expect(h.approve.mock.calls[0][0]).toEqual({
      tool: 'set_keys', backup: true, keys: [{ layer: 0, row: 0, col: 0, before: 'KC_A', after: 'KC_Z' }],
    })
    expect(h.order).toEqual(['approve', 'backup', 'write', 'clearHistory'])
    expect(result).toMatchObject({ changed: true, backupId: '100' })
    expect(h.state()?.keymap.get('0,0,0')).toBe(0x1d)
    expect(api.mcpBackupSave.mock.calls[0][0]).toBe(UID)
  })

  it('returns changed: false without asking when every key already holds its keycode', async () => {
    const h = run(harness())
    expect(await setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_A' }] }, h.context)).toEqual({ changed: false })
    expect(h.approve).not.toHaveBeenCalled()
    expect(api.mcpBackupSave).not.toHaveBeenCalled()
  })

  it('fails as rejected and writes nothing when the user rejects', async () => {
    const h = run(harness(keyboardState(), false))
    await expect(setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_Z' }] }, h.context)).rejects.toThrow(REJECTED)
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
    expect(api.mcpBackupSave).not.toHaveBeenCalled()
  })

  it('refuses when the key was edited while waiting for approval', async () => {
    const h = run(harness())
    h.approve.mockImplementation(async () => {
      const state = h.state() as KeyboardState
      h.setState({ ...state, keymap: new Map(state.keymap).set('0,0,0', 0x10) })
      return true
    })
    await expect(setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_Z' }] }, h.context)).rejects.toThrow(STALE)
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
  })

  it('refuses when another keyboard is connected after the approval', async () => {
    const h = run(harness())
    h.approve.mockImplementation(async () => {
      h.setState({ ...keyboardState(), uid: '0xOTHER' })
      return true
    })
    await expect(setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_Z' }] }, h.context)).rejects.toThrow(SWITCHED)
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
  })

  it('unlocks a locked keyboard for QK_BOOT after the backup, then writes', async () => {
    const h = run(harness())
    const result = await setKeys({ changes: [{ layer: 1, row: 1, col: 1, keycode: 'QK_BOOT' }] }, h.context)
    expect(h.order).toEqual(['approve', 'backup', 'unlock', 'write', 'clearHistory'])
    expect(result).toMatchObject({ changed: true })
  })

  it('does not unlock for ordinary keycodes', async () => {
    const h = run(harness())
    await setKeys({ changes: [{ layer: 0, row: 0, col: 1, keycode: 'MO(1)' }] }, h.context)
    expect(h.actions.requestUnlock).not.toHaveBeenCalled()
  })

  it('fails when the unlock is cancelled, with nothing written', async () => {
    const h = run(harness())
    h.actions.waitForUnlock.mockRejectedValue(new Error('Unlock cancelled'))
    await expect(setKeys({ changes: [{ layer: 1, row: 1, col: 1, keycode: 'QK_BOOT' }] }, h.context)).rejects.toThrow('cancelled the unlock')
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
  })

  it('stops waiting for the unlock when the keyboard is disconnected', async () => {
    vi.useFakeTimers()
    const h = run(harness())
    h.actions.waitForUnlock.mockReturnValue(new Promise(() => {}))
    const pending = setKeys({ changes: [{ layer: 1, row: 1, col: 1, keycode: 'QK_BOOT' }] }, h.context)
    const failed = expect(pending).rejects.toThrow('disconnected')
    await vi.advanceTimersByTimeAsync(0)
    h.setState(null)
    await vi.advanceTimersByTimeAsync(1000)
    await failed
    expect(h.actions.rejectPendingUnlock).toHaveBeenCalled()
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
  })

  it('does not write when the backup fails', async () => {
    const h = run(harness())
    api.mcpBackupSave.mockResolvedValue({ success: false, error: 'disk full' })
    await expect(setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_Z' }] }, h.context)).rejects.toThrow('disk full')
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
  })

  it.each([
    [{ changes: [] }, 'changes must be a list'],
    [{ changes: [{ layer: 2, row: 0, col: 0, keycode: 'KC_A' }] }, 'layer must be an integer from 0 to 1'],
    [{ changes: [{ layer: 0, row: 0, col: 0, keycode: 'NOT_A_KEY' }] }, 'is not a keycode Pipette knows'],
    [{ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_A' }, { layer: 0, row: 0, col: 0, keycode: 'KC_B' }] }, 'listed twice'],
  ])('refuses %j', async (args, message) => {
    const h = run(harness())
    await expect(setKeys(args, h.context)).rejects.toThrow(message)
  })
})

describe('set_layer_name', () => {
  it('renames after approval without a backup', async () => {
    const h = run(harness())
    const result = await setLayerName({ layer: 1, name: 'Symbols' }, h.context)
    expect(h.approve.mock.calls[0][0]).toMatchObject({ backup: false, sections: [{ title: 'layerNames', changes: [{ label: '1', before: 'Num', after: 'Symbols' }] }] })
    expect(h.actions.setLayerName).toHaveBeenCalledWith(1, 'Symbols')
    expect(api.mcpBackupSave).not.toHaveBeenCalled()
    expect(result).toMatchObject({ changed: true })
  })

  it('does nothing for the same name', async () => {
    const h = run(harness())
    expect(await setLayerName({ layer: 0, name: 'Base' }, h.context)).toEqual({ changed: false })
  })
})

describe('set_finger_assignment', () => {
  it('patches only the finger assignments', async () => {
    api.pipetteSettingsGet.mockResolvedValue({ analyze: { fingerAssignments: { '0,0': 'left-pinky', '0,1': 'left-ring' } } })
    api.pipetteSettingsPatch.mockResolvedValue({ success: true })
    const h = run(harness())
    await setFingerAssignment({ assignments: { '0,0': null, '1,1': 'right-thumb' } }, h.context)
    expect(api.pipetteSettingsPatch).toHaveBeenCalledWith(UID, {
      analyze: { fingerAssignments: { '0,1': 'left-ring', '1,1': 'right-thumb' } },
    })
  })

  it('refuses a finger it does not know', async () => {
    const h = run(harness())
    await expect(setFingerAssignment({ assignments: { '0,0': 'left-toe' } }, h.context)).rejects.toThrow('must be one of')
  })
})

describe('snapshots and backups', () => {
  it('saves a snapshot without approval and explains the snapshot limit', async () => {
    const h = run(harness())
    api.snapshotStoreSave.mockResolvedValue({ success: true, entry: { id: 's1' } })
    expect(await saveSnapshot({ label: 'before MCP' }, h.context)).toEqual({ saved: true, id: 's1', label: 'before MCP' })
    expect(h.approve).not.toHaveBeenCalled()
    api.snapshotStoreSave.mockResolvedValue({ success: false, error: 'max entries reached' })
    await expect(saveSnapshot({ label: 'x' }, h.context)).rejects.toThrow('delete one')
  })

  it('lists backups with the note that they stay on this computer', async () => {
    const h = run(harness())
    api.mcpBackupList.mockResolvedValue({ success: true, entries: [{ id: '1', label: 'MCP: set_keys', savedAt: 1 }] })
    expect(await listBackups({}, h.context)).toMatchObject({ uid: UID, backups: [{ id: '1' }], note: expect.stringContaining('not synced') })
  })

  it('restores a backup: full diff, backup first, always unlock while locked', async () => {
    const h = run(harness())
    const target = { ...h.actions.serialize(), keymap: { ...h.actions.serialize().keymap, '0,0,0': 0x1d }, combo: [{ keys: [4, 5, 0, 0], output: 6 }] }
    api.mcpBackupLoad.mockResolvedValue({ success: true, data: JSON.stringify(target) })
    const result = await restoreSnapshot({ id: '100', source: 'backup' }, h.context)
    const request = h.approve.mock.calls[0][0] as McpApprovalRequest
    expect(request.keys).toEqual([{ layer: 0, row: 0, col: 0, before: 'KC_A', after: 'KC_Z' }])
    expect(request.sections?.map((s) => s.title)).toEqual(['combo'])
    expect(h.order).toEqual(['approve', 'backup', 'unlock', 'write'])
    expect(h.actions.applyVilFile).toHaveBeenCalledWith(target)
    expect(result).toMatchObject({ changed: true, source: 'backup' })
  })

  it('reports a failed restore', async () => {
    const h = run(harness())
    const target = { ...h.actions.serialize(), layoutOptions: 3 }
    api.snapshotStoreLoad.mockResolvedValue({ success: true, data: JSON.stringify(target) })
    h.actions.applyVilFile.mockResolvedValue({ ok: false, rolledBack: true })
    await expect(restoreSnapshot({ id: 's1' }, h.context)).rejects.toThrow('put back')
  })
})
