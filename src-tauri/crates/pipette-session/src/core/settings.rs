// SPDX-License-Identifier: GPL-2.0-or-later
//! The settings of the open keyboard: applied when it is opened, changed by
//! the session, and read again after a sync merge. A patch of the user's goes
//! to [`crate::settings::SettingsBook`] without waiting for the owner.

use std::sync::Arc;

use pipette_js_json::{JsString, Object, Value};

use super::Core;
use crate::keyboard::Mode;
use crate::settings::{ReloadHold, SettingsChange};
use crate::ticket::{Reply, ticket};

/// The sync unit of a keyboard's settings file.
pub(crate) fn sync_unit(uid: &str) -> String {
    format!("keyboards/{uid}/settings")
}

impl Core {
    /// Reads behind the writes already queued for the keyboard.
    pub(crate) fn apply_settings(&mut self, uid: &str) {
        self.shared.settings.open(uid);
        self.dirty = true;
    }

    /// A connected keyboard shows the names of its settings. A file or a
    /// dummy keeps its own.
    pub(crate) fn show_layer_names(&mut self) {
        if self.mode() != Some(Mode::Device) {
            return;
        }
        let (Some(settings), Some(keyboard)) = (self.settings(), &mut self.keyboard) else { return };
        if keyboard.uid() != settings.uid {
            return;
        }
        let names: Vec<JsString> = (0..keyboard.layers() as usize)
            .map(|i| settings.prefs.layer_names.get(i).cloned().unwrap_or_else(|| "".into()))
            .collect();
        if names != keyboard.data.layer_names {
            Arc::make_mut(keyboard).data.layer_names = names;
            self.dirty = true;
        }
    }

    /// Another write of a keyboard's files, behind the patches asked for
    /// before it.
    pub(crate) fn store_write<T: Send + 'static>(
        &self,
        uid: &str,
        task: impl FnOnce() -> T + Send + 'static,
        reply: Reply<T>,
    ) {
        let reply = reply.immediate();
        drop(self.deps.queue.submit(uid, move || reply.send(task())));
    }

    /// Shows a change of `uid`'s settings and queues its write.
    pub(crate) fn change_settings(&mut self, uid: &str, change: SettingsChange) {
        self.shared.settings.change(uid, change, || (), ticket().0);
        self.dirty = true;
    }

    /// Writes one field of the open keyboard's settings the session itself
    /// changes.
    pub(crate) fn set_setting(&mut self, key: &str, value: Value) {
        let Some(uid) = self.settings().map(|s| s.uid.clone()) else { return };
        let mut patch = Object::new();
        patch.insert(key, value);
        self.change_settings(&uid, SettingsChange::Fields(patch));
    }

    /// A handle has changed the settings.
    pub(crate) fn settings_changed(&mut self) {
        self.dirty = true;
    }

    fn active_holds(&self) -> Vec<ReloadHold> {
        let mut holds: Vec<_> = self.holds.iter().copied().collect();
        if self.matrix.typing().is_some() {
            holds.push(ReloadHold::TypingTest);
        }
        holds
    }

    /// A sync merge rewrote a unit's local files.
    pub(crate) fn sync_unit_applied(&mut self, unit: &str) {
        if self.settings().is_some_and(|s| sync_unit(&s.uid) == unit) {
            self.reload_settings();
        }
    }

    fn reload_settings(&mut self) {
        let holds = self.active_holds();
        if self.shared.settings.reload(&holds) {
            self.reload_after_hold = true;
        }
        self.dirty = true;
    }

    pub(crate) fn set_reload_hold(&mut self, hold: ReloadHold, on: bool) {
        if on {
            self.holds.insert(hold);
        } else {
            self.holds.remove(&hold);
            self.reload_if_released();
        }
    }

    /// Reads once more what a hold kept back, when the last hold is gone.
    pub(crate) fn reload_if_released(&mut self) {
        if self.reload_after_hold && self.active_holds().is_empty() {
            self.reload_after_hold = false;
            self.reload_settings();
        }
    }
}
