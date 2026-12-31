// SPDX-License-Identifier: GPL-2.0-or-later
// Runtime of the call recorder of pipette-typing-test-vitest.ts: the
// instrumented modules wrap their exports with `rec` / `recClass`, which log
// each call's arguments, random draws, time and result.

import { createHash } from 'node:crypto'
import { writeFileSync } from 'node:fs'
import { getProtocol } from '../../src/shared/keycodes/keycodes'

export interface Call {
  args: unknown
  result: unknown
  now: number
  /** performance.now() during the call. */
  mono: number
  random: number[]
  protocol: number
}

export interface InstanceCall {
  method: string
  args: unknown
  result: unknown
  now: number
  protocol: number
}

export interface Instance {
  create: unknown
  calls: InstanceCall[]
}

interface Store {
  calls: Map<string, Map<string, Call>>
  instances: Map<string, Instance[]>
}

const MAX_CALLS = 400
const MAX_INSTANCES = 400

const g = globalThis as unknown as { __pttStore?: Store }
const store: Store = g.__pttStore ?? (g.__pttStore = { calls: new Map(), instances: new Map() })

/** Seeds Math.random. */
export function installRandom(seed: number): void {
  let a = seed >>> 0
  Math.random = () => {
    a = (a + 0x6d2b79f5) >>> 0
    let t = a
    t = Math.imul(t ^ (t >>> 15), t | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

/** JSON with the values JSON cannot hold. */
export function encode(value: unknown, depth = 0): unknown {
  if (typeof value === 'number') return Number.isFinite(value) ? value : { $n: String(value) }
  if (value === null || typeof value !== 'object') return typeof value === 'function' ? undefined : value
  if (depth > 12) return null
  if (value instanceof Set) return [...value].map((v) => encode(v, depth + 1))
  if (value instanceof Map) return { $map: [...value].map(([k, v]) => [encode(k, depth + 1), encode(v, depth + 1)]) }
  if (Array.isArray(value)) return value.map((v) => encode(v, depth + 1) ?? null)
  const out: Record<string, unknown> = {}
  for (const [k, v] of Object.entries(value)) out[k] = encode(v, depth + 1)
  return out
}

/** Runs `run` with both clocks fixed and collects its random draws, those of
 *  a test's own mocks included. */
function collect<T>(run: () => T): { result: T; now: number; mono: number; random: number[] } {
  const now = Date.now()
  const mono = performance.now()
  const originalNow = Date.now
  const originalPerformanceNow = performance.now
  const originalRandom = Math.random
  const random: number[] = []
  Date.now = () => now
  performance.now = () => mono
  Math.random = () => {
    const value = originalRandom()
    random.push(value)
    return value
  }
  try {
    return { result: run(), now, mono, random }
  } finally {
    Math.random = originalRandom
    Date.now = originalNow
    performance.now = originalPerformanceNow
  }
}

function add(name: string, call: Call): void {
  let calls = store.calls.get(name)
  if (!calls) store.calls.set(name, (calls = new Map()))
  if (calls.size >= MAX_CALLS) return
  const key = JSON.stringify([call.args, call.random, call.protocol])
  if (!calls.has(key)) calls.set(key, call)
}

type Fn = (...args: never[]) => unknown

export function rec<F extends Fn>(name: string, fn: F): F {
  const wrapped = (...args: unknown[]): unknown => {
    const before = encode(args)
    // A translator is replaced by one the tests of the port can repeat.
    const translated = args.map((a) => (typeof a === 'function' && /Label|Chips/.test(name) ? (key: string) => `<${key}>` : a))
    const run = collect(() => (fn as unknown as (...a: unknown[]) => unknown)(...translated))
    if (!(run.result instanceof Promise)) {
      const { now, mono, random } = run
      add(name, { args: before, result: encode(run.result), now, mono, random, protocol: getProtocol() })
    }
    if (translated.some((a, i) => a !== args[i])) return (fn as unknown as (...a: unknown[]) => unknown)(...args)
    return run.result
  }
  return wrapped as unknown as F
}

function newInstance(name: string, create: unknown): Instance | undefined {
  let list = store.instances.get(name)
  if (!list) store.instances.set(name, (list = []))
  if (list.length >= MAX_INSTANCES) return undefined
  const instance: Instance = { create, calls: [] }
  list.push(instance)
  return instance
}

/** Records every method call of an object. */
function recObject<T extends object>(instance: Instance | undefined, target: T, methods: readonly string[]): T {
  const object = target as Record<string, unknown>
  for (const method of methods) {
    const original = object[method] as (...a: unknown[]) => unknown
    object[method] = function recorded(this: unknown, ...args: unknown[]): unknown {
      // The arguments as they are before the call, which may change them.
      const recordedArgs = args.map((a) => (typeof a === 'function' ? null : encode(a) ?? null))
      // Thunks are pure: their values are recorded in their place.
      const thunked = args.map((a, i) => (typeof a === 'function'
        ? () => {
            const value = (a as () => unknown)()
            recordedArgs[i] = { $thunk: encode(value) ?? null }
            return value
          }
        : a))
      const now = Date.now()
      const result = original.apply(object, thunked)
      args.forEach((a, i) => { if (typeof a === 'function' && recordedArgs[i] === null) recordedArgs[i] = { $thunk: null } })
      instance?.calls.push({ method, args: recordedArgs, result: encode(result), now, protocol: getProtocol() })
      return result
    }
  }
  return target
}

export function recFactory<F extends Fn>(name: string, factory: F, methods: readonly string[]): F {
  const wrapped = (...args: unknown[]): unknown => {
    const instance = newInstance(name, encode(args))
    return recObject(instance, (factory as unknown as (...a: unknown[]) => object)(...args), methods)
  }
  return wrapped as unknown as F
}

export function recClass<C extends new (...args: never[]) => object>(name: string, Class: C, methods: readonly string[]): C {
  const Base = Class as unknown as new (...args: unknown[]) => object
  return class extends Base {
    constructor(...args: unknown[]) {
      super(...args)
      recObject(newInstance(name, encode(args)), this, methods)
    }
  } as unknown as C
}

/** Writes what this test file recorded. */
export function flush(dir: string, testFile: string): void {
  const calls: Record<string, Call[]> = {}
  for (const [name, list] of store.calls) calls[name] = [...list.values()]
  const instances: Record<string, Instance[]> = {}
  for (const [name, list] of store.instances) instances[name] = list.filter((i) => i.calls.length > 0)
  const id = createHash('sha1').update(testFile).digest('hex').slice(0, 12)
  writeFileSync(`${dir}/${id}.json`, JSON.stringify({ file: testFile, calls, instances }))
  store.calls.clear()
  store.instances.clear()
}
