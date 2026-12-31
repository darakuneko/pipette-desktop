// SPDX-License-Identifier: GPL-2.0-or-later
//! The Data window (DataModal.tsx): the stored keyboards' saves, the
//! favorites, the typing records of this computer and of the others, what is
//! only on Google Drive with its Trash, and the app's own data.
//!
//! [`DataDialog`] shows what it is given ([`DataProps`]) and sends
//! [`DataEvent`]s; it reads and writes nothing itself. The owner:
//!
//! - gives the keyboards, whether sync is on and, while it is, the scan of
//!   Drive, scanning once when it turns on and on [`DataEvent::ScanSync`];
//! - on [`DataEvent::Open`], gives the page's [`Content`] (reading the Trash
//!   again each time), and re-reads it after a request that changes it;
//! - gives the keyboards typed on, and on [`DataEvent::ShowDevices`] the
//!   other devices of one;
//! - on [`DataEvent::DownloadKeyboard`], downloads the keyboard, then opens
//!   its page with [`DataDialog::open`], or gives the error;
//! - does each [`DataRequest`] with the stores and services, and answers it
//!   with [`DataDialog::answer`] under the request's number. A request that
//!   fails leaves everything as it was: the window removes nothing itself.
//!
//! Deleting asks twice, as in the shipped app. Importing and restoring from
//! the Trash are one press there too: an import replaces no saved entry that
//! is still there (only settings that are older than the file's), and a
//! restore moves the current copy to the Trash, which the Trash page says.

mod dialog;
pub mod model;

pub use dialog::{
    Content, DataAnswer, DataDialog, DataEvent, DataProps, DataRequest, DayRow, FavoriteRow, Features,
    HubPost, HubPosts, PostAsk, SaveFormat, SaveRow, TrashRow, TypingImport,
};
