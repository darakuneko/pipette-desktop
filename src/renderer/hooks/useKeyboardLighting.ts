// SPDX-License-Identifier: GPL-2.0-or-later

import { useCallback } from 'react'
import {
  QMK_BACKLIGHT_BRIGHTNESS,
  QMK_BACKLIGHT_EFFECT,
  QMK_RGBLIGHT_BRIGHTNESS,
  QMK_RGBLIGHT_EFFECT,
  QMK_RGBLIGHT_EFFECT_SPEED,
  QMK_RGBLIGHT_COLOR,
} from '../../shared/constants/protocol'
import { normalizeQmkSettingData } from '../../shared/qmk-settings-normalize'
import type { SetState, KeyboardState } from './keyboard-types'

// A VialRGB write in a lit mode is capped to the keyboard's maximum by the
// firmware; the setters send and keep the capped value, as the load in
// useKeyboardReload.ts does (see the reason there).
function clampVialRGBVal(s: KeyboardState, v: number): number {
  return Math.min(v, s.vialRGBMaxBrightness)
}

export function useKeyboardLighting(
  setState: SetState,
  stateRef: React.MutableRefObject<KeyboardState>,
  bumpActivity: () => void,
) {
  const setBacklightBrightness = useCallback(async (v: number) => {
    if (!stateRef.current.isDummy) {
      await window.vialAPI.setLightingValue(QMK_BACKLIGHT_BRIGHTNESS, v)
    }
    setState((s) => ({ ...s, backlightBrightness: v }))
    bumpActivity()
  }, [setState, stateRef, bumpActivity])

  const setBacklightEffect = useCallback(async (v: number) => {
    if (!stateRef.current.isDummy) {
      await window.vialAPI.setLightingValue(QMK_BACKLIGHT_EFFECT, v)
    }
    setState((s) => ({ ...s, backlightEffect: v }))
    bumpActivity()
  }, [setState, stateRef, bumpActivity])

  const setRgblightBrightness = useCallback(async (v: number) => {
    if (!stateRef.current.isDummy) {
      await window.vialAPI.setLightingValue(QMK_RGBLIGHT_BRIGHTNESS, v)
    }
    setState((s) => ({ ...s, rgblightBrightness: v }))
    bumpActivity()
  }, [setState, stateRef, bumpActivity])

  const setRgblightEffect = useCallback(async (index: number) => {
    if (!stateRef.current.isDummy) {
      await window.vialAPI.setLightingValue(QMK_RGBLIGHT_EFFECT, index)
    }
    setState((s) => ({ ...s, rgblightEffect: index }))
    bumpActivity()
  }, [setState, stateRef, bumpActivity])

  const setRgblightEffectSpeed = useCallback(async (v: number) => {
    if (!stateRef.current.isDummy) {
      await window.vialAPI.setLightingValue(QMK_RGBLIGHT_EFFECT_SPEED, v)
    }
    setState((s) => ({ ...s, rgblightEffectSpeed: v }))
    bumpActivity()
  }, [setState, stateRef, bumpActivity])

  const setRgblightColor = useCallback(async (h: number, s: number) => {
    if (!stateRef.current.isDummy) {
      await window.vialAPI.setLightingValue(QMK_RGBLIGHT_COLOR, h, s)
    }
    setState((prev) => ({ ...prev, rgblightHue: h, rgblightSat: s }))
    bumpActivity()
  }, [setState, stateRef, bumpActivity])

  const setVialRGBMode = useCallback(async (mode: number) => {
    const s = stateRef.current
    const v = clampVialRGBVal(s, s.vialRGBVal)
    if (!s.isDummy) {
      await window.vialAPI.setVialRGBMode(mode, s.vialRGBSpeed, s.vialRGBHue, s.vialRGBSat, v)
    }
    setState((prev) => ({ ...prev, vialRGBMode: mode, vialRGBVal: v }))
    bumpActivity()
  }, [setState, stateRef, bumpActivity])

  const setVialRGBSpeed = useCallback(async (speed: number) => {
    const s = stateRef.current
    const v = clampVialRGBVal(s, s.vialRGBVal)
    if (!s.isDummy) {
      await window.vialAPI.setVialRGBMode(s.vialRGBMode, speed, s.vialRGBHue, s.vialRGBSat, v)
    }
    setState((prev) => ({ ...prev, vialRGBSpeed: speed, vialRGBVal: v }))
    bumpActivity()
  }, [setState, stateRef, bumpActivity])

  const setVialRGBColor = useCallback(async (h: number, s: number) => {
    const st = stateRef.current
    const v = clampVialRGBVal(st, st.vialRGBVal)
    if (!st.isDummy) {
      await window.vialAPI.setVialRGBMode(st.vialRGBMode, st.vialRGBSpeed, h, s, v)
    }
    setState((prev) => ({ ...prev, vialRGBHue: h, vialRGBSat: s, vialRGBVal: v }))
    bumpActivity()
  }, [setState, stateRef, bumpActivity])

  const setVialRGBBrightness = useCallback(async (val: number) => {
    const s = stateRef.current
    const v = clampVialRGBVal(s, val)
    if (!s.isDummy) {
      await window.vialAPI.setVialRGBMode(s.vialRGBMode, s.vialRGBSpeed, s.vialRGBHue, s.vialRGBSat, v)
    }
    setState((prev) => ({ ...prev, vialRGBVal: v }))
    bumpActivity()
  }, [setState, stateRef, bumpActivity])

  const setVialRGBHSV = useCallback(async (h: number, s: number, val: number) => {
    const st = stateRef.current
    const v = clampVialRGBVal(st, val)
    if (!st.isDummy) {
      await window.vialAPI.setVialRGBMode(st.vialRGBMode, st.vialRGBSpeed, h, s, v)
    }
    setState((prev) => ({ ...prev, vialRGBHue: h, vialRGBSat: s, vialRGBVal: v }))
    bumpActivity()
  }, [setState, stateRef, bumpActivity])

  // Every VialRGB value in one write, for a caller that changes several at
  // once: the single-value setters above fill the others from stateRef,
  // which shows a previous setter's value only after the next render.
  const setVialRGB = useCallback(async (mode: number, speed: number, h: number, s: number, val: number) => {
    const v = clampVialRGBVal(stateRef.current, val)
    if (!stateRef.current.isDummy) {
      await window.vialAPI.setVialRGBMode(mode, speed, h, s, v)
    }
    setState((prev) => ({ ...prev, vialRGBMode: mode, vialRGBSpeed: speed, vialRGBHue: h, vialRGBSat: s, vialRGBVal: v }))
    bumpActivity()
  }, [setState, stateRef, bumpActivity])

  const updateQmkSettingsValue = useCallback((qsid: number, data: number[]) => {
    const normalized = normalizeQmkSettingData(qsid, data)
    setState((s) => ({
      ...s,
      qmkSettingsValues: { ...s.qmkSettingsValues, [String(qsid)]: normalized },
    }))
    bumpActivity()
  }, [setState, bumpActivity])

  return {
    setBacklightBrightness,
    setBacklightEffect,
    setRgblightBrightness,
    setRgblightEffect,
    setRgblightEffectSpeed,
    setRgblightColor,
    setVialRGBMode,
    setVialRGBSpeed,
    setVialRGBColor,
    setVialRGBBrightness,
    setVialRGBHSV,
    setVialRGB,
    updateQmkSettingsValue,
  }
}
