// SPDX-License-Identifier: GPL-2.0-or-later
// The lighting values the keyboard last saved, as RGBConfigurator.tsx
// compares its current values with them (Save and Revert). A save made
// outside the editor (the MCP set_lighting tool) dispatches
// LIGHTING_SAVED_EVENT once the values are in useKeyboard's state, and the
// baseline becomes the values shown then.

import { useEffect, useState } from 'react'
import { useLatestRef } from '../../hooks/use-latest-ref'

export const LIGHTING_SAVED_EVENT = 'pipette:lighting-saved'

export function useLightingSavedSnapshot<T>(current: T): [T, (value: T) => void] {
  // State (not a ref): saving and reverting re-render, so the Save button
  // tracks the latest baseline.
  const [saved, setSaved] = useState<T>(current)
  const currentRef = useLatestRef(current)
  useEffect(() => {
    const reset = () => setSaved(currentRef.current)
    window.addEventListener(LIGHTING_SAVED_EVENT, reset)
    return () => window.removeEventListener(LIGHTING_SAVED_EVENT, reset)
  }, [currentRef])
  return [saved, setSaved]
}
