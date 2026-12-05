// SPDX-License-Identifier: GPL-2.0-or-later
// The MCP set_qmk_setting tool: one QMK setting that the keyboard whose
// keymap Pipette is showing supports, named by qsid (and bit, for a flag sharing its qsid) or by its
// title, checked against the setting's type and range as the QMK settings
// editor (QmkSettings.tsx) offers them. The value is written to the device
// and recorded in useKeyboard's state, as the editor's Save does.
//
// The Tapping Term is where a suggestion of get_tapping_term_analysis
// lands: its approval shows that the value is an estimate from typing
// data, not a safety guarantee.

import type { QmkSettingsField } from '../../../shared/types/protocol'
import { runApprovedWrite } from '../run-approved-write'
import { asArgs, optionalInt, optionalString, type Args } from './args'
import { requireWriter, type McpToolContext } from './context'
import { QMK_SETTINGS_TABS, settingValue } from './device'

/** The QMK setting `TAPPING_TERM`. */
export const TAPPING_TERM_QSID = 7

interface Setting { tab: string; field: QmkSettingsField }

const SETTINGS: readonly Setting[] = QMK_SETTINGS_TABS.flatMap((tab) => tab.fields.map((field) => ({ tab: tab.name, field })))

function describe({ tab, field }: Setting): string {
  return `${tab}/${field.title}${field.type === 'boolean' ? ` (qsid ${field.qsid}, bit ${field.bit ?? 0})` : ` (qsid ${field.qsid})`}`
}

/** The setting the arguments name, among those the keyboard supports. */
function findSetting(args: Args, supported: ReadonlySet<number>): Setting {
  const name = optionalString(args, 'name')
  const qsid = optionalInt(args, 'qsid', 0, 0xffff)
  const bit = optionalInt(args, 'bit', 0, 31)
  if ((name === undefined) === (qsid === undefined)) throw new Error('give either qsid or name')
  const available = SETTINGS.filter((s) => supported.has(s.field.qsid))
  const wanted = name?.trim().toLowerCase()
  const matches = available.filter(({ tab, field }) => {
    if (wanted !== undefined) return field.title.toLowerCase() === wanted || `${tab}/${field.title}`.toLowerCase() === wanted
    return field.qsid === qsid && (bit === undefined || (field.bit ?? 0) === bit)
  })
  if (matches.length === 0) throw new Error(`this keyboard has no such QMK setting (see get_qmk_settings)`)
  if (matches.length > 1) throw new Error(`more than one setting matches: ${matches.map(describe).join('; ')}`)
  return matches[0]
}

/** The raw value with `setting` set to `value`, or an error for a value
 *  outside its type or range. */
function applyValue(raw: number, { field }: Setting, value: unknown): number {
  if (field.type === 'boolean') {
    if (typeof value !== 'boolean') throw new Error(`${field.title} takes true or false`)
    const mask = 2 ** (field.bit ?? 0)
    const isSet = Math.floor(raw / mask) % 2 === 1
    return isSet === value ? raw : raw + (value ? mask : -mask)
  }
  const min = field.min ?? 0
  const max = field.max ?? 2 ** (8 * (field.width ?? 1)) - 1
  if (typeof value !== 'number' || !Number.isInteger(value) || value < min || value > max) {
    throw new Error(`${field.title} takes an integer from ${min} to ${max}`)
  }
  return value
}

function toBytes(value: number, width: number): number[] {
  return Array.from({ length: width }, (_, i) => Math.floor(value / 2 ** (8 * i)) % 256)
}

function shown({ field }: Setting, raw: number): string {
  return field.type === 'boolean' ? String(Math.floor(raw / 2 ** (field.bit ?? 0)) % 2 === 1) : String(raw)
}

export async function setQmkSetting(args: unknown, context: McpToolContext): Promise<unknown> {
  const { keyboard, writer, actions } = requireWriter(context)
  const { state } = keyboard
  const parsed = asArgs(args)
  const setting = findSetting(parsed, state.supportedQsids)
  const { qsid } = setting.field
  const width = setting.field.width ?? 1
  const bytes = state.qmkSettingsValues[String(qsid)]
  if (!bytes) throw new Error(`the value of ${setting.field.title} has not been read from the keyboard yet`)
  const raw = settingValue(bytes, width)
  const next = applyValue(raw, setting, parsed.value)
  const data = toBytes(next, width)
  const read = (values: Record<string, number[]> | undefined) => JSON.stringify(values?.[String(qsid)] ?? null)
  const label = `${setting.tab}/${setting.field.title}`
  return runApprovedWrite({
    context, writer, actions,
    uid: state.uid,
    request: {
      tool: 'set_qmk_setting',
      sections: [{ title: 'qmkSettings', changes: [{ label, before: shown(setting, raw), after: shown(setting, next) }] }],
      backup: true,
      ...(qsid === TAPPING_TERM_QSID ? { caution: 'tappingTerm' as const } : {}),
    },
    hasChanges: next !== raw,
    before: read(state.qmkSettingsValues),
    readBefore: () => read(context.keyboard()?.state.qmkSettingsValues),
    needsUnlock: () => false,
    write: async () => {
      await window.vialAPI.qmkSettingsSet(qsid, data)
      actions.updateQmkSettingsValue(qsid, data)
    },
    summary: { setting: label, qsid, value: setting.field.type === 'boolean' ? parsed.value : next },
  })
}
