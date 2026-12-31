// SPDX-License-Identifier: GPL-2.0-or-later
//! What the screen takes over of the keyboard's stored settings and saved
//! runs, and what it changes of them.

use std::sync::Arc;

use gpui_kit::Context;
use pipette_typing_test::config::MAX_TYPING_TEST_RESULTS;
use pipette_typing_test::host::Event;
use pipette_typing_test::results::{TypingTestResult, trim_results};
use pipette_typing_test::run_log::RunKeystrokeLog;
use pipette_typing_test::weak_spot::profile::RunLogs;

use super::ports::lock;
use super::screen::{Dialog, TypingScreen};
use super::settings::TypingPrefs;

impl TypingScreen {
    /// The host asks to read back what it saved, as the settings would tell
    /// it.
    pub(super) fn follow_history(
        &mut self,
        saved: Option<TypingTestResult>,
        renamed: Option<(String, String)>,
        cx: &mut Context<Self>,
    ) {
        if let Some(result) = saved {
            // The settings can have brought it back already. The store holds
            // one result of a date.
            self.history.retain(|r| r.date() != result.date());
            self.history.insert(0, result);
            trim_results(&mut self.history, MAX_TYPING_TEST_RESULTS);
        }
        if let Some((date, name)) = renamed
            && let Some(result) = self.history.iter_mut().find(|r| r.date() == date)
        {
            result.set_name(&name.as_str().into());
        }
        self.history_changed(cx);
        self.show_history(cx);
        self.read_run_logs(cx);
    }

    /// The host and the comparisons take the changed history.
    fn history_changed(&mut self, cx: &mut Context<Self>) {
        self.results_version += 1;
        self.send(Event::History(Some(self.history.clone())), cx);
        self.read_pool(cx);
    }

    /// Gives an open history dialog the results as they are now. Not for a
    /// change the dialog asked for, which it is in the middle of.
    fn show_history(&self, cx: &mut Context<Self>) {
        if let Some(Dialog::History(dialog)) = &self.dialog {
            let results = self.history.clone();
            dialog.update(cx, |dialog, cx| dialog.set_results(results, cx));
        }
    }

    /// Renames the saved result of `date`, an empty name clearing it, and
    /// hands that to the store at once. Returns the history.
    pub(super) fn rename_result(
        &mut self,
        date: &str,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Vec<TypingTestResult> {
        let changed = self
            .history
            .iter_mut()
            .find(|r| r.date() == date && r.name().unwrap_or_default() != name)
            .map(|result| result.set_name(&name.into()))
            .is_some();
        if changed {
            self.keeper.store.rename_result(&self.keeper.uid, date, name);
            let finished = {
                let host = lock(&self.host);
                host.finished_result().is_some_and(|r| r.date() == date).then(|| host.state().run_id.clone())
            };
            if let Some(run_id) = finished {
                self.name = (run_id, name.to_owned());
            }
            self.history_changed(cx);
        }
        self.history.clone()
    }

    /// Removes the saved result of `date`, in the store at once. Returns the
    /// history.
    pub(super) fn delete_result(&mut self, date: &str, cx: &mut Context<Self>) -> Vec<TypingTestResult> {
        let before = self.history.len();
        self.history.retain(|r| r.date() != date);
        if self.history.len() != before {
            self.keeper.store.delete_result(&self.keeper.uid, date);
            self.history_changed(cx);
        }
        self.history.clone()
    }

    /// The keyboard's stored settings, as they are now. What changed in them
    /// since the last call is taken over; the screen's own writes come back
    /// this way and change nothing.
    pub fn set_prefs(&mut self, prefs: TypingPrefs, cx: &mut Context<Self>) {
        if prefs == self.stored {
            return;
        }
        let old = std::mem::replace(&mut self.stored, prefs.clone());
        if old.memory != prefs.memory {
            self.memory = prefs.memory.clone();
        }
        if old.monkeytype_config != prefs.monkeytype_config {
            self.monkeytype_config = prefs.monkeytype_config.clone();
        }
        if old.baselines != prefs.baselines {
            self.baselines = prefs.baselines.clone();
            self.results_version += 1;
        }
        if old.panel_open != prefs.panel_open {
            self.panel_open = prefs.panel_open;
        }
        let options = prefs.options(self.options.clone());
        if options != self.options {
            self.options = options;
            self.send(Event::Options(self.options.host), cx);
        }
        if old.history != prefs.history && self.history != prefs.history {
            self.history = prefs.history;
            self.history_changed(cx);
            self.show_history(cx);
        }
        let (config, language) = {
            let host = lock(&self.host);
            (host.config().clone(), host.language().to_owned())
        };
        if old.config != prefs.config && config != prefs.config {
            self.send(Event::SetConfig(prefs.config), cx);
        }
        if old.language != prefs.language && language != prefs.language {
            self.send(Event::SetLanguage(prefs.language), cx);
        }
        self.refresh_panel(cx);
        cx.notify();
    }

    /// Reads the logs of the history's runs that are not read yet, which weak
    /// spot training takes its timings from.
    pub(super) fn read_run_logs(&mut self, cx: &mut Context<Self>) {
        let wanted: Vec<String> = self
            .history
            .iter()
            .filter_map(TypingTestResult::run_id)
            .filter(|id| !self.run_logs.contains_key(*id))
            .map(str::to_owned)
            .collect();
        if wanted.is_empty() {
            return;
        }
        let uid = self.keeper.uid.clone();
        let ids = self.services.run_log_ids(uid.clone());
        let services = Arc::clone(&self.services);
        cx.spawn(async move |this, cx| {
            let Ok(saved) = ids.await else { return };
            let mut logs = Vec::new();
            for id in wanted.into_iter().filter(|id| saved.contains(id)) {
                let read = services.run_log(uid.clone(), id.clone()).await.ok().flatten();
                if let Some(log) = read.and_then(|value| RunKeystrokeLog::from_value(&value)) {
                    logs.push((id, log));
                }
            }
            if logs.is_empty() {
                return;
            }
            let _ = this.update(cx, |this, cx| {
                this.run_logs.extend(logs);
                this.send(Event::RunLogs(this.run_logs.clone()), cx);
            });
        })
        .detach();
    }

    /// The saved run logs changed: the ones of the history are read again.
    pub fn reload_run_logs(&mut self, cx: &mut Context<Self>) {
        self.run_logs.clear();
        self.send(Event::RunLogs(RunLogs::new()), cx);
        self.read_run_logs(cx);
    }
}
