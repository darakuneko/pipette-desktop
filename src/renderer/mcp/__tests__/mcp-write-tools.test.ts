// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from 'vitest'
import { BulkKeyWriteError, type KeyboardState } from '../../hooks/keyboard-types'
import {
  endMcpApproval,
  requestMcpApproval,
  type McpApprovalOutcome,
  type McpApprovalRequest,
} from '../approval-store'
import { CANCELLED, DISCONNECTED, PAGE_DEADLINE_MS, REJECTED, runApprovedWrite, STALE, SUPERSEDED, SWITCHED, type ApprovedWrite } from '../run-approved-write'
import { MCP_UNLOCK_CLOSE_EVENT } from '../unlock-gate'
import { setFingerAssignment, setKeys, setLayerName } from '../tools/keymap-write'
import { listBackups, restoreSnapshot, saveSnapshot } from '../tools/restore'
import type { McpKeyboard, McpKeyboardActions, McpToolContext } from '../tools/context'
import { SYNC_UNIT_APPLIED_EVENT } from '../../hooks/use-sync-unit-applied'
import { installApi, keyboardState, NOW, UID, type ApiMock } from './mcp-tools-fixtures'

interface Harness {
  context: McpToolContext
  actions: { [K in keyof McpKeyboardActions]: Mock<McpKeyboardActions[K]> }
  approve: ReturnType<typeof vi.fn>
  clearKeymapHistory: ReturnType<typeof vi.fn>
  order: string[]
  /** Replaces the shown keyboard (null: disconnected). */
  setState: (state: KeyboardState | null) => void
  state: () => KeyboardState | null
}

const NO_COMBO = { key1: 0, key2: 0, key3: 0, key4: 0, output: 0 }

function harness(initial: KeyboardState = keyboardState(), outcome: McpApprovalOutcome = 'approved'): Harness {
  let current: KeyboardState | null = initial
  const order: string[] = []
  const actions = {
    setKeysBulk: vi.fn(async (
      entries: { layer: number; row: number; col: number; keycode: number }[],
      options?: { shouldContinue?: () => boolean },
    ) => {
      order.push('write')
      for (const e of entries) {
        if (options?.shouldContinue && !options.shouldContinue()) throw new BulkKeyWriteError(0, new Error('the write was stopped'))
        if (!current) return
        current = { ...current, keymap: new Map(current.keymap).set(`${e.layer},${e.row},${e.col}`, e.keycode) }
      }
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
      layerNames: current?.layerNames ?? [],
      definition: initial.definition ?? undefined,
    })),
    requestUnlock: vi.fn(() => order.push('unlock')),
    waitForUnlock: vi.fn(async () => {}),
    pendingMacroWrites: vi.fn((): Promise<void> | null => null),
    rejectPendingUnlock: vi.fn(),
  }
  const approve = vi.fn(async (_request: McpApprovalRequest, _signal: AbortSignal): Promise<McpApprovalOutcome> => {
    order.push('approve')
    return outcome
  })
  const endApproval = vi.fn(() => order.push('end'))
  const clearKeymapHistory = vi.fn(() => order.push('clearHistory'))
  const context: McpToolContext = {
    keyboard: (): McpKeyboard | null => (current ? { state: current, deviceName: 'Test Board USB' } : null),
    now: () => NOW,
    // Only the keymap writers; mcp-device-write-tools.test.ts covers the others.
    writer: { actions: () => actions as unknown as McpKeyboardActions, approve, endApproval, clearKeymapHistory },
  }
  return {
    context, actions: actions as unknown as Harness['actions'], approve, clearKeymapHistory, order,
    setState: (state) => { current = state },
    state: () => current,
  }
}

/** Sets one key of the shown keyboard, as an edit in the window would. */
function withKey(h: Harness, key: string, keycode: number) {
  const state = h.state() as KeyboardState
  h.setState({ ...state, keymap: new Map(state.keymap).set(key, keycode) })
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
    expect(h.order).toEqual(['approve', 'backup', 'write', 'clearHistory', 'end'])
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
    const h = run(harness(keyboardState(), 'rejected'))
    await expect(setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_Z' }] }, h.context)).rejects.toThrow(REJECTED)
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
    expect(api.mcpBackupSave).not.toHaveBeenCalled()
  })

  it('refuses when the key was edited while waiting for approval', async () => {
    const h = run(harness())
    h.approve.mockImplementation(async () => {
      withKey(h, '0,0,0', 0x10)
      return 'approved' as const
    })
    await expect(setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_Z' }] }, h.context)).rejects.toThrow(STALE)
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
    expect(h.clearKeymapHistory).not.toHaveBeenCalled()
  })

  it('refuses when another keyboard is shown after the approval', async () => {
    const h = run(harness())
    h.approve.mockImplementation(async () => {
      h.setState({ ...keyboardState(), uid: '0xOTHER' })
      return 'approved' as const
    })
    await expect(setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_Z' }] }, h.context)).rejects.toThrow(SWITCHED)
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
    expect(h.clearKeymapHistory).not.toHaveBeenCalled()
  })

  it('unlocks a locked keyboard for QK_BOOT after the backup, then writes', async () => {
    const h = run(harness())
    const result = await setKeys({ changes: [{ layer: 1, row: 1, col: 1, keycode: 'QK_BOOT' }] }, h.context)
    expect(h.order).toEqual(['approve', 'unlock', 'backup', 'write', 'clearHistory', 'end'])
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
    expect(h.clearKeymapHistory).not.toHaveBeenCalled()
  })

  it('stops waiting for the unlock when the keyboard is disconnected', async () => {
    vi.useFakeTimers()
    const h = run(harness())
    h.actions.waitForUnlock.mockReturnValue(new Promise(() => {}))
    const pending = setKeys({ changes: [{ layer: 1, row: 1, col: 1, keycode: 'QK_BOOT' }] }, h.context)
    const failed = expect(pending).rejects.toThrow('the keyboard shown in Pipette changed while the write waited for the unlock')
    await vi.advanceTimersByTimeAsync(0)
    h.setState(null)
    await vi.advanceTimersByTimeAsync(1000)
    await failed
    expect(h.actions.rejectPendingUnlock).toHaveBeenCalled()
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
    expect(h.clearKeymapHistory).not.toHaveBeenCalled()
  })

  it('stops waiting for the unlock when the bridge cancels, closing the dialog', async () => {
    const h = run(harness())
    const controller = new AbortController()
    const closed = vi.fn()
    window.addEventListener(MCP_UNLOCK_CLOSE_EVENT, closed)
    h.actions.waitForUnlock.mockReturnValue(new Promise(() => {}))
    h.actions.requestUnlock.mockImplementation(() => {
      h.order.push('unlock')
      controller.abort()
    })
    await expect(setKeys({ changes: [{ layer: 1, row: 1, col: 1, keycode: 'QK_BOOT' }] }, { ...h.context, signal: controller.signal }))
      .rejects.toThrow('the unlock was cancelled')
    window.removeEventListener(MCP_UNLOCK_CLOSE_EVENT, closed)
    expect(closed).toHaveBeenCalled()
    expect(h.actions.rejectPendingUnlock).toHaveBeenCalled()
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
    expect(h.clearKeymapHistory).not.toHaveBeenCalled()
    expect(h.order.at(-1)).toBe('end')
  })

  it('gives up on its own before the bridge does', async () => {
    vi.useFakeTimers()
    const h = run(harness())
    h.approve.mockImplementation((_request, signal) => new Promise((resolve) => {
      signal.addEventListener('abort', () => resolve('cancelled'))
    }))
    const pending = setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_Z' }] }, h.context)
    const failed = expect(pending).rejects.toThrow(CANCELLED)
    await vi.advanceTimersByTimeAsync(PAGE_DEADLINE_MS)
    await failed
    expect(PAGE_DEADLINE_MS).toBeLessThan(5 * 60 * 1000)
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
    expect(h.clearKeymapHistory).not.toHaveBeenCalled()
  })

  it.each([
    ['superseded', SUPERSEDED],
    ['disconnected', DISCONNECTED],
    ['cancelled', CANCELLED],
  ] as const)('reports an approval that ended %s', async (outcome, message) => {
    const h = run(harness(keyboardState(), outcome))
    await expect(setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_Z' }] }, h.context)).rejects.toThrow(message)
  })

  it('runs one write at a time', async () => {
    const h = run(harness())
    let release!: () => void
    h.approve.mockImplementationOnce(async () => {
      h.order.push('approve')
      await new Promise<void>((resolve) => { release = resolve })
      return 'approved'
    })
    const first = setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_Z' }] }, h.context)
    const second = setKeys({ changes: [{ layer: 0, row: 0, col: 1, keycode: 'KC_Y' }] }, h.context)
    await vi.waitFor(() => expect(h.approve).toHaveBeenCalledTimes(1))
    await new Promise((resolve) => setTimeout(resolve, 10))
    expect(h.approve).toHaveBeenCalledTimes(1)
    release()
    await Promise.all([first, second])
    expect(h.order.filter((step) => step === 'approve' || step === 'end')).toEqual(['approve', 'end', 'approve', 'end'])
  })

  it('stops between keys when another keyboard is shown', async () => {
    const h = run(harness())
    h.actions.setKeysBulk.mockImplementation(async (_entries, options) => {
      h.setState({ ...keyboardState(), uid: '0xOTHER' })
      if (options?.shouldContinue && !options.shouldContinue()) throw new BulkKeyWriteError(0, new Error('the write was stopped'))
    })
    await expect(setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_Z' }] }, h.context)).rejects.toThrow('only 0 of 1 keys were written')
    expect(h.clearKeymapHistory).toHaveBeenCalled()
  })

  it('does not write when the backup fails', async () => {
    const h = run(harness())
    api.mcpBackupSave.mockResolvedValue({ success: false, error: 'disk full' })
    await expect(setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_Z' }] }, h.context)).rejects.toThrow('disk full')
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
    expect(h.clearKeymapHistory).not.toHaveBeenCalled()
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

describe('an auto-approved write', () => {
  /** The harness asking through the real store with auto-approve on. */
  function autoHarness(afterApproval: (h: Harness) => void = () => {}) {
    const h = run(harness())
    h.approve.mockImplementation(async (request: McpApprovalRequest, signal: AbortSignal) => {
      h.order.push('approve')
      const outcome = await requestMcpApproval(request, signal, true)
      afterApproval(h)
      return outcome
    })
    h.context.writer!.endApproval = () => {
      h.order.push('end')
      endMcpApproval()
    }
    return h
  }
  const change = { changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_Z' }] }
  const boot = { changes: [{ layer: 1, row: 1, col: 1, keycode: 'QK_BOOT' }] }

  it('saves the backup and writes', async () => {
    const h = autoHarness()
    await expect(setKeys(change, h.context)).resolves.toMatchObject({ changed: true, backupId: '100' })
    expect(h.order).toEqual(['approve', 'backup', 'write', 'clearHistory', 'end'])
  })

  it('refuses a value that changed, and writes nothing', async () => {
    const h = autoHarness((h) => withKey(h, '0,0,0', 0x10))
    await expect(setKeys(change, h.context)).rejects.toThrow(STALE)
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
    expect(api.mcpBackupSave).not.toHaveBeenCalled()
  })

  it('refuses another keyboard, and writes nothing', async () => {
    const h = autoHarness((h) => h.setState({ ...keyboardState(), uid: '0xOTHER' }))
    await expect(setKeys(change, h.context)).rejects.toThrow(SWITCHED)
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
  })

  it('waits for the unlock before a write that needs it', async () => {
    const h = autoHarness()
    await expect(setKeys(boot, h.context)).resolves.toMatchObject({ changed: true })
    expect(h.order.indexOf('unlock')).toBeLessThan(h.order.indexOf('write'))
    expect(h.actions.requestUnlock).toHaveBeenCalledTimes(1)
  })

  it('waits while an unlock is in progress, when the firmware ignores writes', async () => {
    const h = autoHarness()
    api.getUnlockStatus.mockResolvedValue({ unlocked: false, inProgress: true, keys: [] })
    let unlock!: () => void
    h.actions.waitForUnlock.mockReturnValue(new Promise<void>((resolve) => { unlock = resolve }))
    const pending = setKeys(change, h.context)
    await vi.waitFor(() => expect(h.actions.requestUnlock).toHaveBeenCalledTimes(1))
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
    unlock()
    await expect(pending).resolves.toMatchObject({ changed: true })
  })

  it('writes nothing when the unlock status cannot be read', async () => {
    const h = autoHarness()
    api.getUnlockStatus.mockRejectedValue(new Error('hid'))
    await expect(setKeys(change, h.context)).rejects.toThrow('hid')
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
  })

  it('compares only after a macro save still running has finished and rendered', async () => {
    const h = autoHarness()
    let saved!: () => void
    // A second save is queued behind the first.
    h.actions.pendingMacroWrites
      .mockReturnValueOnce(Promise.resolve())
      .mockReturnValueOnce(new Promise<void>((resolve) => { saved = resolve }))
    h.context.rendered = async () => {
      if (h.actions.pendingMacroWrites.mock.calls.length === 2) withKey(h, '0,0,0', 0x10)
    }
    const pending = setKeys(change, h.context)
    const refused = expect(pending).rejects.toThrow(STALE)
    await vi.waitFor(() => expect(h.actions.pendingMacroWrites).toHaveBeenCalledTimes(2))
    saved()
    await refused
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
  })
})

describe('a value changed after the request was made', () => {
  // Each tool reads the shown keyboard when it is called; the change below
  // lands while its write still waits for its turn in the queue.
  it('set_keys refuses without asking', async () => {
    const h = run(harness())
    const pending = setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_Z' }] }, h.context)
    withKey(h, '0,0,0', 0x10)
    await expect(pending).rejects.toThrow(STALE)
    expect(h.approve).not.toHaveBeenCalled()
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
    expect(api.mcpBackupSave).not.toHaveBeenCalled()
  })

  it('set_keys refuses a request that changed nothing when it was made', async () => {
    const h = run(harness())
    const pending = setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_A' }] }, h.context)
    withKey(h, '0,0,0', 0x10)
    await expect(pending).rejects.toThrow(STALE)
    expect(h.approve).not.toHaveBeenCalled()
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
  })

  it('set_layer_name refuses without asking, also for a request that changed nothing', async () => {
    for (const name of ['Symbols', 'Num']) {
      const h = run(harness())
      const pending = setLayerName({ layer: 1, name }, h.context)
      const state = h.state() as KeyboardState
      h.setState({ ...state, layerNames: ['Base', 'Other'] })
      await expect(pending).rejects.toThrow(STALE)
      expect(h.approve).not.toHaveBeenCalled()
      expect(h.actions.setLayerName).not.toHaveBeenCalled()
    }
  })

  it('set_keys refuses when only a listed key that already held its keycode moved', async () => {
    const h = run(harness())
    const pending = setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_Z' }, { layer: 0, row: 0, col: 1, keycode: 'KC_B' }] }, h.context)
    withKey(h, '0,0,1', 0x10)
    await expect(pending).rejects.toThrow(STALE)
    expect(h.approve).not.toHaveBeenCalled()
    expect(h.actions.setKeysBulk).not.toHaveBeenCalled()
  })

  it('reports a request that changes nothing but is cancelled by its turn as cancelled', async () => {
    const h = run(harness())
    const controller = new AbortController()
    const pending = setLayerName({ layer: 0, name: 'Base' }, { ...h.context, signal: controller.signal })
    controller.abort()
    await expect(pending).rejects.toThrow(CANCELLED)
    expect(h.approve).not.toHaveBeenCalled()
  })

  it('reports a keyboard switched during the read at its turn as switched, without asking', async () => {
    const h = run(harness())
    api.pipetteSettingsGet.mockResolvedValueOnce({}).mockImplementationOnce(async () => {
      h.setState({ ...keyboardState(), uid: '0xOTHER' })
      return { analyze: { fingerAssignments: { '0,1': 'left-ring' } } }
    })
    await expect(setFingerAssignment({ assignments: { '0,0': 'left-pinky' } }, h.context)).rejects.toThrow(SWITCHED)
    expect(h.approve).not.toHaveBeenCalled()
    expect(api.pipetteSettingsPatch).not.toHaveBeenCalled()
  })

  it('reports a keyboard switched or disconnected before its turn as switched, without asking', async () => {
    for (const next of [{ ...keyboardState(), uid: '0xOTHER' }, null]) {
      const h = run(harness())
      const pending = setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_Z' }] }, h.context)
      h.setState(next)
      await expect(pending).rejects.toThrow(SWITCHED)
      expect(h.approve).not.toHaveBeenCalled()
    }
  })

  it('restore_snapshot refuses when an earlier write changes the keyboard first', async () => {
    const h = run(harness())
    const target = { ...h.actions.serialize(), layoutOptions: 3 }
    api.snapshotStoreLoad.mockResolvedValue({ success: true, data: JSON.stringify(target) })
    let release!: () => void
    h.approve.mockImplementationOnce(async () => {
      await new Promise<void>((resolve) => { release = resolve })
      return 'approved'
    })
    const first = setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_Z' }] }, h.context)
    await vi.waitFor(() => expect(h.approve).toHaveBeenCalledTimes(1))
    h.actions.serialize.mockClear()
    const restore = restoreSnapshot({ id: 's1' }, h.context)
    await vi.waitFor(() => expect(h.actions.serialize).toHaveBeenCalled())
    release()
    await expect(first).resolves.toMatchObject({ changed: true })
    await expect(restore).rejects.toThrow(STALE)
    expect(h.approve).toHaveBeenCalledTimes(1)
    expect(h.actions.applyVilFile).not.toHaveBeenCalled()
  })
})

describe('runApprovedWrite clearsKeymapHistory', () => {
  function approvedWrite(h: Harness, overrides: Partial<ApprovedWrite> = {}): ApprovedWrite {
    return {
      context: h.context,
      writer: h.context.writer!,
      actions: h.actions as unknown as McpKeyboardActions,
      uid: UID,
      request: { tool: 'set_keys', keys: [], backup: false },
      hasChanges: true,
      before: 'same',
      readBefore: () => 'same',
      needsUnlock: () => false,
      write: async () => { h.order.push('write') },
      summary: {},
      clearsKeymapHistory: true,
      ...overrides,
    }
  }

  it('clears the history after the write, before the modal closes', async () => {
    const h = run(harness())
    await runApprovedWrite(approvedWrite(h))
    expect(h.order).toEqual(['approve', 'write', 'clearHistory', 'end'])
  })

  it('clears the history when the write throws', async () => {
    const h = run(harness())
    await expect(runApprovedWrite(approvedWrite(h, { write: async () => { throw new Error('device gone') } }))).rejects.toThrow('device gone')
    expect(h.order).toEqual(['approve', 'clearHistory', 'end'])
  })

  it('keeps the history without the flag, for a request with no change and for a rejected one', async () => {
    const plain = run(harness())
    await runApprovedWrite(approvedWrite(plain, { clearsKeymapHistory: undefined }))
    expect(plain.order).toContain('write')
    expect(plain.clearKeymapHistory).not.toHaveBeenCalled()
    const same = run(harness())
    expect(await runApprovedWrite(approvedWrite(same, { hasChanges: false }))).toEqual({ changed: false })
    expect(same.clearKeymapHistory).not.toHaveBeenCalled()
    const rejected = run(harness(keyboardState(), 'rejected'))
    await expect(runApprovedWrite(approvedWrite(rejected))).rejects.toThrow(REJECTED)
    expect(rejected.order).not.toContain('write')
    expect(rejected.clearKeymapHistory).not.toHaveBeenCalled()
  })
})

describe('set_layer_name', () => {
  it('renames after approval without a backup', async () => {
    const h = run(harness())
    api.pipetteSettingsGet.mockImplementation(async () => ({ layerNames: h.state()?.layerNames }))
    const result = await setLayerName({ layer: 1, name: 'Symbols' }, h.context)
    expect(h.approve.mock.calls[0][0]).toMatchObject({ backup: false, sections: [{ title: 'layerNames', changes: [{ label: '1', before: 'Num', after: 'Symbols' }] }] })
    expect(h.actions.setLayerName).toHaveBeenCalledWith(1, 'Symbols')
    expect(api.mcpBackupSave).not.toHaveBeenCalled()
    expect(result).toMatchObject({ changed: true })
  })

  it('fails when the name does not reach the settings file', async () => {
    vi.useFakeTimers()
    const h = run(harness())
    api.pipetteSettingsGet.mockResolvedValue({ layerNames: ['Base', 'Num'] })
    const pending = setLayerName({ layer: 1, name: 'Symbols' }, h.context)
    const failed = expect(pending).rejects.toThrow('could not be confirmed saved')
    await vi.advanceTimersByTimeAsync(6000)
    await failed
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

  it('tells the open settings readers to read again', async () => {
    api.pipetteSettingsGet.mockResolvedValue({})
    api.pipetteSettingsPatch.mockResolvedValue({ success: true })
    const applied = vi.fn()
    window.addEventListener(SYNC_UNIT_APPLIED_EVENT, applied)
    const h = run(harness())
    await setFingerAssignment({ assignments: { '0,0': 'left-pinky' } }, h.context)
    window.removeEventListener(SYNC_UNIT_APPLIED_EVENT, applied)
    expect((applied.mock.calls[0][0] as CustomEvent).detail).toEqual({ syncUnit: `keyboards/${UID}/settings` })
  })

  it('does not save after the bridge cancels during the last check', async () => {
    const controller = new AbortController()
    let reads = 0
    api.pipetteSettingsGet.mockImplementation(async () => {
      reads++
      // The tool's read, the check when its turn comes, and the two checks
      // after the approval.
      if (reads === 4) controller.abort()
      return {}
    })
    const h = run(harness())
    await expect(setFingerAssignment({ assignments: { '0,0': 'left-pinky' } }, { ...h.context, signal: controller.signal }))
      .rejects.toThrow(CANCELLED)
    expect(api.pipetteSettingsPatch).not.toHaveBeenCalled()
  })

  it('finishes a started write when the bridge cancels during it', async () => {
    const controller = new AbortController()
    const h = run(harness())
    h.actions.setKeysBulk.mockImplementation(async (_entries, options) => {
      controller.abort()
      expect(options?.shouldContinue?.()).toBe(true)
    })
    await expect(setKeys({ changes: [{ layer: 0, row: 0, col: 0, keycode: 'KC_Z' }] }, { ...h.context, signal: controller.signal }))
      .resolves.toMatchObject({ changed: true })
  })

  it('compares later reads with the read the change was built from', async () => {
    api.pipetteSettingsGet.mockResolvedValueOnce({}).mockResolvedValue({ analyze: { fingerAssignments: { '0,1': 'left-ring' } } })
    const h = run(harness())
    await expect(setFingerAssignment({ assignments: { '0,0': 'left-pinky' } }, h.context)).rejects.toThrow(STALE)
    expect(api.pipetteSettingsPatch).not.toHaveBeenCalled()
  })

  it('refuses a position that is not a key of the layout', async () => {
    const h = run(harness())
    const state = keyboardState()
    h.setState({ ...state, layout: { keys: state.layout?.keys.slice(0, 3) ?? [] } })
    await expect(setFingerAssignment({ assignments: { '1,1': 'left-pinky' } }, h.context)).rejects.toThrow('not the "row,col" of a key')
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
    const h = run(harness({ ...keyboardState(), comboEntries: [NO_COMBO] }))
    const target = { ...h.actions.serialize(), keymap: { ...h.actions.serialize().keymap, '0,0,0': 0x1d }, combo: [{ keys: [4, 5, 0, 0], output: 6 }] }
    api.mcpBackupLoad.mockResolvedValue({ success: true, data: JSON.stringify(target) })
    const result = await restoreSnapshot({ id: '100', source: 'backup' }, h.context)
    const request = h.approve.mock.calls[0][0] as McpApprovalRequest
    expect(request.keys).toEqual([{ layer: 0, row: 0, col: 0, before: 'KC_A', after: 'KC_Z' }])
    expect(request.sections?.map((s) => s.title)).toEqual(['combo'])
    expect(h.order).toEqual(['approve', 'unlock', 'backup', 'write', 'end'])
    expect(h.actions.applyVilFile).toHaveBeenCalledWith(target)
    expect(result).toMatchObject({ changed: true, source: 'backup' })
  })

  it('asks for approval with the macros that the restore writes', async () => {
    const h = run(harness({ ...keyboardState(), macroBufferSize: 16 }))
    const vil = { ...h.actions.serialize(), macros: [1, 1, 4, 0], macroJson: [[['tap', 'KC_A']]] }
    h.actions.serialize.mockReturnValue(vil)
    // KC_NO stands for a key whose name was lost; the bytes have KC_B.
    const target = { ...vil, macros: [1, 1, 5, 0], macroJson: [[['tap', 'KC_NO']]] }
    api.snapshotStoreLoad.mockResolvedValue({ success: true, data: JSON.stringify(target) })
    await restoreSnapshot({ id: 's1' }, h.context)
    expect((h.approve.mock.calls[0][0] as McpApprovalRequest).sections).toEqual([
      { title: 'macros', changes: [{ label: '0', before: '[["tap","KC_A"]]', after: '[["tap","KC_B"]]' }] },
    ])
  })

  it('asks for approval with the keys of a snapshot of another Vial protocol', async () => {
    const h = run(harness())
    const current = h.actions.serialize()
    const target = { ...current, vialProtocol: 5, keymap: { ...current.keymap, '0,0,0': 0xf0 } }
    h.context.keyboard()!.state.vialProtocol = 6
    api.snapshotStoreLoad.mockResolvedValue({ success: true, data: JSON.stringify(target) })
    await restoreSnapshot({ id: 's1' }, h.context)
    expect((h.approve.mock.calls[0][0] as McpApprovalRequest).keys).toContainEqual({ layer: 0, row: 0, col: 0, before: 'KC_A', after: 'KC_MS_U' })
  })

  it('asks for approval only with what the keyboard has room for, and with the macros it clears', async () => {
    const h = run(harness({ ...keyboardState(), macroCount: 2, macroBufferSize: 16, comboEntries: [NO_COMBO] }))
    const vil = { ...h.actions.serialize(), macros: [0x41, 0, 0x42, 0], macroJson: [[['text', 'A']], [['text', 'B']]] }
    h.actions.serialize.mockReturnValue(vil)
    const combo = { ...NO_COMBO, output: 6 }
    const target = { ...vil, macros: [0x41, 0], macroJson: [[['text', 'A']]], combo: [combo, combo], layerNames: undefined }
    api.snapshotStoreLoad.mockResolvedValue({ success: true, data: JSON.stringify(target) })
    await restoreSnapshot({ id: 's1' }, h.context)
    expect((h.approve.mock.calls[0][0] as McpApprovalRequest).sections).toEqual([
      { title: 'combo', changes: [{ label: '0', before: '', after: JSON.stringify(combo) }] },
      { title: 'macros', changes: [{ label: '1', before: '[["text","B"]]', after: '[]' }] },
    ])
  })

  it('asks for nothing when a snapshot holds the same macros in a longer buffer', async () => {
    const h = run(harness({ ...keyboardState(), macroCount: 3, macroBufferSize: 4 }))
    const vil = { ...h.actions.serialize(), macros: [0x41, 0], macroJson: [[['text', 'A']]] }
    h.actions.serialize.mockReturnValue(vil)
    api.snapshotStoreLoad.mockResolvedValue({ success: true, data: JSON.stringify({ ...vil, macros: [0x41, 0, 0, 0], macroJson: [[['text', 'A']], [], []] }) })
    expect(await restoreSnapshot({ id: 's1' }, h.context)).toMatchObject({ changed: false })
    expect(h.approve).not.toHaveBeenCalled()
  })

  it('refuses macros that do not fit without asking for approval', async () => {
    const h = run(harness({ ...keyboardState(), macroBufferSize: 4 }))
    const target = { ...h.actions.serialize(), macros: [0x41, 0x41, 0x41, 0x41, 0] }
    api.snapshotStoreLoad.mockResolvedValue({ success: true, data: JSON.stringify(target) })
    await expect(restoreSnapshot({ id: 's1' }, h.context)).rejects.toThrow('do not fit in the 4 bytes')
    expect(h.approve).not.toHaveBeenCalled()
    expect(h.actions.applyVilFile).not.toHaveBeenCalled()
  })

  it('restores layer names alone', async () => {
    const h = run(harness())
    const target = { ...h.actions.serialize(), layerNames: ['Base', 'Nav'] }
    api.snapshotStoreLoad.mockResolvedValue({ success: true, data: JSON.stringify(target) })
    const result = await restoreSnapshot({ id: 's1' }, h.context)
    expect((h.approve.mock.calls[0][0] as McpApprovalRequest).sections).toEqual([
      { title: 'layerNames', changes: [{ label: '1', before: 'Num', after: 'Nav' }] },
    ])
    expect(result).toMatchObject({ changed: true })
  })

  it('reports a failed restore', async () => {
    const h = run(harness())
    const target = { ...h.actions.serialize(), layoutOptions: 3 }
    api.snapshotStoreLoad.mockResolvedValue({ success: true, data: JSON.stringify(target) })
    h.actions.applyVilFile.mockResolvedValue({ ok: false, rolledBack: true })
    await expect(restoreSnapshot({ id: 's1' }, h.context)).rejects.toThrow('put back')
  })

  it('reports a failed restore that could not be rolled back', async () => {
    const h = run(harness())
    const target = { ...h.actions.serialize(), layoutOptions: 3 }
    api.snapshotStoreLoad.mockResolvedValue({ success: true, data: JSON.stringify(target) })
    h.actions.applyVilFile.mockResolvedValue({ ok: false, rolledBack: false })
    await expect(restoreSnapshot({ id: 's1' }, h.context))
      .rejects.toThrow('the restore failed part way; the keyboard may be partly changed (see list_backups)')
  })
})
