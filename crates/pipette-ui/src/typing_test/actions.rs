// SPDX-License-Identifier: GPL-2.0-or-later
//! What the user does with the screen: the controls, the settings panel and
//! the dialogs.

use std::rc::Rc;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{AppContext as _, Context, ScrollHandle, SharedString, Window};
use pipette_js_json::Value;
use pipette_typing_test::config::{
    DEFAULT_LANGUAGE, Mode, TypingTestConfig, clamp_display_lines, clamp_font_size,
};
use pipette_typing_test::history::{ComparisonBaseline, condition_key, matching_results};
use pipette_typing_test::host::Event;
use pipette_typing_test::results::TypingTestResult;
use pipette_typing_test::weak_spot::profile::{WeakSpotGateInfo, WeakSpotStatus};

use super::comparison::ComparisonDialog;
use super::config_ops::{Pattern, import_config, tatoeba_config};
use super::history::HistoryDialog;
use super::language::{Current, LanguageDialog};
use super::panel::PanelModel;
use super::ports::{Followed, lock, now};
use super::screen::{Dialog, TypingOptions, TypingScreen};
use super::services::MONKEYTYPE;
use super::settings::{TypingPrefs, field};

/// Whether the config is one to go back to from an imported or sentence
/// text.
fn is_monkeytype(config: &TypingTestConfig) -> bool {
    matches!(config.mode, Mode::Words { .. } | Mode::Time { .. } | Mode::Quote { .. })
}

/// The panel before the host has been asked anything.
pub(super) fn initial_model(
    prefs: &TypingPrefs,
    options: &TypingOptions,
    layers: &[SharedString],
) -> PanelModel {
    PanelModel {
        config: prefs.config.clone(),
        language: prefs.language.clone(),
        loading: false,
        text_name: None,
        text_romaji_capable: false,
        layers: layers.to_vec(),
        base_layer: 0,
        lines: options.lines,
        font_size: options.font_size as u32,
        comparison: ComparisonBaseline::default().kind,
        weak_spot: WeakSpotGateInfo {
            applicable: false,
            status: WeakSpotStatus::Unavailable,
            top_weak_tokens: None,
            weak_token_count: None,
        },
        save_unnamed: options.host.save_unnamed,
        show_controls: options.show_controls,
        show_stats: options.show_stats,
        show_keymap: options.show_keymap,
        open: prefs.panel_open,
    }
}

impl TypingScreen {
    // --- The panel ---

    /// Gives the keys back to the test after a click beside it: a control
    /// takes the focus with it.
    pub(super) fn keep_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            return;
        }
        // After the control has dealt with its own focus.
        let focus = self.focus.clone();
        window.defer(cx, move |window, cx| window.focus(&focus, cx));
    }

    /// The baseline chosen for the current condition.
    pub(super) fn baseline(&self, condition: &str) -> ComparisonBaseline {
        self.baselines.get(condition).and_then(ComparisonBaseline::from_value).unwrap_or_default()
    }

    /// Gives the panel what it shows now.
    pub(super) fn refresh_panel(&mut self, cx: &mut Context<Self>) {
        let now = now(self.clock.as_ref());
        let model = {
            let mut host = lock(&self.host);
            let weak_spot = host.weak_spot_gate(now);
            let state = host.state();
            let condition =
                condition_key(host.config(), host.language(), Some(state.weak_spot_profile.is_some()));
            PanelModel {
                config: host.config().clone(),
                language: host.language().to_owned(),
                loading: host.is_language_loading(),
                text_name: state.current_quote.as_ref().map(|q| q.source.to_string_lossy().into_owned()),
                text_romaji_capable: state.romaji_capable,
                layers: self.layers.clone(),
                base_layer: host.base_layer(),
                lines: self.options.lines,
                font_size: self.options.font_size as u32,
                comparison: self.baseline(&condition).kind,
                weak_spot,
                save_unnamed: self.options.host.save_unnamed,
                show_controls: self.options.show_controls,
                show_stats: self.options.show_stats,
                show_keymap: self.options.show_keymap,
                open: self.panel_open,
            }
        };
        self.panel.update(cx, |panel, cx| panel.set_model(model, cx));
    }

    /// Refreshes the panel when the run it describes is another: typing
    /// changes nothing it shows.
    pub(super) fn follow_panel(&mut self, cx: &mut Context<Self>) {
        let changed = {
            let host = lock(&self.host);
            let state = host.state();
            let shown = self.panel.read(cx).model();
            shown.config != *host.config()
                || shown.language != host.language()
                || shown.loading != host.is_language_loading()
                || shown.text_romaji_capable != state.romaji_capable
                || shown.text_name.as_deref().map(str::as_bytes)
                    != state
                        .current_quote
                        .as_ref()
                        .map(|q| q.source.to_string_lossy())
                        .as_deref()
                        .map(str::as_bytes)
        };
        if changed {
            self.refresh_panel(cx);
        }
    }

    /// Takes a config the user chose: it drops the paused test of another
    /// text and is stored with what it goes back to.
    pub(super) fn apply_config(&mut self, config: TypingTestConfig, cx: &mut Context<Self>) {
        let previous = lock(&self.host).config().clone();
        if let (Some(memory), Mode::FileImport { text_id }) = (&self.memory, &config.mode)
            && memory.text_id != *text_id
        {
            self.drop_memory();
        }
        self.toggles.remember(&config);
        let mut fields = field("typingTestConfig", config.to_value());
        let back = [&config, &previous].into_iter().find(|c| is_monkeytype(c));
        if let Some(back) = back {
            self.monkeytype_config = Some(back.clone());
            fields.insert("typingTestMonkeytypeConfig", back.to_value());
        }
        self.write(fields);
        self.send(Event::SetConfig(config), cx);
    }

    pub(super) fn switch_pattern(&mut self, pattern: Pattern, cx: &mut Context<Self>) {
        let current = lock(&self.host).config().clone();
        let config = self.toggles.switch(&current, pattern);
        self.apply_config(config, cx);
    }

    /// Plays the word list `language`, going back from an imported or
    /// sentence text to the config used before it.
    pub(super) fn choose_language(&mut self, language: &str, cx: &mut Context<Self>) {
        if !is_monkeytype(lock(&self.host).config()) {
            let config = self.monkeytype_config.clone().unwrap_or_default();
            self.apply_config(config, cx);
        }
        self.save_language = true;
        self.send(Event::SetLanguage(language.to_owned()), cx);
    }

    pub(super) fn choose_import(&mut self, text_id: &str, cx: &mut Context<Self>) {
        let config = import_config(lock(&self.host).config(), text_id);
        self.apply_config(config, cx);
    }

    pub(super) fn choose_sentences(&mut self, language: &str, cx: &mut Context<Self>) {
        let config = tatoeba_config(lock(&self.host).config(), language);
        self.apply_config(config, cx);
    }

    /// Back to the words of english, when the text in play is gone.
    pub(super) fn reset_choice(&mut self, cx: &mut Context<Self>) {
        self.apply_config(TypingTestConfig::default(), cx);
        self.choose_language(DEFAULT_LANGUAGE, cx);
    }

    /// The run forgets its copies of packs that changed on disk.
    pub(super) fn drop_pack(&mut self, provider: &str, name: Option<&str>) {
        let mut host = lock(&self.host);
        let library = host.library_mut();
        match (provider, name) {
            (MONKEYTYPE, Some(name)) => library.remove_language(name),
            (MONKEYTYPE, None) => {}
            (_, language) => library.clear_tatoeba_packs(language),
        }
    }

    pub(super) fn set_base_layer(&mut self, layer: u32, cx: &mut Context<Self>) {
        self.send(Event::SetBaseLayer(layer), cx);
        // The view only mode shows the layer the session follows.
        if let Some((session, snapshot)) = &self.closer.session
            && self.options.host.view_only
        {
            session.on(snapshot).set_base_layer(layer);
        }
        self.refresh_panel(cx);
    }

    /// Writes a changed display setting and draws with it.
    fn set_display(&mut self, key: &str, value: impl Into<Value>, cx: &mut Context<Self>) {
        self.write(field(key, value));
        self.refresh_panel(cx);
        cx.notify();
    }

    pub(super) fn set_lines(&mut self, lines: u32, cx: &mut Context<Self>) {
        let lines = clamp_display_lines(f64::from(lines));
        self.options.lines = lines as u32;
        self.set_display("typingTestDisplayLines", lines, cx);
    }

    pub(super) fn set_font_size(&mut self, size: u32, cx: &mut Context<Self>) {
        let size = clamp_font_size(f64::from(size));
        self.options.font_size = size as f32;
        self.set_display("typingTestFontSize", size, cx);
    }

    pub(super) fn set_show_controls(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.options.show_controls = shown;
        self.set_display("typingTestHideControls", !shown, cx);
    }

    pub(super) fn set_show_stats(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.options.show_stats = shown;
        self.set_display("typingTestHideStatsRow", !shown, cx);
    }

    pub(super) fn set_show_keymap(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.options.show_keymap = shown;
        self.set_display("typingTestHideKeymap", !shown, cx);
    }

    pub(super) fn set_panel_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.panel_open = open;
        self.set_display("typingTestSettingsPanelOpen", open, cx);
    }

    pub(super) fn set_save_unnamed(&mut self, on: bool, cx: &mut Context<Self>) {
        self.options.host.save_unnamed = on;
        self.send(Event::Options(self.options.host), cx);
        self.set_display("typingTestSaveUnnamed", on, cx);
    }

    pub(super) fn set_baseline(
        &mut self,
        condition: String,
        baseline: ComparisonBaseline,
        cx: &mut Context<Self>,
    ) {
        self.baselines.insert(condition.as_str(), baseline.to_value());
        let baselines = Value::Object(self.baselines.clone());
        self.set_display("typingTestComparisonBaselines", baselines, cx);
    }

    /// Reads every keyboard's results, for a pinned baseline.
    pub(super) fn read_pool(&mut self, cx: &mut Context<Self>) {
        let answer = self.services.all_results();
        cx.spawn(async move |this, cx| {
            let results = answer.await;
            // Gone with the screen.
            let _ = this.update(cx, |this, cx| {
                let results: Vec<TypingTestResult> =
                    results.iter().filter_map(TypingTestResult::from_value).collect();
                this.pool = Rc::new(results);
                this.results_version += 1;
                if let Some(Dialog::Comparison(dialog)) = &this.dialog {
                    let matching = this.matching_pool();
                    dialog.update(cx, |dialog, cx| dialog.set_pool(matching, cx));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Every keyboard's results of the current condition.
    fn matching_pool(&self) -> Vec<TypingTestResult> {
        let host = lock(&self.host);
        let active = host.state().weak_spot_profile.is_some();
        matching_results(&self.pool, host.config(), host.language(), None, Some(active))
            .into_iter()
            .cloned()
            .collect()
    }

    // --- Dialogs ---

    pub(super) fn open_language(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = {
            let host = lock(&self.host);
            Current::of(host.config(), host.language())
        };
        let screen = cx.weak_entity();
        let services = std::sync::Arc::clone(&self.services);
        let dialog = cx.new(|cx| LanguageDialog::new(screen, services, current, window, cx));
        self.dialog = Some(Dialog::Language(dialog));
        cx.notify();
    }

    pub(super) fn open_romaji(&mut self, cx: &mut Context<Self>) {
        self.dialog = Some(Dialog::Romaji(ScrollHandle::new()));
        cx.notify();
    }

    pub(super) fn open_weak_spot(&mut self, cx: &mut Context<Self>) {
        self.dialog = Some(Dialog::WeakSpot(ScrollHandle::new()));
        cx.notify();
    }

    pub(super) fn open_comparison(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let condition = {
            let host = lock(&self.host);
            let active = host.state().weak_spot_profile.is_some();
            condition_key(host.config(), host.language(), Some(active))
        };
        let baseline = self.baseline(&condition);
        let pool = self.matching_pool();
        let screen = cx.weak_entity();
        let dialog = cx.new(|_| ComparisonDialog::new(screen, condition, baseline, pool));
        self.dialog = Some(Dialog::Comparison(dialog));
        self.read_pool(cx);
        cx.notify();
    }

    pub(super) fn open_history(&mut self, cx: &mut Context<Self>) {
        let screen = cx.weak_entity();
        let services = std::sync::Arc::clone(&self.services);
        let uid = self.keeper.uid.clone();
        let device = self.device_name.clone();
        let results = self.history.clone();
        let now_ms = self.clock.now_ms() as f64;
        let dialog = cx.new(|cx| HistoryDialog::new(screen, services, uid, device, results, now_ms, cx));
        self.dialog = Some(Dialog::History(dialog));
        cx.notify();
    }

    /// Opens the history with the keystroke timeline of a run, as the
    /// analysis view asks for it.
    pub fn show_run_timeline(&mut self, run_id: &str, cx: &mut Context<Self>) {
        self.open_history(cx);
        if let Some(Dialog::History(dialog)) = &self.dialog {
            dialog.update(cx, |dialog, cx| dialog.open_timeline(run_id.to_owned(), cx));
        }
    }

    pub(super) fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    // --- Controls ---

    pub(super) fn restart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.send(Event::Restart { countdown: false }, cx);
    }

    pub(super) fn pause(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let now = now(self.clock.as_ref());
        let followed = {
            let mut outcome = lock(&self.host).handle(Event::Pause, now);
            for event in std::mem::take(&mut outcome.events) {
                self.keeper.recorder.event(event);
            }
            if let Some(memory) = &outcome.save_memory {
                self.memory = Some(memory.clone());
            }
            self.keeper.keep(&outcome);
            Followed::of(outcome)
        };
        self.after(followed, cx);
    }

    pub(super) fn ask_resume(&mut self, cx: &mut Context<Self>) {
        self.dialog = Some(Dialog::Resume);
        cx.notify();
    }

    pub(super) fn resume(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_dialog(window, cx);
        if let Some(memory) = self.memory.clone() {
            self.send(Event::Restore { memory, resume: true }, cx);
        }
    }

    /// Drops the paused test and starts the text again.
    pub(super) fn restart_from_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_dialog(window, cx);
        self.drop_memory();
        self.send(Event::Restart { countdown: false }, cx);
    }

    pub(super) fn ask_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx));
        let name = self.current_name();
        input.update(cx, |input, cx| input.set_value(name, window, cx));
        let enter = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.save_name(window, cx);
            }
        });
        self.dialog = Some(Dialog::Name { input, _enter: enter });
        cx.notify();
    }

    /// The name given to the finished run shown.
    pub(super) fn current_name(&self) -> String {
        let run_id = lock(&self.host).state().run_id.clone();
        if self.name.0 == run_id { self.name.1.clone() } else { String::new() }
    }

    pub(super) fn save_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Dialog::Name { input, .. }) = &self.dialog else { return };
        let name = input.read(cx).value().trim().to_owned();
        self.close_dialog(window, cx);
        self.name = (lock(&self.host).state().run_id.clone(), name.clone());
        self.send(Event::Name(name), cx);
    }
}
