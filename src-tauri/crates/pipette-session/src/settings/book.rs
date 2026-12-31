// SPDX-License-Identifier: GPL-2.0-or-later
//! The settings of the open keyboard, shared by the handles and the owner so
//! that a patch is shown and queued without waiting for the device.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use pipette_keyboard_data::PipetteSettings;

use super::store::{NewFileDefaults, PatchError, patch_settings_file, read_settings_values};
use super::values::{KeyboardSettings, ReloadHold, SettingsChange, app_defaults};
use crate::clock::Clock;
use crate::ports::{AppSettings, KeyboardFiles};
use crate::settings::KeyQueue;
use crate::shared::lock;
use crate::ticket::Reply;

#[derive(Default)]
struct Shown {
    current: Option<Arc<KeyboardSettings>>,
    /// The keyboard being read, and the changes made since the read was
    /// queued, which what it read lacks.
    loading: Option<(String, Vec<SettingsChange>)>,
}

/// By uid, the changes that could not be written, oldest first. Only the
/// jobs on a keyboard's queue take or put them.
type Waiting = Arc<Mutex<HashMap<String, Vec<SettingsChange>>>>;

/// Told a keyboard whose file has been written while what is shown of it was
/// not read, so that it can be read.
pub(crate) type WrittenUnread = Arc<dyn Fn(&str) + Send + Sync>;

/// What a job on a keyboard's queue writes its file with.
struct Writer {
    files: Arc<dyn KeyboardFiles>,
    clock: Arc<dyn Clock>,
    waiting: Waiting,
    uid: String,
    new_file: NewFileDefaults,
}

impl Writer {
    /// Writes what waits for the keyboard, then `change`, each on the file as
    /// it then is. What cannot be written waits, in order, for the next write.
    fn write(&self, change: Option<SettingsChange>) -> Result<(), PatchError> {
        let mut changes = lock(&self.waiting).remove(&self.uid).unwrap_or_default();
        changes.extend(change);
        let mut result = Ok(());
        let mut changes = changes.into_iter();
        while let Some(change) = changes.next() {
            let now = self.clock.now_ms();
            match patch_settings_file(self.files.as_ref(), &self.uid, &change, &self.new_file, now) {
                Ok(()) => {}
                Err(err) => {
                    log::error!("The settings of {} could not be saved: {err}", self.uid);
                    // An invalid change never can be, so it is dropped.
                    let kept = !matches!(err, PatchError::Invalid | PatchError::InvalidUid);
                    result = Err(err);
                    if kept {
                        let rest = std::iter::once(change).chain(changes);
                        lock(&self.waiting).entry(self.uid.clone()).or_default().splice(0..0, rest);
                        break;
                    }
                }
            }
        }
        result
    }
}

pub(crate) struct SettingsBook {
    files: Arc<dyn KeyboardFiles>,
    app: Arc<dyn AppSettings>,
    clock: Arc<dyn Clock>,
    queue: KeyQueue,
    written_unread: WrittenUnread,
    shown: Mutex<Shown>,
    waiting: Waiting,
    /// Held from showing a change to queueing its write, so that the writes
    /// are made in the order the changes were shown.
    order: Mutex<()>,
}

impl SettingsBook {
    pub(crate) fn new(
        files: Arc<dyn KeyboardFiles>,
        app: Arc<dyn AppSettings>,
        clock: Arc<dyn Clock>,
        queue: KeyQueue,
        written_unread: WrittenUnread,
    ) -> Self {
        Self {
            files,
            app,
            clock,
            queue,
            written_unread,
            shown: Mutex::default(),
            waiting: Arc::default(),
            order: Mutex::default(),
        }
    }

    pub(crate) fn current(&self) -> Option<Arc<KeyboardSettings>> {
        lock(&self.shown).current.clone()
    }

    pub(crate) fn clear(&self) {
        *lock(&self.shown) = Shown::default();
    }

    fn writer(&self, uid: &str, new_file: NewFileDefaults) -> Writer {
        Writer {
            files: Arc::clone(&self.files),
            clock: Arc::clone(&self.clock),
            waiting: Arc::clone(&self.waiting),
            uid: uid.to_owned(),
            new_file,
        }
    }

    /// Queues a write of what waits for `uid`.
    fn write_waiting(&self, uid: &str) {
        let (_, new_file) = app_defaults(self.app.as_ref());
        let writer = self.writer(uid, new_file);
        drop(self.queue.submit(uid, move || drop(writer.write(None))));
    }

    /// Tries once more what waits for any keyboard, as one is closed or the
    /// app quits. What still cannot be written is logged.
    pub(crate) fn flush_waiting(&self) {
        let _order = lock(&self.order);
        let uids: Vec<String> = lock(&self.waiting).keys().cloned().collect();
        for uid in uids {
            self.write_waiting(&uid);
        }
    }

    /// Shows a change of `uid`'s settings, calls `shown`, then queues the
    /// write, which answers `reply`. A keyboard that is not the open one has
    /// its file written all the same.
    pub(crate) fn change(
        &self,
        uid: &str,
        mut change: SettingsChange,
        shown: impl FnOnce(),
        reply: Reply<Result<(), PatchError>>,
    ) {
        let _order = lock(&self.order);
        let (defaults, new_file) = app_defaults(self.app.as_ref());
        let unread;
        {
            let mut state = lock(&self.shown);
            unread = state.current.as_ref().is_some_and(|c| c.uid == uid && c.unread);
            if unread {
                change = change.on_stored();
            }
            if let Some(current) = state.current.as_mut().filter(|c| c.uid == uid)
                && Arc::make_mut(current).apply(&change, &defaults).is_none()
            {
                reply.send(Err(PatchError::Invalid));
                return;
            }
            if let Some((loading, changes)) = &mut state.loading
                && loading == uid
            {
                changes.push(change.clone());
            }
        }
        shown();
        let writer = self.writer(uid, new_file);
        let written_unread = Arc::clone(&self.written_unread);
        drop(self.queue.submit(uid, move || {
            let result = writer.write(Some(change));
            if unread && result.is_ok() {
                written_unread(&writer.uid);
            }
            reply.send(result);
        }));
    }

    /// Reads `uid`'s file behind the writes already queued for it, with what
    /// still waits to be written to it then.
    fn queue_read(&self, uid: &str) -> (Result<Option<PipetteSettings>, String>, Vec<SettingsChange>) {
        let ticket = {
            let _order = lock(&self.order);
            lock(&self.shown).loading = Some((uid.to_owned(), Vec::new()));
            let files = Arc::clone(&self.files);
            let waiting = Arc::clone(&self.waiting);
            let owned = uid.to_owned();
            self.queue.submit(uid, move || {
                let read = read_settings_values(files.as_ref(), &owned);
                (read, lock(&waiting).get(&owned).cloned().unwrap_or_default())
            })
        };
        ticket.wait().unwrap_or_else(|err| (Err(err.to_string()), Vec::new()))
    }

    /// Reads the settings of a keyboard just opened and shows them.
    pub(crate) fn open(&self, uid: &str) {
        let (read, waiting) = self.queue_read(uid);
        let (file, unread) = match read {
            Ok(file) => (file, false),
            Err(err) => {
                log::warn!("The settings of {uid} could not be read: {err}");
                (None, true)
            }
        };
        if file.is_none() {
            // Only the directory is made, which marks the keyboard as stored.
            let files = Arc::clone(&self.files);
            let owned = uid.to_owned();
            drop(self.queue.submit(uid, move || {
                if let Err(err) = files.ensure_dir(&owned) {
                    log::warn!("The directory of {owned} could not be made: {err}");
                }
            }));
        }
        let (defaults, new_file) = app_defaults(self.app.as_ref());
        {
            let mut state = lock(&self.shown);
            let mut settings = KeyboardSettings::new(uid, file, &defaults, &new_file);
            let since = state.loading.take().map(|(_, changes)| changes).unwrap_or_default();
            if let Some(settings) = &mut settings {
                for change in waiting.iter().chain(&since) {
                    settings.apply(change, &defaults);
                }
                settings.unread = unread;
            }
            state.current = settings.map(Arc::new);
        }
        if !unread && !waiting.is_empty() {
            self.write_waiting(uid);
        }
    }

    /// Takes over what a sync merge wrote. Returns whether a held field
    /// differs from the file.
    pub(crate) fn reload(&self, holds: &[ReloadHold]) -> bool {
        let Some(uid) = self.current().map(|c| c.uid.clone()) else { return false };
        let (read, waiting) = self.queue_read(&uid);
        let (defaults, _) = app_defaults(self.app.as_ref());
        let mut held = false;
        {
            let mut state = lock(&self.shown);
            let since = state.loading.take().map(|(_, changes)| changes).unwrap_or_default();
            let (Ok(file), Some(current)) = (read, state.current.as_mut()) else { return false };
            let settings = Arc::make_mut(current);
            settings.unread = false;
            // Changes not in the file, waiting or made since the read was
            // queued, are newer than it.
            if let Some(mut file) = file {
                for change in waiting.iter().chain(&since) {
                    change.apply_to_file(&mut file);
                }
                held = settings.reload(&file, holds, &defaults);
            }
        }
        if !waiting.is_empty() {
            self.write_waiting(&uid);
        }
        held
    }
}
