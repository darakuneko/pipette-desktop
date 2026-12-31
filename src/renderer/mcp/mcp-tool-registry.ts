// SPDX-License-Identifier: GPL-2.0-or-later
// The tools the page answers for the MCP bridge, by name. The bridge
// (src-tauri/crates/pipette-services/src/mcp/protocol.rs) keeps the same names with each
// tool's kind, read or write, and refuses a name it does not list.

import type { McpResponse } from '../../shared/types/mcp'
import type { McpToolContext, McpToolHandler } from './tools/context'
import {
  getDynamicEntries,
  getEncoders,
  getKeymap,
  getLayoutOptions,
  getLighting,
  getMacros,
  getQmkSettings,
  getStatus,
  listKeyboards,
} from './tools/device'
import {
  getRollover,
  getStreakGoal,
  getTypingProfile,
  getTypingSummary,
  getWeeklyReport,
  getWpmTrend,
} from './tools/analytics-typing'
import {
  getBigramStats,
  getErgonomics,
  getKeyHeatmap,
  getLayerUsage,
  getTappingTermAnalysis,
} from './tools/analytics-keys'
import { compareLayouts } from './tools/analytics-compare'
import { diffSnapshot, listSnapshots } from './tools/snapshots'
import { setFingerAssignment, setKeys, setLayerName } from './tools/keymap-write'
import { listBackups, restoreSnapshot, saveSnapshot } from './tools/restore'
import { setAltRepeatKey, setCombo, setKeyOverride, setTapDance } from './tools/entries-write'
import { setMacro } from './tools/macro-write'
import { setQmkSetting } from './tools/qmk-settings-write'
import { setLighting } from './tools/lighting-write'
import { setEncoder, setLayoutOptions } from './tools/layout-write'
import { exportKeymap, savePracticeText } from './tools/files'

export type { McpToolHandler }

export type McpToolRegistry = Readonly<Record<string, McpToolHandler>>

export const MCP_TOOLS: McpToolRegistry = {
  ping: () => ({ pong: true, appVersion: __APP_VERSION__ }),
  list_keyboards: listKeyboards,
  get_status: getStatus,
  get_keymap: getKeymap,
  get_dynamic_entries: getDynamicEntries,
  get_macros: getMacros,
  get_qmk_settings: getQmkSettings,
  get_lighting: getLighting,
  get_encoders: getEncoders,
  get_layout_options: getLayoutOptions,
  get_typing_summary: getTypingSummary,
  get_wpm_trend: getWpmTrend,
  get_key_heatmap: getKeyHeatmap,
  get_bigram_stats: getBigramStats,
  get_ergonomics: getErgonomics,
  get_layer_usage: getLayerUsage,
  get_tapping_term_analysis: getTappingTermAnalysis,
  get_rollover: getRollover,
  get_typing_profile: getTypingProfile,
  get_weekly_report: getWeeklyReport,
  get_streak_goal: getStreakGoal,
  compare_layouts: compareLayouts,
  list_snapshots: listSnapshots,
  diff_snapshot: diffSnapshot,
  list_backups: listBackups,
  set_keys: setKeys,
  save_snapshot: saveSnapshot,
  restore_snapshot: restoreSnapshot,
  set_layer_name: setLayerName,
  set_finger_assignment: setFingerAssignment,
  set_combo: setCombo,
  set_tap_dance: setTapDance,
  set_key_override: setKeyOverride,
  set_alt_repeat_key: setAltRepeatKey,
  set_macro: setMacro,
  set_qmk_setting: setQmkSetting,
  set_lighting: setLighting,
  set_encoder: setEncoder,
  set_layout_options: setLayoutOptions,
  save_practice_text: savePracticeText,
  export_keymap: exportKeymap,
}

/** Runs `tool` with `args`: its result, or its failure as an error. */
export async function runMcpTool(
  tool: string,
  args: unknown,
  context: McpToolContext,
  tools: McpToolRegistry = MCP_TOOLS,
): Promise<McpResponse> {
  const handler = Object.hasOwn(tools, tool) ? tools[tool] : undefined
  if (!handler) return { error: `unknown tool ${tool}` }
  try {
    return { result: (await handler(args, context)) ?? null }
  } catch (err) {
    return { error: err instanceof Error ? err.message : String(err) }
  }
}
