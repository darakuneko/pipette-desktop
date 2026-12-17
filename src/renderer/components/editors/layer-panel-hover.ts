// SPDX-License-Identifier: GPL-2.0-or-later
//
// Connects the layer panel's number buttons (`LayerListPanel.tsx`, rendered
// by `KeymapPickerRegion.tsx`) to the layer hover preview, whose state lives
// in `KeymapPrimaryPane.tsx`. `KeymapEditor.tsx` renders the pane inside the
// keyboard surface and the panel in a separate region, so their only common
// ancestor is `KeymapEditor`. The pane registers its handlers here while it
// is mounted and the panel calls through them.
//
// Only callbacks are held, never a hovered layer: the panel can unmount
// without a mouseleave (typing test, View Matrix), and a stored value would
// outlive it. The preview state stays in the pane's hook alone.

export interface LayerPanelHoverHandlers {
  onLayerHover: (layer: number) => void
  onHoverEnd: () => void
}

let handlers: LayerPanelHoverHandlers | null = null

/** Makes `next` the receiver of panel hovers. Returns the function that
 *  removes it again; that call does nothing once another receiver has
 *  registered. */
export function registerLayerPanelHover(next: LayerPanelHoverHandlers): () => void {
  handlers = next
  return () => {
    if (handlers === next) handlers = null
  }
}

export function hoverLayerPanel(layer: number): void {
  handlers?.onLayerHover(layer)
}

export function endLayerPanelHover(): void {
  handlers?.onHoverEnd()
}
