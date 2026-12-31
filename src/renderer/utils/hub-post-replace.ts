// SPDX-License-Identifier: GPL-2.0-or-later
// Replacing and deleting the Hub post an entry links. A post that no entry
// links stays on the Hub with nothing left to remove it from, so the old one
// goes only once a listed entry holds the new one. A post that another entry
// still links is never deleted.

import type { HubPrivateLink } from '../../shared/types/hub-private'

/** The post an entry links: a public one or a private (unlisted) one. */
export interface HubLink {
  hubPostId?: string
  hubPrivate?: HubPrivateLink
}

/** A live entry of a store. */
type Entry = HubLink & { id: string }
type EntryList<E> = () => Promise<{ success: boolean; entries?: E[] }>
/** The link an entry shows. A saved layout without one of its own shows the
 *  public post of its title. */
type ShownLink<E> = (entry: E) => HubLink

const ownLink: ShownLink<HubLink> = (entry) => entry

function samePost(a: HubLink, b: HubLink): boolean {
  if (b.hubPrivate) return a.hubPrivate?.id === b.hubPrivate.id
  return !!b.hubPostId && a.hubPostId === b.hubPostId
}

/** Deletes the post of `link`. Answers whether it is gone; a failure leaves
 *  it on the Hub and is logged. */
export async function deleteHubPost({ hubPostId, hubPrivate }: HubLink): Promise<boolean> {
  const id = hubPrivate?.id ?? hubPostId
  if (!id) return true
  try {
    const result = hubPrivate
      ? await window.vialAPI.hubDeletePrivatePost('files', id)
      : await window.vialAPI.hubDeletePost(id)
    if (!result.success) console.warn(`[Hub] post ${id} could not be deleted:`, result.error)
    return result.success
  } catch (err) {
    console.warn(`[Hub] post ${id} could not be deleted:`, err)
    return false
  }
}

/** The entries of the store, or null (logged) when they cannot be read. */
async function listed<E>(list: EntryList<E>): Promise<E[] | null> {
  try {
    const result = await list()
    if (result.success && result.entries) return result.entries
    console.warn('[Hub] the entries could not be listed')
  } catch (err) {
    console.warn('[Hub] the entries could not be listed:', err)
  }
  return null
}

/** Whether no listed entry shows the post of `link`, so that deleting a
 *  deleted entry's post takes nothing from another. False when the entries
 *  cannot be read. */
export async function isUnlinked<E extends Entry>(
  link: HubLink,
  list: EntryList<E>,
  shownLink: ShownLink<E> = ownLink,
): Promise<boolean> {
  const entries = await listed(list)
  return !!entries && !entries.some((entry) => samePost(shownLink(entry), link))
}

interface Replacement<E> {
  entryId: string
  /** The link the entry had before the upload. */
  old: HubLink
  /** The link of the post just uploaded. */
  next: HubLink
  /** Records `link` on the entry `id`, in place of the link it has. */
  link: (id: string, link: HubLink) => Promise<{ success: boolean }>
  /** The entries of the store, without deleted ones. */
  list: EntryList<E>
  shownLink?: ShownLink<E>
}

/** Records the link of an uploaded post on its entry and deletes the post it
 *  replaces. Answers whether the entry is now linked as asked:
 *  - No entry holds the new link afterwards (the entry was overwritten or
 *    deleted during the upload, or the link could not be recorded): the new
 *    post is deleted and the old one stays.
 *  - A public post replaced by a private one cannot be deleted: it is still
 *    public, so the old link is put back and the new post deleted. When the
 *    link cannot be put back, both posts stay. */
export async function replaceHubLink<E extends Entry>({
  entryId, old, next, link, list, shownLink = ownLink,
}: Replacement<E>): Promise<boolean> {
  const record = async (id: string, value: HubLink): Promise<boolean> => {
    try {
      return (await link(id, value)).success
    } catch (err) {
      console.warn('[Hub] the link of a post could not be recorded:', err)
      return false
    }
  }

  const recorded = await record(entryId, next)
  // Read after the write, so it shows what an overwrite made meanwhile took
  // over: the old link if it came first, the new one if it came second.
  const entries = await listed(list)
  // Unknown which post is linked: neither is deleted.
  if (!entries) return recorded
  const holders = entries.filter((entry) => samePost(entry, next))
  if (holders.length === 0) {
    await deleteHubPost(next)
    return false
  }
  if (entries.some((entry) => samePost(shownLink(entry), old))) return true
  if (await deleteHubPost(old)) return true
  if (!old.hubPostId || !next.hubPrivate) return true

  for (const holder of holders) await record(holder.id, old)
  const after = await listed(list)
  if (after && !after.some((entry) => samePost(entry, next))) await deleteHubPost(next)
  return false
}
