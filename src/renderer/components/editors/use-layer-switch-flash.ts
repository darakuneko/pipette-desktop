// SPDX-License-Identifier: GPL-2.0-or-later

import { useEffect, useState } from 'react'
import { KEY_FLASH_DURATION_MS } from '../keyboard/key-flash'

interface FlashState {
  layer: number
  deviceKey: string | undefined
  count: number
  active: boolean
}

/** Key for `KeyboardPane`'s `layerFlashKey`: a new number each time `layer`
 *  changes on the same keyboard, `undefined` otherwise. The first render and
 *  a keyboard change never flash. The key drops back to `undefined` after
 *  `KEY_FLASH_DURATION_MS`, so a pane that mounts later does not replay a
 *  finished flash.
 *
 *  While `suspended` (the simulation pane is shown, or a hover preview
 *  replaces the board) a flash in progress stops and a layer change is only
 *  recorded, so ending the suspension never flashes.
 *
 *  The change is picked up during render rather than in an effect, so the
 *  flash is drawn in the same commit as the new layer, not one frame later. */
export function useLayerSwitchFlash(layer: number, deviceKey: string | undefined, suspended: boolean): number | undefined {
  const [state, setState] = useState<FlashState>({ layer, deviceKey, count: 0, active: false })
  if (state.layer !== layer || state.deviceKey !== deviceKey || (suspended && state.active)) {
    const switched = !suspended && state.deviceKey === deviceKey && state.layer !== layer
    setState({ layer, deviceKey, count: switched ? state.count + 1 : state.count, active: switched })
  }
  const { count, active } = state
  useEffect(() => {
    if (!active) return
    const id = setTimeout(() => {
      setState((s) => ({ ...s, active: false }))
    }, KEY_FLASH_DURATION_MS)
    return () => clearTimeout(id)
  }, [count, active])
  return active ? count : undefined
}
