// SPDX-License-Identifier: GPL-2.0-or-later
//! The pages of the Data window and what its tree lists (DataNavTree.tsx,
//! data-modal-types.ts, sync-keyboard-name.ts).

use std::sync::LazyLock;

use icu_collator::CollatorBorrowed;
use icu_collator::options::{CollatorOptions, Strength};

use crate::picker::entries::EntryKind;

/// The kinds of favorites, in the tree's order.
pub const FAVORITE_KINDS: [EntryKind; 5] = [
    EntryKind::TapDance,
    EntryKind::Macro,
    EntryKind::Combo,
    EntryKind::KeyOverride,
    EntryKind::AltRepeatKey,
];

/// The kind's name in the ids of the window and in its title's text key.
pub fn kind_name(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::TapDance => "tapDance",
        EntryKind::Macro => "macro",
        EntryKind::Combo => "combo",
        EntryKind::KeyOverride => "keyOverride",
        EntryKind::AltRepeatKey => "altRepeatKey",
    }
}

/// A page of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavPath {
    Keyboard { uid: String, name: String },
    Favorites(EntryKind),
    Application,
    CloudData,
    Trash,
}

/// A part of the breadcrumb: a text key, or a name as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Segment {
    Key(String),
    Name(String),
}

impl NavPath {
    pub fn breadcrumb(&self) -> Vec<Segment> {
        let key = |key: &str| Segment::Key(key.to_owned());
        let name = |name: &str| Segment::Name(name.to_owned());
        match self {
            Self::Keyboard { name: keyboard, .. } => {
                vec![key("dataModal.local"), key("dataModal.keyboards"), name(keyboard)]
            }
            Self::Favorites(kind) => vec![
                key("dataModal.local"),
                key("dataModal.favorites"),
                key(&format!("editor.{}.title", kind_name(*kind))),
            ],
            Self::Application => vec![key("dataModal.local"), key("dataModal.application")],
            Self::CloudData => vec![key("dataModal.sync"), key("dataModal.cloudData")],
            Self::Trash => vec![key("dataModal.sync"), key("dataModal.trash")],
        }
    }

    /// The keyboard the page is about, shown beside the breadcrumb.
    pub fn uid(&self) -> Option<&str> {
        match self {
            Self::Keyboard { uid, .. } => Some(uid),
            _ => None,
        }
    }

    /// Whether both are the same page, whatever names they were given.
    pub fn same_page(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Keyboard { uid: a, .. }, Self::Keyboard { uid: b, .. }) => a == b,
            _ => self == other,
        }
    }
}

/// A stored keyboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keyboard {
    pub uid: String,
    pub name: String,
}

/// What Drive holds (`SyncDataScanResult`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    pub keyboards: Vec<String>,
    /// The names synced for keyboards, as `(uid, name)`.
    pub names: Vec<(String, String)>,
    pub favorites: bool,
    /// Language packs, or their index alone.
    pub i18n_packs: bool,
    pub theme_packs: bool,
    pub key_labels: bool,
    pub typing_test_texts: bool,
    /// The files the password does not open, as `(file id, label)`.
    pub undecryptable: Vec<(String, String)>,
}

/// The data on Drive that is not one keyboard's and can be reset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloudTarget {
    Favorites,
    I18nPacks,
    ThemePacks,
    KeyLabels,
    TypingTestTexts,
}

impl CloudTarget {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Favorites => "favorites",
            Self::I18nPacks => "i18nPacks",
            Self::ThemePacks => "themePacks",
            Self::KeyLabels => "keyLabels",
            Self::TypingTestTexts => "typingTestTexts",
        }
    }
}

/// The targets Drive holds, in the order they are listed.
pub fn cloud_targets(scan: &Scan) -> Vec<CloudTarget> {
    [
        (CloudTarget::Favorites, scan.favorites),
        (CloudTarget::I18nPacks, scan.i18n_packs),
        (CloudTarget::ThemePacks, scan.theme_packs),
        (CloudTarget::KeyLabels, scan.key_labels),
        (CloudTarget::TypingTestTexts, scan.typing_test_texts),
    ]
    .into_iter()
    .filter_map(|(target, present)| present.then_some(target))
    .collect()
}

static COLLATOR: LazyLock<Option<CollatorBorrowed<'static>>> = LazyLock::new(|| {
    let mut options = CollatorOptions::default();
    // Case and accents do not count.
    options.strength = Some(Strength::Primary);
    CollatorBorrowed::try_new(Default::default(), options).ok()
});

/// Keyboard names in their order in the tree.
pub fn by_name(a: &str, b: &str) -> std::cmp::Ordering {
    COLLATOR.as_ref().map_or_else(|| a.cmp(b), |collator| collator.compare(a, b))
}

/// The stored keyboards, by name.
pub fn local_keyboards(stored: &[Keyboard]) -> Vec<&Keyboard> {
    let mut keyboards: Vec<&Keyboard> = stored.iter().collect();
    keyboards.sort_by(|a, b| by_name(&a.name, &b.name));
    keyboards
}

/// The keyboards on Drive alone, with the names they were synced under, by
/// name.
pub fn sync_keyboards(scan: &Scan, stored: &[Keyboard]) -> Vec<Keyboard> {
    let mut keyboards: Vec<Keyboard> = scan
        .keyboards
        .iter()
        .filter(|uid| !stored.iter().any(|keyboard| keyboard.uid == **uid))
        .map(|uid| {
            let name = scan.names.iter().find(|(have, _)| have == uid).map(|(_, name)| name.clone());
            Keyboard { uid: uid.clone(), name: name.unwrap_or_else(|| uid.clone()) }
        })
        .collect();
    keyboards.sort_by(|a, b| by_name(&a.name, &b.name));
    keyboards
}
