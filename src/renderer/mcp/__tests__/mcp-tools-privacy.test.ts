// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom
// Every MCP tool answers with aggregates only: no app names, typing-test
// materials, run ids, sessions one by one or raw keystrokes, and none of
// the channels that carry them is called.

import { beforeEach, describe, expect, it } from 'vitest'
import { MCP_TOOLS, runMcpTool } from '../mcp-tool-registry'
import {
  FORBIDDEN_API,
  installApi,
  SECRET_APP,
  SECRET_RUN,
  SECRET_SESSION,
  testContext,
  type ApiMock,
} from './mcp-tools-fixtures'

/** Keys no output may carry at any depth. */
const FORBIDDEN_KEYS = new Set([
  'app', 'apps', 'appName', 'appScopes', 'typingTestScopes', 'runId', 'runIds', 'runIdScopes',
  'sessionId', 'startMs', 'endMs', 'keystrokeLog', 'events', 'typingTestResults',
])

/** The write tools need a keyboard writer and the user's approval; their
 *  answers are covered in mcp-write-tools.test.ts and
 *  mcp-device-write-tools.test.ts. */
const WRITE_TOOLS = new Set([
  'set_keys', 'save_snapshot', 'restore_snapshot', 'set_layer_name', 'set_finger_assignment',
  'set_combo', 'set_tap_dance', 'set_key_override', 'set_alt_repeat_key', 'set_macro', 'set_qmk_setting',
  'set_lighting', 'set_encoder', 'set_layout_options', 'save_practice_text', 'export_keymap',
])

/** Example arguments for the tools that need some. */
const ARGS: Record<string, unknown> = {
  diff_snapshot: { id: 's1' },
  compare_layouts: { changes: [{ row: 0, col: 0, keycode: 'KC_B' }, { row: 0, col: 1, keycode: 'KC_A' }] },
}

function forbiddenKeys(value: unknown, path = '$'): string[] {
  if (Array.isArray(value)) return value.flatMap((v, i) => forbiddenKeys(v, `${path}[${i}]`))
  if (value === null || typeof value !== 'object') return []
  return Object.entries(value).flatMap(([k, v]) => [
    ...(FORBIDDEN_KEYS.has(k) ? [`${path}.${k}`] : []),
    ...forbiddenKeys(v, `${path}.${k}`),
  ])
}

let api: ApiMock
beforeEach(() => {
  api = installApi()
})

describe('MCP tool privacy', () => {
  for (const tool of Object.keys(MCP_TOOLS).filter((name) => !WRITE_TOOLS.has(name))) {
    it(`${tool} returns aggregates only`, async () => {
      const response = await runMcpTool(tool, ARGS[tool] ?? {}, testContext())
      expect(response).not.toHaveProperty('error')
      const text = JSON.stringify(response)
      for (const marker of [SECRET_APP, SECRET_RUN, SECRET_SESSION]) expect(text).not.toContain(marker)
      expect(forbiddenKeys(response)).toEqual([])
      for (const name of FORBIDDEN_API) expect(api[name]).toBeUndefined()
      // The app / typing-test / run filters stay empty on every call.
      for (const [name, mock] of Object.entries(api)) {
        for (const call of mock.mock.calls) {
          for (const arg of call) {
            if (Array.isArray(arg) && arg.every((a) => typeof a === 'string')) {
              expect(arg, `${name} got a filter`).toEqual([])
            }
          }
        }
      }
    })
  }
})
