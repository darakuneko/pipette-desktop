// SPDX-License-Identifier: GPL-2.0-or-later
// `KeymapEditor` for the editor tests: `readKeymap` reads the rendered
// `keymap` / `encoderLayout` props unless the test passes its own (a test
// that stands in for a write `readKeymap` holds before the props catch up).

import { forwardRef, useCallback, type ComponentProps } from 'react'
import { KeymapEditor as RealKeymapEditor } from '../KeymapEditor'
import type { KeymapEditorHandle } from '../keymap-editor-types'
import { useLatestRef } from '../../../hooks/use-latest-ref'

type Props = Omit<ComponentProps<typeof RealKeymapEditor>, 'readKeymap' | 'ref'>
  & Partial<Pick<ComponentProps<typeof RealKeymapEditor>, 'readKeymap'>>

export const KeymapEditor = forwardRef<KeymapEditorHandle, Props>(function KeymapEditor(props, ref) {
  const renderedRef = useLatestRef({ keymap: props.keymap, encoderLayout: props.encoderLayout })
  const readRendered = useCallback(() => renderedRef.current, [renderedRef])
  return <RealKeymapEditor ref={ref} {...props} readKeymap={props.readKeymap ?? readRendered} />
})
