// SPDX-License-Identifier: GPL-2.0-or-later
//! The in-memory Drive, with requests a test can hold or lose.

use std::sync::atomic::{AtomicUsize, Ordering};

use pipette_drive::fake::{DriveOp, InMemoryDrive};
use pipette_drive::{DriveApi, DriveError, DriveFile, DriveFuture, FileList, ListQuery, UploadedFile};
use tokio::sync::watch;

pub struct Drive {
    pub memory: InMemoryDrive,
    /// The requests of this operation wait.
    held: watch::Sender<Option<DriveOp>>,
    waiting: AtomicUsize,
    /// The requests of this operation, and every later one, get no answer.
    down: watch::Sender<Option<Down>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Down {
    At(DriveOp),
    Gone,
}

impl Drive {
    pub fn new() -> Self {
        Self {
            memory: InMemoryDrive::new(),
            held: watch::channel(None).0,
            waiting: AtomicUsize::new(0),
            down: watch::channel(None).0,
        }
    }

    pub fn hold(&self, op: DriveOp) {
        self.held.send_replace(Some(op));
    }

    pub fn release(&self) {
        self.held.send_replace(None);
    }

    /// Whether a held request waits.
    pub fn is_waiting(&self) -> bool {
        self.waiting.load(Ordering::SeqCst) > 0
    }

    /// The connection is lost at the next request of `op`.
    pub fn lose_at(&self, op: DriveOp) {
        self.down.send_replace(Some(Down::At(op)));
    }

    pub fn reconnect(&self) {
        self.down.send_replace(None);
    }

    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.memory.files().into_iter().map(|f| f.file.name).collect();
        names.sort();
        names
    }

    async fn pass(&self, op: DriveOp) -> Result<(), DriveError> {
        let mut held = self.held.subscribe();
        while *held.borrow_and_update() == Some(op) {
            self.waiting.fetch_add(1, Ordering::SeqCst);
            let changed = held.changed().await;
            self.waiting.fetch_sub(1, Ordering::SeqCst);
            if changed.is_err() {
                break;
            }
        }
        let down = *self.down.borrow();
        match down {
            Some(Down::At(at)) if at != op => Ok(()),
            Some(_) => {
                self.down.send_replace(Some(Down::Gone));
                Err(DriveError::Network("the connection is lost".to_owned()))
            }
            None => Ok(()),
        }
    }
}

macro_rules! through {
    ($self:ident, $op:ident, $call:ident($($arg:ident),*)) => {
        Box::pin(async move {
            $self.pass(DriveOp::$op).await?;
            $self.memory.$call($($arg),*).await
        })
    };
}

impl DriveApi for Drive {
    fn list_page(&self, query: ListQuery) -> DriveFuture<'_, FileList> {
        through!(self, List, list_page(query))
    }

    fn download(&self, id: String) -> DriveFuture<'_, Vec<u8>> {
        through!(self, Download, download(id))
    }

    fn create(&self, name: String, content: String) -> DriveFuture<'_, UploadedFile> {
        through!(self, Create, create(name, content))
    }

    fn create_raw(&self, name: String, content: String) -> DriveFuture<'_, String> {
        through!(self, Create, create_raw(name, content))
    }

    fn update(&self, id: String, content: String) -> DriveFuture<'_, UploadedFile> {
        through!(self, Update, update(id, content))
    }

    fn rename(&self, id: String, name: String) -> DriveFuture<'_, DriveFile> {
        through!(self, Rename, rename(id, name))
    }

    fn delete(&self, id: String) -> DriveFuture<'_, ()> {
        through!(self, Delete, delete(id))
    }
}
