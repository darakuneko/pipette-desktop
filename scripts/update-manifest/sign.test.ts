// SPDX-License-Identifier: GPL-2.0-or-later
// The signer of the update files, with a throwaway key (fixtures/, made by
// `tauri signer generate`, as the release key was; its password is below).

import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { verifySignature } from './minisign'
import { openSecretKey, publicKeyOf, signUpdate } from './sign'

const FIXTURES = join(__dirname, 'fixtures')
const PASSWORD = 'throwaway pass'
const secretText = readFileSync(join(FIXTURES, 'throwaway-secret.key'), 'utf8')
const publicText = readFileSync(join(FIXTURES, 'throwaway-secret.key.pub'), 'utf8')
const data = Buffer.from('an update')

describe('signing an update', () => {
  it('opens the key and signs what its public key verifies', () => {
    const secret = openSecretKey(secretText, PASSWORD)
    const signature = signUpdate(secret, data, 'Pipette-win-x64.exe', '1.2.3', 1_760_000_000_999)
    expect(verifySignature(data, signature, publicText, '1.2.3')).toBe(
      'timestamp:1760000000\tfile:Pipette-win-x64.exe\tversion:1.2.3',
    )
    expect(() => verifySignature(Buffer.from('another'), signature, publicText, '1.2.3')).toThrow('does not verify')
  })

  it('has the public key that belongs to the secret one', () => {
    const line = (text: string): string => Buffer.from(text, 'base64').toString('utf8').split('\n')[1]
    expect(line(publicKeyOf(openSecretKey(secretText, PASSWORD)))).toBe(line(publicText))
  })

  it('refuses a wrong password, a text that is no key and a name that would change the comment', () => {
    expect(() => openSecretKey(secretText, 'wrong')).toThrow('does not open')
    expect(() => openSecretKey('bm90IGEga2V5', PASSWORD)).toThrow('not an scrypt-protected')
    const secret = openSecretKey(secretText, PASSWORD)
    expect(() => signUpdate(secret, data, 'a\tversion:9.9.9', '1.2.3')).toThrow('comment')
    expect(() => signUpdate(secret, data, 'a', '')).toThrow('comment')
  })
})
