// SPDX-License-Identifier: GPL-2.0-or-later
//
// The fake Hub of scripts/fake-hub for the captures that show Pipette Hub:
// the app signs in to it with the development tools' test account, under the
// display name of the screenshots. Nothing reaches the real Hub.

import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import type { TestContext } from 'vitest'
import { fakeHubEnv, startFakeHub } from '../../scripts/fake-hub/server'
import type { Desktop } from '../helpers/desktop'
import { editConfig } from './setup'

const ACCOUNT = 'doc-capture@example.com'
const DISPLAY_NAME = 'pipette'
/** The account the language and theme packs on the Hub are uploaded by; its
 *  display name is the local part. */
const COMMUNITY = 'community@example.com'
export const SAMPLE_PACKS = join(import.meta.dirname, '..', '..', 'sample-packs')

export type PackKind = 'i18n' | 'themes' | 'key-labels'

/** The sample files of `kind` (a directory of sample-packs/), parsed. */
function samples(kind: PackKind): Array<Record<string, unknown>> {
  return readdirSync(join(SAMPLE_PACKS, kind))
    .filter((name) => name.endsWith('.json'))
    .sort()
    .map((name) => JSON.parse(readFileSync(join(SAMPLE_PACKS, kind, name), 'utf8')) as Record<string, unknown>)
}

export interface DocHub {
  /** The environment the app signs in to the fake Hub with. */
  env: Record<string, string>
  /** Puts every sample pack or Key Label on the Hub: the packs as another
   *  account's, the Key Labels as the Hub's own. */
  publish: (kind: PackKind) => Promise<void>
}

/** Starts a fake Hub and turns the Hub on in the desktop's app config. */
export async function signedInHub(context: TestContext, desktop: Desktop): Promise<DocHub> {
  const hub = await startFakeHub()
  context.onTestFinished(() => hub.close())
  const control = async (endpoint: string, body: unknown): Promise<void> => {
    const answer = await fetch(`${hub.url}/__control/${endpoint}`, { method: 'POST', body: JSON.stringify(body) })
    if (!answer.ok) throw new Error(`the fake Hub refused ${endpoint}: ${await answer.text()}`)
  }
  await control('users', { email: ACCOUNT, displayName: DISPLAY_NAME })
  editConfig(desktop, { hubEnabled: true })
  return {
    env: { ...fakeHubEnv(hub.url), PIPETTE_HUB_TEST_ACCOUNT: ACCOUNT },
    publish: async (kind) => {
      for (const pack of samples(kind)) {
        if (kind === 'i18n') {
          const exported = { version: 1, kind: 'i18n', exportedAt: '2026-01-01T00:00:00.000Z', pack }
          await control('i18n-packs', { owner: COMMUNITY, export: exported })
        } else if (kind === 'themes') {
          await control('theme-packs', { owner: COMMUNITY, pack })
        } else {
          await control('key-labels', {
            owner: 'system',
            name: pack.name,
            map: pack.map,
            compositeLabels: pack.composite_labels,
            keymapApplicable: pack.keymap_applicable === true,
          })
        }
      }
    },
  }
}
