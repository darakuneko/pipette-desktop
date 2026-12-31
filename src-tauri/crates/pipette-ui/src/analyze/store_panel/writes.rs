// SPDX-License-Identifier: GPL-2.0-or-later
//! What the panel reads and writes of the saved conditions: the list, the
//! saves, the renames and the deletes.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{App, AppContext as _, Context, Window};

use super::{FLASH, MAX_LABEL, Rename, StoreEvent, StorePanel, Written, errors};
use crate::analyze::ports::{ConditionChange, ConditionError};

impl StorePanel {
    /// Reads the list; one that cannot be read shows what was there.
    pub fn read(&mut self, cx: &mut Context<Self>) {
        let Some(uid) = self.uid.clone() else { return };
        let answer = self.conditions.list(uid);
        self.listing = Some(cx.spawn(async move |this, cx| {
            let Ok(entries) = answer.await else { return };
            let _ = this.update(cx, |this, cx| {
                // What was asked about an entry that is gone goes with it.
                let gone = |id: &str| !entries.iter().any(|e| e.id == id);
                if this.overwrite.as_deref().is_some_and(gone) {
                    this.overwrite = None;
                }
                if this.deleting.as_deref().is_some_and(gone) {
                    this.deleting = None;
                }
                if this.rename.as_ref().is_some_and(|r| gone(&r.id)) {
                    this.rename = None;
                }
                this.entries = entries;
                cx.notify();
            });
        }));
    }

    pub(super) fn change(
        &mut self,
        change: ConditionChange,
        done: impl FnOnce(&mut Self, Result<(), ConditionError>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(uid) = self.uid.clone() else { return };
        self.error = None;
        let answer = self.conditions.change(uid, change);
        cx.spawn(async move |this, cx| {
            let result = answer.await;
            let _ = this.update(cx, |this, cx| {
                this.error = result.err().map(errors::write_error);
                done(this, result, cx);
                if result.is_ok() {
                    this.read(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Saves what `written` gives under `label`; `replace`'s text is read
    /// first, so that what this version does not read stays in it.
    pub fn save(&mut self, label: String, replace: Option<String>, written: Written, cx: &mut Context<Self>) {
        let Some(uid) = self.uid.clone() else { return };
        let previous = replace.clone().map(|id| self.conditions.load(uid, id));
        self.saving = true;
        let shown = self.uid.clone();
        cx.spawn(async move |this, cx| {
            let previous = match previous {
                Some(answer) => answer.await.ok(),
                None => None,
            };
            let _ = this.update(cx, |this, cx| {
                if this.uid != shown {
                    this.saving = false;
                    return;
                }
                let (json, summary) = written(previous.as_deref());
                let change = ConditionChange::Save { json, label, summary, replace };
                let done = |this: &mut Self, result: Result<(), ConditionError>, cx: &mut Context<Self>| {
                    this.saving = false;
                    if result.is_ok() {
                        this.flash(cx);
                    }
                };
                this.change(change, done, cx);
            });
        })
        .detach();
    }

    fn flash(&mut self, cx: &mut Context<Self>) {
        // The box is emptied for the next one, when it is next drawn: the
        // answer comes without the window, which need not be the active one.
        self.emptying = true;
        self.saved_flash = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FLASH).await;
            let _ = this.update(cx, |this, cx| {
                this.saved_flash = None;
                cx.notify();
            });
        }));
    }

    pub(super) fn typed(&self, cx: &App) -> String {
        self.label.read(cx).value().trim().chars().take(MAX_LABEL).collect()
    }

    /// Asks for a save under the typed label; a label already used is asked
    /// about first.
    pub(super) fn submit(&mut self, cx: &mut Context<Self>) {
        let label = self.typed(cx);
        // The key that saves is taken too while there is nothing to save yet.
        if label.is_empty() || self.saving || !self.ready {
            return;
        }
        let same = self.entries.iter().find(|e| e.label == label).map(|e| e.id.clone());
        if self.overwrite.is_none() && same.is_some() {
            self.overwrite = same;
            cx.notify();
            return;
        }
        let replace = self.overwrite.take();
        cx.emit(StoreEvent::Submit { label, replace });
        cx.notify();
    }

    pub(super) fn start_rename(
        &mut self,
        id: &str,
        label: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The one being typed is replaced before it hears that it lost the
        // focus.
        if let Some(open) = self.rename.as_ref().map(|r| r.id.clone()) {
            self.commit_rename(&open, cx);
        }
        let value = label.to_owned();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        let entry = id.to_owned();
        let events = cx.subscribe_in(&input, window, move |this, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.commit_rename(&entry, cx);
            }
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.rename = Some(Rename { id: id.to_owned(), old: label.to_owned(), input, _events: events });
        cx.notify();
    }

    /// An empty or unchanged label changes nothing.
    pub(super) fn commit_rename(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(rename) = self.rename.take_if(|r| r.id == id) else { return };
        let label: String = rename.input.read(cx).value().trim().chars().take(MAX_LABEL).collect();
        cx.notify();
        if label.is_empty() || label == rename.old {
            return;
        }
        let change = ConditionChange::Rename { id: rename.id, label };
        self.change(change, |_, _, _| {}, cx);
    }
}
