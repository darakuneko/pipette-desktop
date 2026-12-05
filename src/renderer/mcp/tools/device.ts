// SPDX-License-Identifier: GPL-2.0-or-later
// MCP read tools for the connected keyboard: its status, keymap, dynamic
// entries, macros, QMK settings, lighting, encoders and layout options,
// read from the state App's useKeyboard holds (no extra device round
// trips). Keycodes come out as QMK ids under the device's own protocol.

import settingsDefs from '../../../shared/qmk-settings-defs.json'
import { serialize } from '../../../shared/keycodes/keycodes'
import { decodeLayoutOptions } from '../../../shared/kle/layout-options'
import { QMK_RGBLIGHT_EFFECTS, VIALRGB_EFFECTS } from '../../../shared/constants/lighting'
import type { QmkSettingsTab } from '../../../shared/types/protocol'
import { filterVisibleKeys, repositionLayoutKeys } from '../../../shared/kle/filter-keys'
import { splitMacroBuffer, deserializeMacro, macroActionsToJson } from '../../../shared/macro'
import { buildKeymapSnapshot } from '../../components/analyze/keymap-snapshot-builder'
import { asArgs, optionalInt, round } from './args'
import { requireKeyboard, type McpToolContext } from './context'

export async function listKeyboards(): Promise<unknown> {
  const keyboards = await window.vialAPI.typingAnalyticsListKeyboards()
  return { keyboards: keyboards.map((k) => ({ uid: k.uid, name: k.productName })) }
}

export function getStatus(_args: unknown, context: McpToolContext): unknown {
  const keyboard = context.keyboard()
  if (!keyboard) return { connected: false }
  const { state } = keyboard
  return {
    connected: true,
    name: state.definition?.name ?? keyboard.deviceName,
    deviceName: keyboard.deviceName,
    uid: state.uid,
    vialProtocol: state.vialProtocol,
    viaProtocol: state.viaProtocol,
    layers: state.layers,
    matrix: { rows: state.rows, cols: state.cols },
    // `null` while the device has not answered the lock query.
    locked: state.unlockStatusKnown ? !state.unlockStatus.unlocked : null,
  }
}

export function getKeymap(args: unknown, context: McpToolContext): unknown {
  const onlyLayer = optionalInt(asArgs(args), 'layer', 0, 31)
  const { state } = requireKeyboard(context)
  const snapshot = buildKeymapSnapshot(state)
  if (!snapshot) throw new Error('The keyboard has no keymap loaded yet.')
  if (onlyLayer !== undefined && onlyLayer >= snapshot.layers) {
    throw new Error(`layer must be below ${snapshot.layers}`)
  }
  // As the keymap editor draws them (KeyboardWidget.tsx): each chosen
  // layout option moved to its block's place, the others and decals left
  // out. Encoders have no keymap position.
  const labels = state.definition?.layouts?.labels
  const options = labels ? decodeLayoutOptions(state.layoutOptions, labels) : new Map<number, number>()
  const keys = filterVisibleKeys(repositionLayoutKeys(state.layout?.keys ?? [], options), options)
    .filter((key) => key.encoderIdx < 0)
  const layerIndexes = onlyLayer === undefined
    ? Array.from({ length: snapshot.layers }, (_, i) => i)
    : [onlyLayer]
  return {
    uid: state.uid,
    layerCount: snapshot.layers,
    layerNames: state.layerNames,
    keys: keys.map((k) => ({ row: k.row, col: k.col, x: round(k.x, 2), y: round(k.y, 2), w: round(k.width, 2) })),
    layers: layerIndexes.map((layer) => ({
      layer,
      keycodes: keys.map((k) => snapshot.keymap[layer]?.[k.row]?.[k.col] ?? 'KC_NO'),
    })),
  }
}

export function getDynamicEntries(_args: unknown, context: McpToolContext): unknown {
  const { state } = requireKeyboard(context)
  return {
    counts: {
      tapDance: state.dynamicCounts.tapDance,
      combo: state.dynamicCounts.combo,
      keyOverride: state.dynamicCounts.keyOverride,
      altRepeatKey: state.dynamicCounts.altRepeatKey,
    },
    tapDance: state.tapDanceEntries.map((e, index) => ({
      index,
      onTap: serialize(e.onTap),
      onHold: serialize(e.onHold),
      onDoubleTap: serialize(e.onDoubleTap),
      onTapHold: serialize(e.onTapHold),
      tappingTerm: e.tappingTerm,
    })),
    combo: state.comboEntries.map((e, index) => ({
      index,
      keys: [e.key1, e.key2, e.key3, e.key4].filter((k) => k !== 0).map(serialize),
      output: serialize(e.output),
    })),
    keyOverride: state.keyOverrideEntries.map((e, index) => ({
      index,
      enabled: e.enabled,
      triggerKey: serialize(e.triggerKey),
      replacementKey: serialize(e.replacementKey),
      layers: e.layers,
      triggerMods: e.triggerMods,
      negativeMods: e.negativeMods,
      suppressedMods: e.suppressedMods,
      options: e.options,
    })),
    altRepeatKey: state.altRepeatKeyEntries.map((e, index) => ({
      index,
      enabled: e.enabled,
      lastKey: serialize(e.lastKey),
      altKey: serialize(e.altKey),
      allowedMods: e.allowedMods,
      options: e.options,
    })),
  }
}

/** Macros in the `.vil` text form: per macro a list of actions,
 *  `["text", "…"]`, `["tap"|"down"|"up", "KC_…", …]` or `["delay", ms]`. */
export function getMacros(_args: unknown, context: McpToolContext): unknown {
  const { state } = requireKeyboard(context)
  const parsed = state.parsedMacros
    ?? splitMacroBuffer(state.macroBuffer, state.macroCount).map((m) => deserializeMacro(m, state.vialProtocol))
  const macros = parsed.map((actions) => JSON.parse(macroActionsToJson(actions)) as unknown[])
  return {
    count: state.macroCount,
    bufferSize: state.macroBufferSize,
    macros: macros.map((actions, index) => ({ index, actions })),
  }
}

const QMK_SETTINGS_TABS = (settingsDefs as { tabs: QmkSettingsTab[] }).tabs

/** The little-endian value of a setting's bytes. */
function settingValue(bytes: readonly number[], width: number): number {
  let value = 0
  for (let i = 0; i < width && i < bytes.length; i++) value += (bytes[i] & 0xff) * 2 ** (8 * i)
  return value
}

export function getQmkSettings(_args: unknown, context: McpToolContext): unknown {
  const { state } = requireKeyboard(context)
  const settings: unknown[] = []
  for (const tab of QMK_SETTINGS_TABS) {
    for (const field of tab.fields) {
      if (!state.supportedQsids.has(field.qsid)) continue
      const bytes = state.qmkSettingsValues[String(field.qsid)]
      if (!bytes) continue
      const raw = settingValue(bytes, field.width ?? 1)
      settings.push({
        tab: tab.name,
        title: field.title,
        qsid: field.qsid,
        ...(field.type === 'boolean'
          ? { bit: field.bit ?? 0, value: Math.floor(raw / 2 ** (field.bit ?? 0)) % 2 === 1 }
          : { value: raw, min: field.min, max: field.max }),
      })
    }
  }
  return { settings }
}

export function getLighting(_args: unknown, context: McpToolContext): unknown {
  const { state } = requireKeyboard(context)
  const type = state.definition?.lighting ?? 'none'
  const result: Record<string, unknown> = { type }
  if (type === 'qmk_backlight' || type === 'qmk_backlight_rgblight') {
    result.backlight = { brightness: state.backlightBrightness, effect: state.backlightEffect }
  }
  if (type === 'qmk_rgblight' || type === 'qmk_backlight_rgblight') {
    result.rgblight = {
      brightness: state.rgblightBrightness,
      effect: state.rgblightEffect,
      effectName: QMK_RGBLIGHT_EFFECTS.find((e) => e.index === state.rgblightEffect)?.name ?? null,
      effectSpeed: state.rgblightEffectSpeed,
      hue: state.rgblightHue,
      saturation: state.rgblightSat,
    }
  }
  if (type === 'vialrgb' && state.vialRGBVersion === 1) {
    const name = (index: number) => VIALRGB_EFFECTS.find((e) => e.index === index)?.name ?? null
    result.vialRGB = {
      mode: state.vialRGBMode,
      modeName: name(state.vialRGBMode),
      speed: state.vialRGBSpeed,
      hue: state.vialRGBHue,
      saturation: state.vialRGBSat,
      value: state.vialRGBVal,
      maxBrightness: state.vialRGBMaxBrightness,
      supportedModes: state.vialRGBSupported.map((index) => ({ index, name: name(index) })),
    }
  }
  return result
}

export function getEncoders(_args: unknown, context: McpToolContext): unknown {
  const { state } = requireKeyboard(context)
  const layers = Array.from({ length: state.layers }, (_, layer) => ({
    layer,
    encoders: Array.from({ length: state.encoderCount }, (_, index) => ({
      index,
      cw: serialize(state.encoderLayout.get(`${layer},${index},0`) ?? 0),
      ccw: serialize(state.encoderLayout.get(`${layer},${index},1`) ?? 0),
    })),
  }))
  return { encoderCount: state.encoderCount, layers: state.encoderCount > 0 ? layers : [] }
}

export function getLayoutOptions(_args: unknown, context: McpToolContext): unknown {
  const { state } = requireKeyboard(context)
  const labels = state.definition?.layouts?.labels ?? []
  const values = decodeLayoutOptions(state.layoutOptions, labels)
  return {
    packed: state.layoutOptions,
    options: labels.map((label, index) => {
      const value = values.get(index) ?? 0
      if (typeof label === 'string') return { index, name: label, kind: 'boolean', value: value === 1 }
      const [name, ...choices] = label
      return { index, name, kind: 'select', choices, value, selected: choices[value] ?? null }
    }),
  }
}
