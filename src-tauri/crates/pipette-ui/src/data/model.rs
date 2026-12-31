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
    Keyboard {
        uid: String,
        name: String,
    },
    /// This computer's typing records of a keyboard.
    Typing {
        uid: String,
        name: String,
    },
    /// Another device's typing records of a keyboard.
    DeviceTyping {
        uid: String,
        name: String,
        hash: String,
    },
    Favorites(EntryKind),
    Application,
    CloudData,
    Trash,
    /// The account's Hub posts of the keyboards named so.
    Hub {
        keyboard: String,
    },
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
            Self::Hub { keyboard } => vec![key("dataModal.hub"), key("dataModal.keyboards"), name(keyboard)],
            Self::Favorites(kind) => vec![
                key("dataModal.local"),
                key("dataModal.favorites"),
                key(&format!("editor.{}.title", kind_name(*kind))),
            ],
            Self::Typing { name: keyboard, .. } => {
                vec![key("dataModal.local"), key("dataModal.typing.title"), name(keyboard)]
            }
            Self::DeviceTyping { name: keyboard, hash, .. } => vec![
                key("dataModal.sync"),
                key("dataModal.typing.title"),
                name(keyboard),
                name(&device_label(hash)),
            ],
            Self::Application => vec![key("dataModal.local"), key("dataModal.application")],
            Self::CloudData => vec![key("dataModal.sync"), key("dataModal.cloudData")],
            Self::Trash => vec![key("dataModal.sync"), key("dataModal.trash")],
        }
    }

    /// The keyboard the page is about, shown beside the breadcrumb.
    pub fn uid(&self) -> Option<&str> {
        match self {
            Self::Keyboard { uid, .. } | Self::Typing { uid, .. } | Self::DeviceTyping { uid, .. } => {
                Some(uid)
            }
            _ => None,
        }
    }

    /// Whether both are the same page, whatever names they were given.
    pub fn same_page(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Keyboard { uid: a, .. }, Self::Keyboard { uid: b, .. })
            | (Self::Typing { uid: a, .. }, Self::Typing { uid: b, .. }) => a == b,
            (
                Self::DeviceTyping { uid: a, hash: first, .. },
                Self::DeviceTyping { uid: b, hash: second, .. },
            ) => a == b && first == second,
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
    /// The keyboards with typing days of another device.
    pub typing_keyboards: Vec<String>,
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

/// How another device is named, by the start of its hash.
pub fn device_label(hash: &str) -> String {
    format!("Device {}", hash.chars().take(8).collect::<String>())
}

/// The keyboards of Sync > Typing: those typed on here (`typing`) and those
/// Drive holds another device's days of, named as Sync > Keyboards names them,
/// by name.
pub fn sync_typing_keyboards(scan: Option<&Scan>, stored: &[Keyboard], typing: &[Keyboard]) -> Vec<Keyboard> {
    let mut fallbacks: Vec<(&str, &str)> =
        typing.iter().map(|keyboard| (keyboard.uid.as_str(), keyboard.name.as_str())).collect();
    for uid in scan.map(|scan| scan.typing_keyboards.as_slice()).unwrap_or_default() {
        if !fallbacks.iter().any(|(have, _)| have == uid) {
            fallbacks.push((uid, uid));
        }
    }
    let synced = |uid: &str| {
        let names = scan.map(|scan| scan.names.as_slice()).unwrap_or_default();
        names.iter().find(|(have, _)| have == uid).map(|(_, name)| name.clone())
    };
    let stored_name =
        |uid: &str| stored.iter().find(|keyboard| keyboard.uid == uid).map(|keyboard| keyboard.name.clone());
    let mut keyboards: Vec<Keyboard> = fallbacks
        .into_iter()
        .map(|(uid, fallback)| {
            let name = synced(uid).or_else(|| stored_name(uid)).unwrap_or_else(|| fallback.to_owned());
            Keyboard { uid: uid.to_owned(), name }
        })
        .collect();
    keyboards.sort_by(|a, b| by_name(&a.name, &b.name));
    keyboards
}

/// A day's active time (`formatActiveMs`).
pub fn format_active_ms(ms: f64) -> String {
    if ms < 1000. {
        return format!("{ms} ms");
    }
    let total = (ms / 1000.).floor() as u64;
    let (hours, minutes, seconds) = (total / 3600, (total % 3600) / 60, total % 60);
    if hours > 0 {
        format!("{hours}h {minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m {seconds}s")
    } else {
        format!("{seconds}s")
    }
}

const UTC_ZONES: [&str; 6] = ["UTC", "Etc/UTC", "Etc/Universal", "Etc/Zulu", "Universal", "Zulu"];

/// The time zone the days are of (`localTimeZoneLabel`): its name and offset
/// from UTC, `UTC` alone for UTC.
pub fn zone_label(name: Option<&str>, offset_minutes: i32) -> String {
    if name.is_some_and(|name| UTC_ZONES.contains(&name)) {
        return "UTC".to_owned();
    }
    let sign = if offset_minutes < 0 { '-' } else { '+' };
    let (hours, minutes) = (offset_minutes.abs() / 60, offset_minutes.abs() % 60);
    let offset =
        if minutes == 0 { format!("GMT{sign}{hours}") } else { format!("GMT{sign}{hours}:{minutes:02}") };
    match name {
        Some(name) => format!("{name} {offset}"),
        None => offset,
    }
}
