// SPDX-License-Identifier: GPL-2.0-or-later
// Signs the update files: opens the release's secret key and writes the
// signatures minisign.ts describes, which every version since 0.5.0 checks.
//
// The secret key is the text of a minisign secret key file, base64-encoded
// once more. Its second line is base64 of: `Ed`, the key derivation (`Sc` for
// scrypt), the checksum algorithm, a 32-byte salt, scrypt's two limits (8
// bytes each, little-endian) and 104 bytes masked with the derived key: the
// key id (8), the Ed25519 seed (32), its public key (32) and a checksum (32).

import { createPrivateKey, createPublicKey, scryptSync, sign, type KeyObject } from 'node:crypto'
import { keyIdHex, signedBytes } from './minisign'

/** The DER prefix of an Ed25519 private key in PKCS#8 form. */
const ED25519_PKCS8_PREFIX = Buffer.from('302e020100300506032b657004220420', 'hex')
const MASKED_LENGTH = 104
const SCRYPT_BLOCK = 8

export interface SecretKey {
  keyIdBytes: Buffer
  key: KeyObject
}

/** scrypt's cost and parallelism for the limits in the key, as libsodium
 *  picks them. */
function scryptCost(opsLimit: number, memLimit: number): { N: number; p: number } {
  const ops = Math.max(opsLimit, 32768)
  const costFor = (most: number): number => {
    let N = 2
    while (N <= most / 2) N *= 2
    return N
  }
  if (ops < memLimit / 32) return { N: costFor(Math.floor(ops / (SCRYPT_BLOCK * 4))), p: 1 }
  const N = costFor(Math.floor(memLimit / (SCRYPT_BLOCK * 128)))
  return { N, p: Math.max(1, Math.floor(Math.floor(ops / 4 / N) / SCRYPT_BLOCK)) }
}

/** The secret key in `encoded`, opened with `password`. */
export function openSecretKey(encoded: string, password: string): SecretKey {
  const line = Buffer.from(encoded.trim(), 'base64').toString('utf8').split(/\r?\n/)[1] ?? ''
  const bytes = Buffer.from(line, 'base64')
  if (bytes.length !== 54 + MASKED_LENGTH || bytes.subarray(0, 4).toString('latin1') !== 'EdSc') {
    throw new Error('the secret key is not an scrypt-protected minisign key')
  }
  const { N, p } = scryptCost(Number(bytes.readBigUInt64LE(38)), Number(bytes.readBigUInt64LE(46)))
  const memory = 256 * N * SCRYPT_BLOCK * p
  const mask = scryptSync(password, bytes.subarray(6, 38), MASKED_LENGTH, { N, r: SCRYPT_BLOCK, p, maxmem: memory })
  const opened = Buffer.from(bytes.subarray(54).map((byte, i) => byte ^ mask[i]))
  const seed = opened.subarray(8, 40)
  const key = createPrivateKey({ key: Buffer.concat([ED25519_PKCS8_PREFIX, seed]), format: 'der', type: 'pkcs8' })
  // A wrong password opens to noise, whose two halves do not belong together.
  const publicBytes = createPublicKey(key).export({ format: 'der', type: 'spki' }).subarray(-32)
  if (!publicBytes.equals(opened.subarray(40, 72))) throw new Error('the password does not open the secret key')
  return { keyIdBytes: opened.subarray(0, 8), key }
}

/** The public key of `secret`, as the app has it (base64 of the `.pub` text). */
export function publicKeyOf(secret: SecretKey): string {
  const publicBytes = createPublicKey(secret.key).export({ format: 'der', type: 'spki' }).subarray(-32)
  const line = Buffer.concat([Buffer.from('Ed', 'latin1'), secret.keyIdBytes, publicBytes]).toString('base64')
  return Buffer.from(`untrusted comment: minisign public key: ${keyIdHex(secret.keyIdBytes)}\n${line}\n`).toString('base64')
}

/** The `.sig` of `data`, the update file `file` of `version`. The app refuses
 *  a file whose signature binds another version than the one announced. */
export function signUpdate(secret: SecretKey, data: Buffer, file: string, version: string, now = Date.now()): string {
  for (const field of [file, version]) {
    if (field === '' || /\s/.test(field)) throw new Error(`"${field}" cannot be in a signature's comment`)
  }
  const signature = sign(null, signedBytes(data, true), secret.key)
  const comment = `timestamp:${Math.floor(now / 1000)}\tfile:${file}\tversion:${version}`
  const global = sign(null, Buffer.concat([signature, Buffer.from(comment, 'utf8')]), secret.key)
  const line = Buffer.concat([Buffer.from('ED', 'latin1'), secret.keyIdBytes, signature]).toString('base64')
  const text = `untrusted comment: signature of a Pipette update\n${line}\ntrusted comment: ${comment}\n${global.toString('base64')}\n`
  return Buffer.from(text, 'utf8').toString('base64')
}
