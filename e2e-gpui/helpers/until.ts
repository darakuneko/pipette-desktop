// SPDX-License-Identifier: GPL-2.0-or-later

const STEP_MS = 50

/** Asks `check` until it answers something other than null, undefined or
 *  false. */
export async function until<T>(
  what: string,
  check: () => T | null | undefined | false | Promise<T | null | undefined | false>,
  timeoutMs = 30_000,
): Promise<T> {
  const deadline = Date.now() + timeoutMs
  let last: unknown = null
  for (;;) {
    try {
      const found = await check()
      if (found !== null && found !== undefined && found !== false) return found
    } catch (err) {
      last = err
    }
    if (Date.now() > deadline) {
      throw new Error(`timed out waiting for ${what}${last === null ? '' : `: ${String(last)}`}`)
    }
    await new Promise((done) => setTimeout(done, STEP_MS))
  }
}
