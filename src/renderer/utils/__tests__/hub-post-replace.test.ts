// SPDX-License-Identifier: GPL-2.0-or-later
// @vitest-environment jsdom

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { replaceHubLink } from '../hub-post-replace'

const link = (id: string) => ({ id, url: '/u', expiresAt: null })
const originalVialAPI = window.vialAPI
const hubDeletePrivatePost = vi.fn()

beforeEach(() => {
  window.vialAPI = { hubDeletePrivatePost } as unknown as typeof window.vialAPI
  vi.spyOn(console, 'warn').mockImplementation(() => {})
})

afterEach(() => {
  window.vialAPI = originalVialAPI
  vi.restoreAllMocks()
})

describe('replaceHubLink when the entries cannot be listed', () => {
  it.each([
    { store: 'recorded the link', answer: () => Promise.resolve({ success: true }), linked: true },
    { store: 'refused it', answer: () => Promise.resolve({ success: false }), linked: false },
    { store: 'failed', answer: () => Promise.reject(new Error('disk full')), linked: false },
  ])('deletes neither post and answers $linked when the store $store', async ({ answer, linked }) => {
    const answered = await replaceHubLink({
      entryId: 'e',
      old: { hubPrivate: link('old') },
      next: { hubPrivate: link('new') },
      link: answer,
      list: () => Promise.resolve({ success: false }),
    })

    expect(answered).toBe(linked)
    expect(hubDeletePrivatePost).not.toHaveBeenCalled()
  })
})
