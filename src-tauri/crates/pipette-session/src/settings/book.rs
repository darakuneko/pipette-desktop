// SPDX-License-Identifier: GPL-2.0-or-later
//! The settings of the open keyboard, shared by the handles and the owner so
//! that a patch is shown and queued without waiting for the device.

use std::sync::{Arc, Mutex};

use pipette_keyboard_data::PipetteSettings;

use super::store::{PatchError, patch_settings_file, read_settings_values};
use super::values::{KeyboardSettings, ReloadHold, SettingsChange, app_defaults};
use crate::clock::Clock;
use crate::ports::{AppSettings, KeyboardFiles};
use crate::settings::KeyQueue;
use crate::shared::lock;
use crate::ticket::{Reply, Ticket};

#[derive(Default)]
struct Shown {
    current: Option<Arc<KeyboardSettings>>,
    /// The keyboard being read, and the changes made since the read was
    /// queued, which what it read lacks.
    loading: Option<(String, Vec<SettingsChange>)>,
}

pub(crate) struct SettingsBook {
    files: Arc<dyn KeyboardFiles>,
    app: Arc<dyn AppSettings>,
    clock: Arc<dyn Clock>,
    queue: KeyQueue,
    shown: Mutex<Shown>,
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
    ) -> Self {
        Self { files, app, clock, queue, shown: Mutex::default(), order: Mutex::default() }
    }

    pub(crate) fn current(&self) -> Option<Arc<KeyboardSettings>> {
        lock(&self.shown).current.clone()
    }

    pub(crate) fn clear(&self) {
        *lock(&self.shown) = Shown::default();
    }

    /// Shows a change of `uid`'s settings, calls `shown`, then queues the
    /// write, which answers `reply`. A keyboard that is not the open one has
    /// its file written all the same.
    pub(crate) fn change(
        &self,
        uid: &str,
        change: SettingsChange,
        shown: impl FnOnce(),
        reply: Reply<Result<(), PatchError>>,
    ) {
        let _order = lock(&self.order);
        let (defaults, new_file) = app_defaults(self.app.as_ref());
        {
            let mut state = lock(&self.shown);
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
        let files = Arc::clone(&self.files);
        let clock = Arc::clone(&self.clock);
        let owned = uid.to_owned();
        drop(self.queue.submit(uid, move || {
            let result = patch_settings_file(files.as_ref(), &owned, &change, &new_file, clock.now_ms());
            if let Err(err) = &result {
                log::error!("The settings of {owned} could not be saved: {err}");
            }
            reply.send(result);
        }));
    }

    /// Reads `uid`'s file behind the writes already queued for it.
    fn queue_read(&self, uid: &str) -> Ticket<Option<PipetteSettings>> {
        let _order = lock(&self.order);
        lock(&self.shown).loading = Some((uid.to_owned(), Vec::new()));
        let files = Arc::clone(&self.files);
        let owned = uid.to_owned();
        self.queue.submit(uid, move || read_settings_values(files.as_ref(), &owned))
    }

    /// Reads the settings of a keyboard just opened and shows them.
    pub(crate) fn open(&self, uid: &str) {
        let file = self.queue_read(uid).wait().ok().flatten();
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
        let mut state = lock(&self.shown);
        let mut settings = KeyboardSettings::new(uid, file, &defaults, &new_file);
        if let (Some(settings), Some((_, changes))) = (&mut settings, state.loading.take()) {
            for change in &changes {
                settings.apply(change, &defaults);
            }
        }
        state.current = settings.map(Arc::new);
    }

    /// Takes over what a sync merge wrote. Returns whether a held field
    /// differs from the file.
    pub(crate) fn reload(&self, holds: &[ReloadHold]) -> bool {
        let Some(uid) = self.current().map(|c| c.uid.clone()) else { return false };
        let file = self.queue_read(&uid).wait().ok().flatten();
        let (defaults, _) = app_defaults(self.app.as_ref());
        let mut state = lock(&self.shown);
        let changes = state.loading.take().map(|(_, changes)| changes).unwrap_or_default();
        let (Some(mut file), Some(current)) = (file, state.current.as_mut()) else { return false };
        // Changes made since the read was queued are newer than it.
        let settings = Arc::make_mut(current);
        for change in &changes {
            change.apply_to_file(&mut file);
        }
        settings.reload(&file, holds, &defaults)
    }
}
