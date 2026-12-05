// SPDX-License-Identifier: GPL-2.0-or-later
// The dynamic entries as the MCP tools show them: keycodes as QMK ids under
// the keyboard's protocol, the other fields as the firmware stores them.
// get_dynamic_entries returns these, and the entry writers show them before
// and after in the approval.

import type {
  AltRepeatKeyEntry,
  ComboEntry,
  KeyOverrideEntry,
  TapDanceEntry,
} from '../../../shared/types/protocol'
import { qmkId } from './keycode-ids'

export function tapDanceView(e: TapDanceEntry, protocol: number) {
  return {
    onTap: qmkId(e.onTap, protocol),
    onHold: qmkId(e.onHold, protocol),
    onDoubleTap: qmkId(e.onDoubleTap, protocol),
    onTapHold: qmkId(e.onTapHold, protocol),
    tappingTerm: e.tappingTerm,
  }
}

export function comboView(e: ComboEntry, protocol: number) {
  return {
    keys: [e.key1, e.key2, e.key3, e.key4].filter((k) => k !== 0).map((k) => qmkId(k, protocol)),
    output: qmkId(e.output, protocol),
  }
}

export function keyOverrideView(e: KeyOverrideEntry, protocol: number) {
  return {
    enabled: e.enabled,
    triggerKey: qmkId(e.triggerKey, protocol),
    replacementKey: qmkId(e.replacementKey, protocol),
    layers: e.layers,
    triggerMods: e.triggerMods,
    negativeMods: e.negativeMods,
    suppressedMods: e.suppressedMods,
    options: e.options,
  }
}

export function altRepeatKeyView(e: AltRepeatKeyEntry, protocol: number) {
  return {
    enabled: e.enabled,
    lastKey: qmkId(e.lastKey, protocol),
    altKey: qmkId(e.altKey, protocol),
    allowedMods: e.allowedMods,
    options: e.options,
  }
}
