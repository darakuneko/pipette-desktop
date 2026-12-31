/**
 * Macro serialization/deserialization.
 * Supports v1 (simple) and v2 (advanced with delays and 2-byte keycodes).
 *
 * Binary format: NUL-separated sequences of actions in device memory.
 * Each macro is terminated by 0x00.
 */

import {
  SS_QMK_PREFIX,
  SS_TAP_CODE,
  SS_DOWN_CODE,
  SS_UP_CODE,
  SS_DELAY_CODE,
  VIAL_MACRO_EXT_TAP,
  VIAL_MACRO_EXT_DOWN,
  VIAL_MACRO_EXT_UP,
  VIAL_PROTOCOL_ADVANCED_MACROS,
} from './constants/protocol'
import { serialize, deserialize } from './keycodes/keycodes'
import { isMacroKeycodeValue } from './keycodes/keycode-range'

// --- Validation ---

/** Check if text contains only printable ASCII characters (0x20-0x7E). */
export function isValidMacroText(text: string): boolean {
  return /^[\x20-\x7e]*$/.test(text)
}

/** `text` without the characters that `isValidMacroText` refuses. */
export function macroTextWithoutInvalid(text: string): string {
  return text.replace(/[^\x20-\x7e]/g, '')
}

// --- Action types ---

export type MacroAction =
  | { type: 'text'; text: string }
  | { type: 'tap'; keycodes: number[] }
  | { type: 'down'; keycodes: number[] }
  | { type: 'up'; keycodes: number[] }
  | { type: 'delay'; delay: number }

/** The longest delay offered for a macro, as in vial-gui (64 s). */
export const MAX_MACRO_DELAY_MS = 64000

/** The longest delay the macro format can hold: two bytes of up to 254 each,
 *  stored plus one (see serializeAction). */
const MAX_STORED_DELAY_MS = 254 + 254 * 255

/** Whether a macro on a `vialProtocol` keyboard can hold every keycode of
 *  `actions`. For actions a person typed or imported; `jsonToMacroActions`
 *  does not check this. */
export function macroKeycodesFit(actions: MacroAction[], vialProtocol: number): boolean {
  return actions.every(
    (a) => !('keycodes' in a) || a.keycodes.every((kc) => isMacroKeycodeValue(kc, vialProtocol)),
  )
}

// --- Deserialization ---

/** Split NUL-separated macro buffer into individual macro byte arrays.
 *  Respects macroCount to avoid trailing padding being interpreted as empty macros. */
export function splitMacroBuffer(buffer: number[], macroCount: number): number[][] {
  const macros: number[][] = []
  let current: number[] = []
  for (const byte of buffer) {
    if (byte === 0) {
      macros.push(current)
      current = []
      if (macros.length >= macroCount) break
    } else {
      current.push(byte)
    }
  }
  // If buffer didn't end with NUL and we haven't reached macroCount, add remaining
  if (current.length > 0 && macros.length < macroCount) {
    macros.push(current)
  }
  return macros
}

/** Deserialize a single macro from bytes (v1 format). */
function deserializeV1(data: number[]): MacroAction[] {
  const actions: MacroAction[] = []
  let i = 0

  while (i < data.length) {
    const byte = data[i]

    if (byte === SS_TAP_CODE || byte === SS_DOWN_CODE || byte === SS_UP_CODE) {
      const type = actionTypeFromCode(SS_TAP_CODE, SS_DOWN_CODE, byte)
      const keycodes: number[] = []
      while (i < data.length && data[i] === byte) {
        i++
        if (i < data.length) {
          keycodes.push(data[i])
          i++
        }
      }
      actions.push({ type, keycodes })
    } else {
      // Text character
      let text = ''
      while (i < data.length && data[i] !== SS_TAP_CODE && data[i] !== SS_DOWN_CODE && data[i] !== SS_UP_CODE) {
        text += String.fromCharCode(data[i])
        i++
      }
      if (text) actions.push({ type: 'text', text })
    }
  }

  return actions
}

function actionTypeFromCode(
  tapCode: number,
  downCode: number,
  code: number,
): 'tap' | 'down' | 'up' {
  if (code === tapCode) return 'tap'
  if (code === downCode) return 'down'
  return 'up'
}

/** Append a keycode to the last action if it has the same type, otherwise create a new action. */
function pushOrMergeKeycode(actions: MacroAction[], type: 'tap' | 'down' | 'up', kc: number): void {
  const last = actions[actions.length - 1]
  if (last && last.type === type) {
    last.keycodes.push(kc)
  } else {
    actions.push({ type, keycodes: [kc] })
  }
}

/** Deserialize a single macro from bytes (v2 format). */
function deserializeV2(data: number[]): MacroAction[] {
  const actions: MacroAction[] = []
  let i = 0

  while (i < data.length) {
    if (data[i] === SS_QMK_PREFIX) {
      if (i + 1 >= data.length) {
        // Lone prefix at end of data — skip it
        i++
        continue
      }
      const actionCode = data[i + 1]

      if (actionCode === SS_TAP_CODE || actionCode === SS_DOWN_CODE || actionCode === SS_UP_CODE) {
        // 1-byte keycode action
        const type = actionTypeFromCode(SS_TAP_CODE, SS_DOWN_CODE, actionCode)
        i += 2
        if (i < data.length) {
          pushOrMergeKeycode(actions, type, data[i])
          i++
        }
      } else if (actionCode === VIAL_MACRO_EXT_TAP || actionCode === VIAL_MACRO_EXT_DOWN || actionCode === VIAL_MACRO_EXT_UP) {
        // 2-byte keycode action (little-endian)
        const type = actionTypeFromCode(VIAL_MACRO_EXT_TAP, VIAL_MACRO_EXT_DOWN, actionCode)
        i += 2
        if (i + 1 >= data.length) break
        let kc = data[i] | (data[i + 1] << 8)
        // Reverse QMK encoding: 0xFFxx → (xx << 8)
        if (kc > 0xff00) {
          kc = (kc & 0xff) << 8
        }
        pushOrMergeKeycode(actions, type, kc)
        i += 2
      } else if (actionCode === SS_DELAY_CODE) {
        // Delay
        i += 2
        if (i + 1 >= data.length) break
        const delay = (data[i] - 1) + (data[i + 1] - 1) * 255
        actions.push({ type: 'delay', delay })
        i += 2
      } else {
        // Unknown prefix action, skip prefix + action code
        i += 2
      }
    } else {
      // Text character
      let text = ''
      while (i < data.length && data[i] !== SS_QMK_PREFIX) {
        text += String.fromCharCode(data[i])
        i++
      }
      if (text) actions.push({ type: 'text', text })
    }
  }

  return actions
}

/** Deserialize a macro from bytes, selecting format by protocol version. */
export function deserializeMacro(data: number[], vialProtocol: number): MacroAction[] {
  if (vialProtocol >= VIAL_PROTOCOL_ADVANCED_MACROS) {
    return deserializeV2(data)
  }
  return deserializeV1(data)
}

/** Deserialize all macros from the device buffer. */
export function deserializeAllMacros(buffer: number[], vialProtocol: number, macroCount: number): MacroAction[][] {
  return splitMacroBuffer(buffer, macroCount).map((m) => deserializeMacro(m, vialProtocol))
}

// --- Serialization ---

/** `actions` as a `vialProtocol` keyboard holds them, without what has no
 *  bytes in the macro format. A 0 byte ends the macro, so an action that
 *  would write one would shift every macro after this one: KC_NO, which the
 *  firmware sends nothing for, and a delay above the format's maximum, whose
 *  high byte overflows. */
export function storableMacro(actions: MacroAction[], vialProtocol: number): MacroAction[] {
  const v2 = vialProtocol >= VIAL_PROTOCOL_ADVANCED_MACROS
  return actions.flatMap((action): MacroAction[] => {
    switch (action.type) {
      case 'text':
        return action.text !== '' && isValidMacroText(action.text) ? [action] : []
      case 'tap':
      case 'down':
      case 'up': {
        // v1 can't handle 2-byte keycodes, truncate to 1 byte
        const keycodes = (v2 ? action.keycodes : action.keycodes.map((kc) => kc & 0xff)).filter((kc) => kc !== 0)
        return keycodes.length > 0 ? [{ type: action.type, keycodes }] : []
      }
      case 'delay':
        // Delays not supported in v1
        return v2 ? [{ type: 'delay', delay: Math.min(action.delay, MAX_STORED_DELAY_MS) }] : []
    }
  })
}

/** Serialize a single action to bytes, as it is: `serializeMacro` passes only
 *  those of `storableMacro`. */
export function serializeAction(action: MacroAction, vialProtocol: number): number[] {
  const v2 = vialProtocol >= VIAL_PROTOCOL_ADVANCED_MACROS

  switch (action.type) {
    case 'text':
      return Array.from(new TextEncoder().encode(action.text))

    case 'tap':
    case 'down':
    case 'up': {
      const bytes: number[] = []
      const codeMap = { tap: SS_TAP_CODE, down: SS_DOWN_CODE, up: SS_UP_CODE }
      const extMap = { tap: VIAL_MACRO_EXT_TAP, down: VIAL_MACRO_EXT_DOWN, up: VIAL_MACRO_EXT_UP }
      for (const kc of action.keycodes) {
        if (v2) bytes.push(SS_QMK_PREFIX)
        if (kc < 256) {
          bytes.push(codeMap[action.type], kc)
        } else {
          // 2-byte keycode
          // QMK encoding: if lower byte is 0, encode as 0xFF00 | upper_byte
          let encoded = kc
          if ((encoded & 0xff) === 0) {
            encoded = 0xff00 | (encoded >> 8)
          }
          bytes.push(extMap[action.type], encoded & 0xff, (encoded >> 8) & 0xff)
        }
      }
      return bytes
    }

    case 'delay':
      return [
        SS_QMK_PREFIX,
        SS_DELAY_CODE,
        (action.delay % 255) + 1,
        Math.floor(action.delay / 255) + 1,
      ]
  }
}

/** Serialize a list of actions into a single macro byte array. */
export function serializeMacro(actions: MacroAction[], vialProtocol: number): number[] {
  const bytes: number[] = []
  for (const action of storableMacro(actions, vialProtocol)) {
    bytes.push(...serializeAction(action, vialProtocol))
  }
  return bytes
}

/** `actions` without the text, tap, down and up actions that are empty. */
function withoutEmptyActions(actions: MacroAction[]): MacroAction[] {
  return actions.filter((action) => {
    if (action.type === 'delay') return true
    return action.type === 'text' ? action.text !== '' : action.keycodes.length > 0
  })
}

/** Whether the actions that `bytes` read as stand for every one of them. A
 *  macro with more, such as an unknown control sequence, cannot be edited
 *  without losing it. */
export function macroShowsAll(bytes: number[], vialProtocol: number): boolean {
  const written = deserializeMacro(bytes, vialProtocol).flatMap((action) =>
    // Text is read one byte to a character.
    action.type === 'text' ? Array.from(action.text, (c) => c.charCodeAt(0)) : serializeAction(action, vialProtocol))
  return written.length === bytes.length && written.every((byte, i) => byte === bytes[i])
}

/** Whether the macro bytes `bytes` read as `actions`, empty actions aside. */
export function macroReadsAs(bytes: number[], actions: MacroAction[], vialProtocol: number): boolean {
  const content = (list: MacroAction[]): string => JSON.stringify(withoutEmptyActions(list).map((action) => {
    if (action.type === 'delay') return [action.type, action.delay]
    return action.type === 'text' ? [action.type, action.text] : [action.type, ...action.keycodes]
  }))
  return content(deserializeMacro(bytes, vialProtocol)) === content(actions)
}

/** `macros` as a NUL-separated buffer to replace `stored`. A macro whose
 *  bytes in `stored` read as its actions keeps those bytes: they can hold
 *  what no action stands for, such as an unknown control sequence, and text
 *  that `storableMacro` leaves out. A macro in `cleared` keeps none, though
 *  bytes that no action stands for read as no actions. */
export function serializeMacrosOver(
  stored: number[], macros: MacroAction[][], vialProtocol: number, cleared?: ReadonlySet<number>,
): number[] {
  const old = splitMacroBuffer(stored, macros.length)
  return macros.flatMap((actions, i) => {
    const bytes = old[i]
    const kept = bytes && !cleared?.has(i) && macroReadsAs(bytes, actions, vialProtocol)
    return [...(kept ? bytes : serializeMacro(actions, vialProtocol)), 0]
  })
}

/** `macros` as the buffer `written` holds them: the actions that a macro's
 *  bytes read as, and `storableMacro` of the others. */
export function heldMacros(written: number[], macros: MacroAction[][], vialProtocol: number): MacroAction[][] {
  const split = splitMacroBuffer(written, macros.length)
  return macros.map((actions, i) => {
    const content = withoutEmptyActions(actions)
    return macroReadsAs(split[i] ?? [], content, vialProtocol) ? content : storableMacro(actions, vialProtocol)
  })
}

/** Serialize all macros into a NUL-separated buffer. */
export function serializeAllMacros(macros: MacroAction[][], vialProtocol: number): number[] {
  const buffer: number[] = []
  for (const macro of macros) {
    buffer.push(...serializeMacro(macro, vialProtocol))
    buffer.push(0) // NUL terminator
  }
  return buffer
}

// --- JSON serialization (Python-compatible) ---

/** Convert macro actions to Python-compatible JSON string.
 *  Format: [["text","Hello"],["tap","KC_A","KC_B"],["down","KC_LCTRL"],["delay",500]] */
export function macroActionsToJson(actions: MacroAction[]): string {
  const items = actions.map((action): unknown[] => {
    switch (action.type) {
      case 'text':
        return ['text', action.text]
      case 'tap':
      case 'down':
      case 'up':
        return [action.type, ...action.keycodes.map((kc) => serialize(kc))]
      case 'delay':
        return ['delay', action.delay]
    }
  })
  return JSON.stringify(items)
}

/** Parse a Python-compatible JSON string into macro actions.
 *  Returns null if the JSON is invalid or has an unrecognized structure. */
export function jsonToMacroActions(json: string): MacroAction[] | null {
  let parsed: unknown
  try {
    parsed = JSON.parse(json)
  } catch {
    return null
  }
  if (!Array.isArray(parsed)) return null

  const actions: MacroAction[] = []
  for (const item of parsed) {
    if (!Array.isArray(item) || item.length < 1 || typeof item[0] !== 'string') return null
    const tag = item[0] as string

    switch (tag) {
      case 'text': {
        if (item.length !== 2 || typeof item[1] !== 'string') return null
        if (!isValidMacroText(item[1])) return null
        actions.push({ type: 'text', text: item[1] })
        break
      }
      case 'tap':
      case 'down':
      case 'up': {
        const keycodes: number[] = []
        for (let i = 1; i < item.length; i++) {
          if (typeof item[i] !== 'string') return null
          keycodes.push(deserialize(item[i] as string))
        }
        actions.push({ type: tag, keycodes })
        break
      }
      case 'delay': {
        if (item.length !== 2 || typeof item[1] !== 'number') return null
        if (!Number.isInteger(item[1]) || item[1] < 0) return null
        actions.push({ type: 'delay', delay: item[1] })
        break
      }
      default:
        return null
    }
  }
  return actions
}

/** The actions of each macro of a stored file. `macroJson` names them; a
 *  macro that cannot be read from it in full, such as one with an unknown
 *  keycode name or a control character in its text, is read from the file's
 *  bytes `macros` where the file has them. */
export function macrosOfFile(macroJson: unknown[][], macros: number[], vialProtocol: number): MacroAction[][] {
  const split = splitMacroBuffer(macros, macroJson.length)
  return macroJson.map((macro, i) => {
    const json = JSON.stringify(macro)
    const actions = jsonToMacroActions(json)
    if (actions && !hasUnknownKeycodeName(json)) return actions
    const bytes = split[i]
    return bytes ? deserializeMacro(bytes, vialProtocol) : actions ?? []
  })
}

/** The names that stand for no key. */
const NO_KEY_NAME = /^(KC_NO|0+|0x0+)$/

/** Whether `json`, which `jsonToMacroActions` takes, names a keycode that
 *  `deserialize` does not know and so reads as KC_NO. */
function hasUnknownKeycodeName(json: string): boolean {
  return (JSON.parse(json) as [string, ...string[]][]).some(([tag, ...names]) =>
    (tag === 'tap' || tag === 'down' || tag === 'up')
    && names.some((name) => deserialize(name) === 0 && !NO_KEY_NAME.test(name)))
}

/** The macro actions a person typed or imported as `json`, or null when it
 *  is not macro JSON, has an unknown keycode name, or has a keycode a macro
 *  on a `vialProtocol` keyboard cannot hold. */
export function parseMacroInput(json: string, vialProtocol: number): MacroAction[] | null {
  const actions = jsonToMacroActions(json)
  return actions && !hasUnknownKeycodeName(json) && macroKeycodesFit(actions, vialProtocol) ? actions : null
}
