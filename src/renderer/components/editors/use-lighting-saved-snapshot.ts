// SPDX-License-Identifier: GPL-2.0-or-later
// The lighting values the keyboard last saved, as RGBConfigurator.tsx
// compares its current values with them (Save and Revert). A save made
// outside the editor (the MCP set_lighting tool) dispatches
// LIGHTING_SAVED_EVENT with the saved values in its detail (by the state
// field names), and they become the baseline: the detail does not depend on
// when React commits the new state.

import { useEffect, useState } from 'react'
import { useLatestRef } from '../../hooks/use-latest-ref'

export const LIGHTING_SAVED_EVENT = 'pipette:lighting-saved'

export type LightingSavedDetail = Readonly<Record<string, number>>

export function lightingSavedEvent(values: LightingSavedDetail): CustomEvent<LightingSavedDetail> {
  return new CustomEvent(LIGHTING_SAVED_EVENT, { detail: values })
}

export function useLightingSavedSnapshot<T extends Record<string, number>>(current: T): [T, (value: T) => void] {
  // State (not a ref): saving and reverting re-render, so the Save button
  // tracks the latest baseline.
  const [saved, setSaved] = useState<T>(current)
  const currentRef = useLatestRef(current)
  useEffect(() => {
    const reset = (event: Event) => {
      const detail = (event as CustomEvent<LightingSavedDetail | null>).detail ?? {}
      const next = { ...currentRef.current }
      for (const key of Object.keys(next) as (keyof T & string)[]) {
        if (typeof detail[key] === 'number') next[key] = detail[key] as T[keyof T & string]
      }
      setSaved(next)
    }
    window.addEventListener(LIGHTING_SAVED_EVENT, reset)
    return () => window.removeEventListener(LIGHTING_SAVED_EVENT, reset)
  }, [currentRef])
  return [saved, setSaved]
}
