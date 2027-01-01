// SPDX-License-Identifier: GPL-2.0-or-later
//! What the window is given, what it asks and how it is answered.

use super::super::model::{CloudTarget, Keyboard, NavPath, Scan};
use crate::picker::entries::EntryKind;
use crate::state::hub::favorites::HubRows;
use crate::state::hub::replace::HubLink;

/// What the app offers of the window's actions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Features {
    /// Writing a save as a PDF.
    pub pdf_export: bool,
}

/// A saved favorite as it is listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FavoriteRow {
    pub id: String,
    pub label: String,
    /// When it was saved, as `YYYY-MM-DD HH:MM:SS` in local time.
    pub date: String,
    /// Its post on the Hub.
    pub link: Option<HubLink>,
}

/// One of the account's posts on the Hub.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HubPost {
    pub id: String,
    pub title: String,
    pub keyboard: String,
    /// When it was made, as `YYYY-MM-DD HH:MM:SS` in local time.
    pub date: String,
}

/// The posts of the account and the Hub's address.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HubPosts {
    /// Those no save here links.
    pub posts: Vec<HubPost>,
    pub origin: String,
}

/// What can be asked of a saved favorite's post.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostAsk {
    Upload,
    Update,
    Remove,
}

/// A keyboard's save as it is listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveRow {
    pub id: String,
    pub label: String,
    pub date: String,
    /// The save's `.vil` format; 2 can be written to files.
    pub version: Option<u32>,
    /// The post recorded on it.
    pub link: Option<HubLink>,
}

/// A file in the Trash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrashRow {
    pub id: String,
    /// Its sync unit, or its name when it has none.
    pub label: String,
    /// When it was changed last and when it goes, as `YYYY-MM-DD HH:MM` in
    /// local time.
    pub updated: String,
    pub expires: String,
    /// This computer's own typing days can only be deleted.
    pub restorable: bool,
}

/// A local day of typing records.
#[derive(Clone, Debug, PartialEq)]
pub struct DayRow {
    /// `YYYY-MM-DD`.
    pub date: String,
    pub keystrokes: f64,
    pub active_ms: f64,
}

/// What an import of typing records did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TypingImport {
    /// The days written.
    pub imported: u64,
    /// Why each rejected file was rejected.
    pub rejected: Vec<String>,
}

/// What the open page shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Content {
    #[default]
    None,
    Favorites {
        kind: EntryKind,
        entries: Vec<FavoriteRow>,
    },
    /// A keyboard's saves; `None` while they are read.
    Saves {
        uid: String,
        entries: Option<Vec<SaveRow>>,
    },
    /// `entries` is `None` until a listing succeeded; `error` is the last
    /// listing's failure.
    Trash {
        entries: Option<Vec<TrashRow>>,
        error: Option<String>,
    },
    /// A keyboard's typing days, newest first: this computer's, or those of
    /// the device `hash`. `days` is `None` while they are read.
    Typing {
        uid: String,
        hash: Option<String>,
        days: Option<Vec<DayRow>>,
        /// The time zone the days are of.
        zone: String,
        /// When a day still being recorded can be imported, in local time.
        unlock: String,
    },
}

/// What the window shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DataProps {
    pub stored: Vec<Keyboard>,
    /// Signed in, with a readable password.
    pub sync_enabled: bool,
    pub scanning: bool,
    pub scan: Option<Scan>,
    /// The keyboard being downloaded.
    pub downloading: Option<String>,
    /// Why keyboards could not be downloaded, as `(uid, message)`.
    pub download_errors: Vec<(String, String)>,
    pub content: Content,
    pub features: Features,
    /// The keyboards with typing records here.
    pub typing: Vec<Keyboard>,
    /// The other devices of the keyboards asked for, as `(uid, hashes)`.
    pub devices: Vec<(String, Vec<String>)>,
    /// What the rows of saved favorites show of the Hub, while it is ready.
    pub hub: Option<HubRows>,
    /// The account's posts, while the Hub is on and signed in.
    pub hub_posts: Option<HubPosts>,
}

/// A file a save can be written to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveFormat {
    Vil,
    KeymapC,
    Pdf,
}

/// Something to do with the stores and services.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DataRequest {
    RenameFavorite {
        kind: EntryKind,
        id: String,
        label: String,
    },
    DeleteFavorite {
        kind: EntryKind,
        id: String,
    },
    ExportFavorite {
        kind: EntryKind,
        id: String,
    },
    ExportFavorites(EntryKind),
    ImportFavorites(EntryKind),
    DeleteSave {
        uid: String,
        id: String,
    },
    ExportSave {
        uid: String,
        id: String,
        format: SaveFormat,
    },
    /// Everything of a keyboard, its synced data included.
    DeleteKeyboard(String),
    /// The data on Drive of one kind.
    ResetCloud(CloudTarget),
    DeleteCloudFile(String),
    RestoreTrash(String),
    DeleteTrash(String),
    ImportData,
    ExportData,
    ResetAppSettings,
    /// Days of this computer's typing records, or of the device `hash`'s.
    DeleteTypingDays {
        uid: String,
        hash: Option<String>,
        dates: Vec<String>,
    },
    DeleteAllTyping {
        uid: String,
        hash: Option<String>,
    },
    /// Days of this computer's typing records, into a folder.
    ExportTyping {
        uid: String,
        dates: Vec<String>,
    },
    ImportTyping,
    RenamePost {
        post: String,
        title: String,
    },
    DeletePost(String),
}

/// What the window asks of its owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DataEvent {
    Close,
    ScanSync,
    /// A page was opened: give its content.
    Open(NavPath),
    DownloadKeyboard(String),
    /// Something was asked of the post of the save `id` of the keyboard
    /// `uid`, named `name`.
    LayoutPost {
        uid: String,
        name: String,
        id: String,
        ask: PostAsk,
    },
    /// Something was asked of the post of the saved favorite `id`.
    FavoritePost {
        kind: EntryKind,
        id: String,
        ask: PostAsk,
    },
    /// A keyboard of Sync > Typing was opened: give its devices.
    ShowDevices(String),
    /// Answered with [`DataDialog::answer`] under `number`.
    Request {
        number: u64,
        request: DataRequest,
    },
}

/// How a [`DataRequest`] ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DataAnswer {
    /// The failure's message, a text key or the service's words.
    Done(Result<(), Option<String>>),
    /// The favorites imported and skipped; `None` when no file was picked. A
    /// failed import is one that imported nothing.
    Imported(Option<(usize, usize)>),
    /// The import of the app's data; `None` when no file was picked.
    DataImported(Option<Result<(), String>>),
    /// The days of typing records written; `None` when no folder was picked.
    /// A failed export is answered with [`DataAnswer::Done`].
    TypingExported(Option<u64>),
    /// The import of typing records; `None` when no file was picked.
    TypingImported(Option<Result<TypingImport, String>>),
}
