// SPDX-License-Identifier: GPL-2.0-or-later

import type { KleKey } from '../../../shared/kle/types'
import { hasSecondaryRect } from '../../../shared/kle/filter-keys'
import { rotatePoint } from '../../../shared/kle/rotate-point'
import { computeUnionPath } from '../../../shared/kle/rect-union'
import { KEY_UNIT, KEY_SPACING, KEY_FACE_INSET, KEY_ROUNDNESS } from './constants'
import type { FlashShape } from './KeyFlashOverlay'

/** Compute bounding-box corners of a key (both rects), accounting for rotation. */
export function keyCorners(
  key: KleKey,
  s: number,
  spacing: number,
): [number, number][] {
  const x0 = s * key.x
  const y0 = s * key.y
  const x1 = s * (key.x + key.width) - spacing
  const y1 = s * (key.y + key.height) - spacing
  const corners: [number, number][] = [
    [x0, y0],
    [x1, y0],
    [x1, y1],
    [x0, y1],
  ]
  // Include secondary rect corners for stepped/ISO keys
  if (hasSecondaryRect(key)) {
    const sx0 = x0 + s * key.x2
    const sy0 = y0 + s * key.y2
    const sx1 = s * (key.x + key.x2 + key.width2) - spacing
    const sy1 = s * (key.y + key.y2 + key.height2) - spacing
    corners.push([sx0, sy0], [sx1, sy0], [sx1, sy1], [sx0, sy1])
  }
  if (key.rotation === 0) return corners
  const cx = s * key.rotationX
  const cy = s * key.rotationY
  return corners.map(([px, py]) => rotatePoint(px, py, key.rotation, cx, cy))
}

/** A key's own rotated center point. Always the main rect's center, even
 *  for stepped/ISO keys with a secondary rect. */
export function keyCenter(key: KleKey, scale: number): { x: number; y: number } {
  const s = KEY_UNIT * scale
  const spacing = KEY_SPACING * scale
  const cx = s * (key.x + key.width / 2) - spacing / 2
  const cy = s * (key.y + key.height / 2) - spacing / 2
  if (key.rotation === 0) return { x: cx, y: cy }
  const [x, y] = rotatePoint(cx, cy, key.rotation, s * key.rotationX, s * key.rotationY)
  return { x, y }
}

/** The `transform` of a key's or encoder's group: its rotation around
 *  (rotationX, rotationY), or undefined for an unrotated key. The shapes
 *  below are drawn in the group's own, unrotated coordinates. */
export function keyRotationTransform(key: KleKey, scale: number): string | undefined {
  if (key.rotation === 0) return undefined
  const s = KEY_UNIT * scale
  const rotX = s * key.rotationX
  const rotY = s * key.rotationY
  return `translate(${rotX}, ${rotY}) rotate(${key.rotation}) translate(${-rotX}, ${-rotY})`
}

/** The face `KeyWidget` draws for a key: the union path of a stepped/ISO
 *  key's two rects, or the inset rounded rect of any other key (and of a
 *  stepped key whose union comes out empty). */
export function keyFaceShape(key: KleKey, scale: number): Extract<FlashShape, { kind: 'path' | 'rect' }> {
  const s = KEY_UNIT * scale
  const spacing = KEY_SPACING * scale
  const inset = KEY_FACE_INSET * scale
  const corner = s * KEY_ROUNDNESS
  const gx = s * key.x
  const gy = s * key.y
  const gw = s * key.width - spacing
  const gh = s * key.height - spacing
  if (hasSecondaryRect(key)) {
    const d = computeUnionPath(
      gx, gy, gw, gh,
      gx + s * key.x2, gy + s * key.y2, s * key.width2 - spacing, s * key.height2 - spacing,
      corner, inset,
    )
    if (d) return { kind: 'path', d }
  }
  return { kind: 'rect', x: gx + inset, y: gy + inset, w: gw - 2 * inset, h: gh - 2 * inset, corner }
}

/** The circle `EncoderWidget` draws for an encoder direction. */
export function encoderFaceShape(key: KleKey, scale: number): Extract<FlashShape, { kind: 'circle' }> {
  const s = KEY_UNIT * scale
  const spacing = KEY_SPACING * scale
  const x = s * key.x
  const y = s * key.y
  const w = s * key.width - spacing
  const h = s * key.height - spacing
  return { kind: 'circle', cx: x + w / 2, cy: y + h / 2, r: Math.min(w, h) / 2 }
}
