// SPDX-License-Identifier: GPL-2.0-or-later
// Records what the pipette-update tests verify: signatures made with the
// test-only key in the form `tauri signer sign` writes them, and the manifest
// of the fake update server.
// Run from the repository root:
//   npx tsx scripts/port-goldens/pipette-update.ts

import { writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { manifestOf, payloadOf, signatureOf } from '../fake-update/server'
import { TEST_ONLY_PUBKEY, testOnlySign } from '../fake-update/test-only-signer'

const ROOT = resolve(fileURLToPath(import.meta.url), '../../..')
const FIXTURE = join(ROOT, 'src-tauri/crates/pipette-update/tests/fixtures/update.json')

const version = '0.7.0'
const payload = payloadOf(version)

const fixture = {
  pubkey: TEST_ONLY_PUBKEY,
  version,
  payload: payload.toString('utf8'),
  signatures: {
    good: signatureOf({ version }),
    otherBytes: signatureOf({ version, tamper: 'signature' }),
    otherVersion: signatureOf({ version, tamper: 'version' }),
    noVersion: testOnlySign(payload),
    prefixedVersion: testOnlySign(payload, { version: `v${version}` }),
  },
  manifest: manifestOf('http://127.0.0.1:1', { version }),
}

writeFileSync(FIXTURE, `${JSON.stringify(fixture, null, 2)}\n`)
