// SPDX-License-Identifier: GPL-2.0-or-later
// The MCP set_lighting tool: the backlight, RGB light or VialRGB values of
// the connected keyboard, for the groups its lighting type has (as the
// lighting editor, RGBConfigurator.tsx, offers them), written through
// useKeyboard's setters and then saved on the keyboard (the editor's Save).
// Lighting is not part of a keyboard file, so no backup is saved.

import { QMK_RGBLIGHT_EFFECTS } from '../../../shared/constants/lighting'
import type { KeyboardState } from '../../hooks/keyboard-types'
import { runApprovedWrite } from '../run-approved-write'
import { asArgs, optionalBool, optionalInt, type Args } from './args'
import { requireWriter, type McpKeyboardActions, type McpToolContext } from './context'

/** How long a VialRGB step waits for useKeyboard's state to show it: each
 *  VialRGB setter sends every value from that state, so the next step must
 *  not start from the old one. */
export const LIGHTING_STATE_TIMEOUT_MS = 2000
const STATE_POLL_MS = 20

type Field = { label: string; key: keyof KeyboardState; value: number }

function group(args: Args, name: string): Args | undefined {
  const value = args[name]
  if (value === undefined || value === null) return undefined
  if (typeof value !== 'object' || Array.isArray(value)) throw new Error(`${name} must be an object`)
  return Object.fromEntries(Object.entries(value).map(([k, v]) => [`${name}.${k}`, v]))
}

function byte(args: Args, name: string, max = 255): number | undefined {
  return optionalInt(args, name, 0, max)
}

/** The fields the arguments change, checked against what the keyboard's
 *  lighting type has. */
function parseFields(args: Args, state: KeyboardState): Field[] {
  const type = state.definition?.lighting ?? 'none'
  const backlight = group(args, 'backlight')
  const rgblight = group(args, 'rgblight')
  const vialrgb = group(args, 'vialrgb')
  const hasBacklight = type === 'qmk_backlight' || type === 'qmk_backlight_rgblight'
  const hasRgblight = type === 'qmk_rgblight' || type === 'qmk_backlight_rgblight'
  const hasVialRGB = type === 'vialrgb' && state.vialRGBVersion === 1
  if (backlight && !hasBacklight) throw new Error('this keyboard has no backlight (see get_lighting)')
  if (rgblight && !hasRgblight) throw new Error('this keyboard has no RGB light (see get_lighting)')
  if (vialrgb && !hasVialRGB) throw new Error('this keyboard has no VialRGB (see get_lighting)')
  const fields: (Field | null)[] = []
  const add = (label: string, key: keyof KeyboardState, value: number | undefined) => {
    fields.push(value === undefined ? null : { label, key, value })
  }
  if (backlight) {
    add('backlight.brightness', 'backlightBrightness', byte(backlight, 'backlight.brightness'))
    const breathing = optionalBool(backlight, 'backlight.breathing')
    add('backlight.breathing', 'backlightEffect', breathing === undefined ? undefined : Number(breathing))
  }
  if (rgblight) {
    add('rgblight.brightness', 'rgblightBrightness', byte(rgblight, 'rgblight.brightness'))
    const effect = byte(rgblight, 'rgblight.effect')
    if (effect !== undefined && !QMK_RGBLIGHT_EFFECTS.some((e) => e.index === effect)) {
      throw new Error(`rgblight.effect ${effect} is not an RGB light effect`)
    }
    add('rgblight.effect', 'rgblightEffect', effect)
    add('rgblight.effect_speed', 'rgblightEffectSpeed', byte(rgblight, 'rgblight.effect_speed'))
    add('rgblight.hue', 'rgblightHue', byte(rgblight, 'rgblight.hue'))
    add('rgblight.saturation', 'rgblightSat', byte(rgblight, 'rgblight.saturation'))
  }
  if (vialrgb) {
    const mode = optionalInt(vialrgb, 'vialrgb.mode', 0, 0xffff)
    if (mode !== undefined && !state.vialRGBSupported.includes(mode)) {
      throw new Error(`vialrgb.mode ${mode} is not one of this keyboard's modes (see get_lighting)`)
    }
    add('vialrgb.mode', 'vialRGBMode', mode)
    add('vialrgb.speed', 'vialRGBSpeed', byte(vialrgb, 'vialrgb.speed'))
    add('vialrgb.hue', 'vialRGBHue', byte(vialrgb, 'vialrgb.hue'))
    add('vialrgb.saturation', 'vialRGBSat', byte(vialrgb, 'vialrgb.saturation'))
    add('vialrgb.brightness', 'vialRGBVal', byte(vialrgb, 'vialrgb.brightness', state.vialRGBMaxBrightness))
  }
  const given = fields.filter((f): f is Field => f !== null)
  if (given.length === 0) throw new Error('give at least one lighting value (see get_lighting)')
  return given
}

function valueOf(state: KeyboardState | undefined, key: keyof KeyboardState): unknown {
  return state?.[key]
}

async function waitForState(context: McpToolContext, check: (state: KeyboardState) => boolean): Promise<void> {
  const until = Date.now() + LIGHTING_STATE_TIMEOUT_MS
  for (;;) {
    const state = context.keyboard()?.state
    if (state && check(state)) return
    if (Date.now() >= until) throw new Error('the lighting change was sent but Pipette did not show it in time')
    await new Promise((resolve) => setTimeout(resolve, STATE_POLL_MS))
  }
}

/** Writes the changed fields with useKeyboard's setters, one value or one
 *  pair (hue with saturation) at a time. */
async function writeFields(actions: McpKeyboardActions, context: McpToolContext, changed: Field[], state: KeyboardState): Promise<void> {
  const want = new Map(changed.map((f) => [f.key, f.value]))
  const get = (key: keyof KeyboardState) => want.get(key) ?? (state[key] as number)
  const has = (...keys: (keyof KeyboardState)[]) => keys.some((key) => want.has(key))
  if (has('backlightBrightness')) await actions.setBacklightBrightness(get('backlightBrightness'))
  if (has('backlightEffect')) await actions.setBacklightEffect(get('backlightEffect'))
  if (has('rgblightBrightness')) await actions.setRgblightBrightness(get('rgblightBrightness'))
  if (has('rgblightEffect')) await actions.setRgblightEffect(get('rgblightEffect'))
  if (has('rgblightEffectSpeed')) await actions.setRgblightEffectSpeed(get('rgblightEffectSpeed'))
  if (has('rgblightHue', 'rgblightSat')) await actions.setRgblightColor(get('rgblightHue'), get('rgblightSat'))
  if (has('vialRGBMode')) {
    await actions.setVialRGBMode(get('vialRGBMode'))
    await waitForState(context, (s) => s.vialRGBMode === get('vialRGBMode'))
  }
  if (has('vialRGBSpeed')) {
    await actions.setVialRGBSpeed(get('vialRGBSpeed'))
    await waitForState(context, (s) => s.vialRGBSpeed === get('vialRGBSpeed'))
  }
  if (has('vialRGBHue', 'vialRGBSat', 'vialRGBVal')) {
    await actions.setVialRGBHSV(get('vialRGBHue'), get('vialRGBSat'), get('vialRGBVal'))
  }
}

export async function setLighting(args: unknown, context: McpToolContext): Promise<unknown> {
  const { keyboard, writer, actions } = requireWriter(context)
  const { state } = keyboard
  const fields = parseFields(asArgs(args), state)
  const changed = fields.filter((f) => valueOf(state, f.key) !== f.value)
  const read = (s: KeyboardState | undefined) => JSON.stringify(fields.map((f) => valueOf(s, f.key) ?? null))
  return runApprovedWrite({
    context, writer, actions,
    uid: state.uid,
    request: {
      tool: 'set_lighting',
      sections: [{ title: 'lighting', changes: changed.map((f) => ({ label: f.label, before: String(valueOf(state, f.key)), after: String(f.value) })) }],
      backup: false,
    },
    hasChanges: changed.length > 0,
    before: read(state),
    readBefore: () => read(context.keyboard()?.state),
    needsUnlock: () => false,
    write: async () => {
      await writeFields(actions, context, changed, state)
      await window.vialAPI.saveLighting()
    },
    summary: { lighting: Object.fromEntries(fields.map((f) => [f.label, f.value])) },
  })
}
