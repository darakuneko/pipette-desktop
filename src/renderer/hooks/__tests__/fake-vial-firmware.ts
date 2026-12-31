// SPDX-License-Identifier: GPL-2.0-or-later
// A Vial keyboard answering HID reports, for the tests of the unlock and
// connect flows. As vial-qmk (quantum/via.c, quantum/vial.c): while an unlock
// sequence is in progress only the commands that identify the keyboard and
// finish the sequence are handled, every other report comes back as it was
// sent, and the sequence ends only once the keys have been held for the whole
// count.

import { createProtocolMembers } from '../../../tauri-shim/protocol-members'
import * as protocol from '../../../tauri-shim/protocol'
import type { KeyboardDefinition } from '../../../shared/types/protocol'

const UNLOCK_COUNTER_MAX = 3
const VIAL_PREFIX = 0xfe
/** The Vial commands answered during a sequence: id, size, definition,
 *  unlock status, unlock start and unlock poll. */
const IN_SEQUENCE_COMMANDS = [0x00, 0x01, 0x02, 0x05, 0x06, 0x07]

export const FAKE_DEFINITION: KeyboardDefinition = {
  name: 'Fake KB',
  matrix: { rows: 1, cols: 2 },
  layouts: { keymap: [['0,0', '0,1']] },
}
const LAYERS = 2

export class FakeFirmware {
  unlocked = false
  inProgress = false
  /** Pulled out: every report then fails. */
  gone = false
  /** Whether the unlock keys are held. */
  holdingKeys = false
  private counter = UNLOCK_COUNTER_MAX
  /** The keymap buffer: two bytes a key, big-endian. */
  readonly keymap: number[] = [0, 0x04, 0, 0x05, 0, 0x06, 0, 0x07]

  keycode(layer: number, col: number): number {
    const at = (layer * FAKE_DEFINITION.matrix.cols + col) * 2
    return (this.keymap[at] << 8) | this.keymap[at + 1]
  }

  exchange(report: Uint8Array): Uint8Array {
    if (this.gone) throw new Error('HID device is not open')
    const [command, sub] = report
    const answer = new Uint8Array(32)
    if (this.inProgress && !(command === VIAL_PREFIX && IN_SEQUENCE_COMMANDS.includes(sub))) {
      return Uint8Array.from(report)
    }
    if (command === VIAL_PREFIX) return this.vial(report)
    answer.set(report)
    switch (command) {
      case 0x01: answer.set([0x01, 0x00, 0x09]); break
      case 0x02: answer.fill(0, 2, 6); break
      case 0x05: {
        const at = (report[1] * FAKE_DEFINITION.matrix.cols + report[3]) * 2
        this.keymap[at] = report[4]
        this.keymap[at + 1] = report[5]
        break
      }
      case 0x0c: answer[1] = 0; break
      case 0x0d: answer.fill(0, 1, 3); break
      case 0x11: answer[1] = LAYERS; break
      case 0x12: {
        const offset = (report[1] << 8) | report[2]
        answer.set(this.keymap.slice(offset, offset + report[3]), 4)
        break
      }
    }
    return answer
  }

  private vial(report: Uint8Array): Uint8Array {
    const answer = new Uint8Array(32)
    switch (report[1]) {
      case 0x00: answer.set([6, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]); break
      case 0x01: answer[0] = 4; break
      case 0x02: break
      case 0x05:
        answer.fill(0xff)
        answer.set([Number(this.unlocked), Number(this.inProgress), 0, 0])
        break
      case 0x06:
        this.inProgress = true
        this.counter = UNLOCK_COUNTER_MAX
        return Uint8Array.from(report)
      case 0x07:
        if (this.inProgress) {
          if (this.holdingKeys) {
            this.counter--
            if (this.counter === 0) {
              this.inProgress = false
              this.unlocked = true
            }
          } else {
            this.counter = UNLOCK_COUNTER_MAX
          }
        }
        answer.set([Number(this.unlocked), Number(this.inProgress), this.counter])
        break
      case 0x08: this.unlocked = false; break
      case 0x09: answer.set([0xff, 0xff]); break
    }
    return answer
  }
}

/** The protocol members of `window.vialAPI` over the real protocol module.
 *  The test file mocks its transport (`../../../tauri-shim/hid-transport`)
 *  to hand each report to a [`FakeFirmware`]. */
export function fakeFirmwareMembers() {
  return createProtocolMembers(protocol, async () => JSON.stringify(FAKE_DEFINITION))
}
