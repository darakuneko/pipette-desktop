// SPDX-License-Identifier: GPL-2.0-or-later
//! Which posts are left on the Hub, and which entries link them, after a post
//! is replaced or its entry deleted, on a Hub and a store in memory.

use std::collections::BTreeSet;
use std::sync::Mutex;

use super::*;

#[derive(Default)]
struct Hub {
    posts: Mutex<BTreeSet<String>>,
    /// The posts the Hub refuses to delete.
    undeletable: BTreeSet<&'static str>,
}

impl Hub {
    fn holding(posts: &[&str]) -> Self {
        Self { posts: Mutex::new(posts.iter().map(|post| (*post).to_owned()).collect()), ..Self::default() }
    }

    fn left(&self) -> Vec<String> {
        self.posts.lock().unwrap().iter().cloned().collect()
    }
}

impl Posts for Hub {
    async fn delete(&self, link: &HubLink) -> bool {
        if self.undeletable.contains(link.id()) {
            return false;
        }
        self.posts.lock().unwrap().remove(link.id());
        true
    }
}

#[derive(Default)]
struct Store {
    /// Each entry with its link.
    entries: Mutex<Vec<(&'static str, Option<HubLink>)>>,
    /// Whether a public link, or a private one, cannot be recorded.
    refuses_public: bool,
    refuses_private: bool,
    unreadable: bool,
    /// The post a layout's title shows, for the entries without a link.
    title_post: Option<&'static str>,
}

impl Store {
    fn of(entries: &[(&'static str, Option<HubLink>)]) -> Self {
        Self { entries: Mutex::new(entries.to_vec()), ..Self::default() }
    }

    fn links(&self) -> Vec<(&'static str, Option<HubLink>)> {
        self.entries.lock().unwrap().clone()
    }
}

impl Entries for Store {
    fn list(&self) -> Option<Vec<Linked>> {
        if self.unreadable {
            return None;
        }
        let listed = self.links().into_iter().map(|(id, own)| {
            let title = self.title_post.map(public);
            Linked { id: id.to_owned(), shown: own.clone().or(title), own }
        });
        Some(listed.collect())
    }

    fn link(&self, id: &str, link: &HubLink) -> bool {
        let refused = match link {
            HubLink::Public(_) => self.refuses_public,
            HubLink::Private(_) => self.refuses_private,
        };
        if refused {
            return false;
        }
        for (entry, own) in self.entries.lock().unwrap().iter_mut() {
            if *entry == id {
                *own = Some(link.clone());
            }
        }
        true
    }
}

fn public(post: &str) -> HubLink {
    HubLink::Public(post.to_owned())
}

fn private(post: &str) -> HubLink {
    HubLink::Private(PrivateLink { id: post.to_owned(), url: format!("/p/{post}"), expires_at: None })
}

/// Makes a link of one kind from a post's id.
type MakeLink = fn(&str) -> HubLink;

const SWITCHES: [(MakeLink, MakeLink); 3] = [(private, private), (private, public), (public, private)];

#[tokio::test]
async fn the_new_post_is_linked_and_the_old_one_deleted() {
    for (from, to) in SWITCHES {
        let hub = Hub::holding(&["old", "new"]);
        let store = Store::of(&[("e-1", Some(from("old")))]);
        let done = replace_link(&hub, &store, "e-1", Some(&from("old")), &to("new")).await;
        assert_eq!(done, Replaced::Done);
        assert_eq!(hub.left(), ["new"]);
        assert_eq!(store.links(), [("e-1", Some(to("new")))]);
    }
}

#[tokio::test]
async fn an_old_private_post_that_cannot_be_deleted_is_left() {
    for (from, to) in &SWITCHES[..2] {
        let hub = Hub { undeletable: ["old"].into(), ..Hub::holding(&["old", "new"]) };
        let store = Store::of(&[("e-1", Some(from("old")))]);
        let done = replace_link(&hub, &store, "e-1", Some(&from("old")), &to("new")).await;
        assert_eq!(done, Replaced::Done);
        assert_eq!(store.links(), [("e-1", Some(to("new")))]);
        assert_eq!(hub.left(), ["new", "old"]);
    }
}

#[tokio::test]
async fn a_post_that_stays_public_does_not_look_private() {
    let hub = Hub { undeletable: ["old"].into(), ..Hub::holding(&["old", "new"]) };
    let store = Store::of(&[("e-1", Some(public("old")))]);
    let done = replace_link(&hub, &store, "e-1", Some(&public("old")), &private("new")).await;
    assert_eq!(done, Replaced::Failed);
    assert_eq!(hub.left(), ["old"]);
    assert_eq!(store.links(), [("e-1", Some(public("old")))]);
}

#[tokio::test]
async fn both_posts_stay_when_the_public_link_cannot_be_put_back() {
    let hub = Hub { undeletable: ["old"].into(), ..Hub::holding(&["old", "new"]) };
    let store = Store { refuses_public: true, ..Store::of(&[("e-1", Some(public("old")))]) };
    let done = replace_link(&hub, &store, "e-1", Some(&public("old")), &private("new")).await;
    assert_eq!(done, Replaced::PublicLeft);
    assert_eq!(hub.left(), ["new", "old"]);
    assert_eq!(store.links(), [("e-1", Some(private("new")))]);
}

#[tokio::test]
async fn a_post_another_entry_links_is_kept() {
    for from in [private, public] {
        let hub = Hub::holding(&["old", "new"]);
        let store = Store::of(&[("e-1", Some(from("old"))), ("e-2", Some(from("old")))]);
        let done = replace_link(&hub, &store, "e-1", Some(&from("old")), &private("new")).await;
        // A public post that stays is told of.
        assert_eq!(done == Replaced::PublicLeft, from("old") == public("old"));
        assert_ne!(done, Replaced::Failed);
        assert_eq!(hub.left(), ["new", "old"]);
        assert_eq!(store.links()[0], ("e-1", Some(private("new"))));
    }
}

#[tokio::test]
async fn a_post_another_entry_shows_by_its_title_is_kept() {
    let hub = Hub::holding(&["old", "new"]);
    let store =
        Store { title_post: Some("old"), ..Store::of(&[("e-1", Some(public("old"))), ("e-2", None)]) };
    let done = replace_link(&hub, &store, "e-1", Some(&public("old")), &private("new")).await;
    assert_eq!(done, Replaced::PublicLeft);
    assert_eq!(hub.left(), ["new", "old"]);

    let hub = Hub::holding(&["old", "new"]);
    let store = Store { title_post: Some("old"), ..Store::of(&[("e-1", None)]) };
    let done = replace_link(&hub, &store, "e-1", Some(&public("old")), &private("new")).await;
    assert_eq!(done, Replaced::Done);
    assert_eq!(hub.left(), ["new"]);
}

#[tokio::test]
async fn a_post_no_entry_takes_is_deleted() {
    // The entry is gone by the time the upload is done.
    let hub = Hub::holding(&["old", "new"]);
    let store = Store::of(&[]);
    let done = replace_link(&hub, &store, "e-1", Some(&public("old")), &private("new")).await;
    assert_eq!(done, Replaced::Failed);
    assert_eq!(hub.left(), ["old"]);

    // The link cannot be recorded.
    let hub = Hub::holding(&["old", "new"]);
    let store = Store { refuses_private: true, ..Store::of(&[("e-1", Some(public("old")))]) };
    let done = replace_link(&hub, &store, "e-1", Some(&public("old")), &private("new")).await;
    assert_eq!(done, Replaced::Failed);
    assert_eq!(hub.left(), ["old"]);
}

#[tokio::test]
async fn nothing_is_deleted_when_the_entries_cannot_be_read() {
    let hub = Hub::holding(&["old", "new"]);
    let store = Store { unreadable: true, ..Store::of(&[("e-1", Some(public("old")))]) };
    let done = replace_link(&hub, &store, "e-1", Some(&public("old")), &private("new")).await;
    assert_eq!(done, Replaced::PublicLeft);
    assert_eq!(hub.left(), ["new", "old"]);
    assert!(!is_unlinked(&public("old"), &store));
}

#[test]
fn a_post_is_unlinked_when_no_entry_shows_it() {
    let store = Store::of(&[("e-2", Some(public("old")))]);
    assert!(!is_unlinked(&public("old"), &store));
    assert!(is_unlinked(&private("old"), &store));
    assert!(is_unlinked(&public("other"), &store));
}
