// SPDX-License-Identifier: GPL-2.0-or-later
// The MCP set_lighting tool: the backlight, RGB light or VialRGB values of
// the keyboard whose keymap Pipette is showing, for the groups its lighting
// type has (as the lighting editor, RGBConfigurator.tsx, offers them),
// written through useKeyboard's setters and then saved on the keyboard (the
// editor's Save).
// Lighting is not part of a keyboard file, so no backup is saved; the
// answer gives the previous values instead.

import { QMK_RGBLIGHT_EFFECTS } from '../../../shared/constants/lighting'
import type { KeyboardState } from '../../hooks/keyboard-types'
import { runApprovedWrite } from '../run-approved-write'
import { asArgs, optionalBool, optionalInt, type Args } from './args'
import { lightingSavedEvent } from '../../components/editors/use-lighting-saved-snapshot'
import { requireWriter, type McpKeyboardActions, type McpToolContext } from './context'

/** Every lighting value of useKeyboard's state: a request is refused when
 *  any of them changed while it waited, so the values it did not set are
 *  written back as they were read. */
const LIGHTING_KEYS = [
  'backlightBrightness', 'backlightEffect',
  'rgblightBrightness', 'rgblightEffect', 'rgblightEffectSpeed', 'rgblightHue', 'rgblightSat',
  'vialRGBMode', 'vialRGBSpeed', 'vialRGBHue', 'vialRGBSat', 'vialRGBVal',
] as const satisfies readonly (keyof KeyboardState)[]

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

/** Writes the changed fields with useKeyboard's setters, one value or one
 *  pair (hue with saturation) at a time; VialRGB in one write. */
async function writeFields(actions: McpKeyboardActions, changed: Field[], state: KeyboardState): Promise<void> {
  const want = new Map(changed.map((f) => [f.key, f.value]))
  const get = (key: keyof KeyboardState) => want.get(key) ?? (state[key] as number)
  const has = (...keys: (keyof KeyboardState)[]) => keys.some((key) => want.has(key))
  if (has('backlightBrightness')) await actions.setBacklightBrightness(get('backlightBrightness'))
  if (has('backlightEffect')) await actions.setBacklightEffect(get('backlightEffect'))
  if (has('rgblightBrightness')) await actions.setRgblightBrightness(get('rgblightBrightness'))
  if (has('rgblightEffect')) await actions.setRgblightEffect(get('rgblightEffect'))
  if (has('rgblightEffectSpeed')) await actions.setRgblightEffectSpeed(get('rgblightEffectSpeed'))
  if (has('rgblightHue', 'rgblightSat')) await actions.setRgblightColor(get('rgblightHue'), get('rgblightSat'))
  if (has('vialRGBMode', 'vialRGBSpeed', 'vialRGBHue', 'vialRGBSat', 'vialRGBVal')) {
    await actions.setVialRGB(get('vialRGBMode'), get('vialRGBSpeed'), get('vialRGBHue'), get('vialRGBSat'), get('vialRGBVal'))
  }
}

export async function setLighting(args: unknown, context: McpToolContext): Promise<unknown> {
  const { keyboard, writer, actions } = requireWriter(context)
  const { state } = keyboard
  const fields = parseFields(asArgs(args), state)
  const changed = fields.filter((f) => valueOf(state, f.key) !== f.value)
  const read = (s: KeyboardState | undefined) => JSON.stringify(LIGHTING_KEYS.map((key) => valueOf(s, key) ?? null))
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
      await writeFields(actions, changed, state)
      await window.vialAPI.saveLighting()
      // An open lighting editor takes the saved values as its baseline.
      const values = Object.fromEntries(LIGHTING_KEYS.map((key) => [key, valueOf(state, key) as number]))
      for (const f of changed) values[f.key] = f.value
      window.dispatchEvent(lightingSavedEvent(values))
    },
    summary: {
      lighting: Object.fromEntries(fields.map((f) => [f.label, f.value])),
      previous: Object.fromEntries(fields.map((f) => [f.label, valueOf(state, f.key)])),
    },
  })
}
