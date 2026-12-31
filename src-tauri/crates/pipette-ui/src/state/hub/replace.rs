// SPDX-License-Identifier: GPL-2.0-or-later
//! Replacing and deleting the Hub post an entry links (hub-post-replace.ts).
//! A post that no entry links stays on the Hub with nothing left to remove it
//! from, so the old one goes only once a listed entry holds the new one. A
//! post that another entry still links is never deleted.

use std::future::Future;

use pipette_hub::posts::delete_post;
use pipette_hub::private::delete_private_post;
use pipette_hub::token::HubToken;

use super::outcome;

/// The link of a private (unlisted) post.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrivateLink {
    pub id: String,
    /// The share link, below the Hub's address.
    pub url: String,
    pub expires_at: Option<String>,
}

/// The post an entry links.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HubLink {
    Public(String),
    Private(PrivateLink),
}

impl HubLink {
    fn id(&self) -> &str {
        match self {
            Self::Public(post) => post,
            Self::Private(link) => &link.id,
        }
    }

    /// Whether both link one post.
    fn same_post(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Public(a), Self::Public(b)) => a == b,
            (Self::Private(a), Self::Private(b)) => a.id == b.id,
            _ => false,
        }
    }
}

/// A live entry of a store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Linked {
    pub id: String,
    /// The link recorded on the entry.
    pub own: Option<HubLink>,
    /// The link the entry shows. A saved layout without one of its own shows
    /// the public post of its title.
    pub shown: Option<HubLink>,
}

/// The entries of one store. The calls read and write files.
pub trait Entries: Sync {
    /// The live entries; `None` when they cannot be read.
    fn list(&self) -> Option<Vec<Linked>>;
    /// Records `link` on the entry `id`, in place of the link it has.
    fn link(&self, id: &str, link: &HubLink) -> bool;
}

/// The Hub's side of a delete.
pub trait Posts: Sync {
    /// Whether the post of `link` is gone; a failure is logged.
    fn delete(&self, link: &HubLink) -> impl Future<Output = bool> + Send;
}

impl Posts for HubToken {
    async fn delete(&self, link: &HubLink) -> bool {
        let answer = match link {
            HubLink::Public(post) => delete_post(self, Some(post)).await,
            HubLink::Private(link) => delete_private_post(self, "files", Some(&link.id)).await,
        };
        match outcome(answer) {
            Ok(_) => true,
            Err(err) => {
                log::warn!("[hub] post {} could not be deleted: {err}", link.id());
                false
            }
        }
    }
}

/// Whether no listed entry shows the post of `link`, so that deleting a
/// deleted entry's post takes nothing from another. False when the entries
/// cannot be read.
pub fn is_unlinked(link: &HubLink, entries: &impl Entries) -> bool {
    let shows = |entry: &Linked| entry.shown.as_ref().is_some_and(|shown| shown.same_post(link));
    entries.list().is_some_and(|entries| !entries.iter().any(shows))
}

/// Records the link of an uploaded post on its entry and deletes the post it
/// replaces. Answers whether the entry is now linked as asked:
/// - No entry holds the new link afterwards (the entry was overwritten or
///   deleted during the upload, or the link could not be recorded): the new
///   post is deleted and the old one stays.
/// - A public post replaced by a private one cannot be deleted: it is still
///   public, so the old link is put back and the new post deleted. When the
///   link cannot be put back, both posts stay.
pub async fn replace_link(
    posts: &impl Posts,
    entries: &impl Entries,
    entry: &str,
    old: Option<&HubLink>,
    next: &HubLink,
) -> bool {
    let recorded = entries.link(entry, next);
    // Read after the write, so it shows what an overwrite made meanwhile took
    // over: the old link if it came first, the new one if it came second.
    // Unknown which post is linked: neither is deleted.
    let Some(listed) = entries.list() else { return recorded };
    let holds = |entry: &&Linked| entry.own.as_ref().is_some_and(|own| own.same_post(next));
    let holders: Vec<&str> = listed.iter().filter(holds).map(|entry| entry.id.as_str()).collect();
    if holders.is_empty() {
        posts.delete(next).await;
        return false;
    }
    let Some(old) = old else { return true };
    let shows = |entry: &Linked| entry.shown.as_ref().is_some_and(|shown| shown.same_post(old));
    if listed.iter().any(shows) || posts.delete(old).await {
        return true;
    }
    if !matches!((old, next), (HubLink::Public(_), HubLink::Private(_))) {
        return true;
    }
    for holder in holders {
        entries.link(holder, old);
    }
    let holds = |entry: &Linked| entry.own.as_ref().is_some_and(|own| own.same_post(next));
    if entries.list().is_some_and(|after| !after.iter().any(holds)) {
        posts.delete(next).await;
    }
    false
}

#[cfg(test)]
mod tests;
