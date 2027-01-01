// SPDX-License-Identifier: GPL-2.0-or-later
//! The bar under the connected view: what is open and its state, the
//! language, theme and keyboard layout, the typing view, the typing test and
//! Record, and Disconnect. The sync's state is beside the lock's. Edit turns
//! the three selects into the buttons of their pack windows.

use std::f32::consts::TAU;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, Context, Entity, Font, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, TestSupportExt as _, TextRun, Window, black, div,
};
use pipette_js_json::Value;
use pipette_session::{Connection, Keyboard, Mode, Snapshot};

use super::pack_windows::{open_key_labels, open_language_packs, open_theme_packs};
use super::typing_record::RecordDialog;
use crate::components::{Button, ButtonVariant, ListSide, Select, SelectKind, SelectOption, SelectOptions};
use crate::i18n::Translate as _;
use crate::metrics::{TEXT_XS, space};
use crate::settings::sync::SyncState;
use crate::shell::{StatusBar, status_separator};
use crate::state::hub::{self, HubModel};
use crate::state::{
    AnalyzeOrigin, QWERTY_LAYOUT, TypingView, analyze_model, app_state, settings_sync, typing_model,
};
use crate::theme::{ActivePalette as _, Palette};

pub(super) struct Footer {
    languages: SelectOptions,
    themes: SelectOptions,
    layouts: SelectOptions,
    record: Entity<RecordDialog>,
    /// The selects are replaced by the buttons of their pack windows.
    editing: bool,
    hub: Entity<HubModel>,
    _subscriptions: [Subscription; 9],
}

/// The colour a sync state is told in, `None` where nothing is told.
pub(super) fn sync_color(state: SyncState, palette: &Palette) -> Option<gpui_kit::Rgba> {
    match state {
        SyncState::None => None,
        SyncState::Pending => Some(palette.pending),
        SyncState::Syncing | SyncState::Partial => Some(palette.warning),
        SyncState::Synced => Some(palette.accent),
        SyncState::Error => Some(palette.danger),
    }
}

/// The sync's state, pulsing while it runs.
fn sync_status(cx: &App) -> Option<AnyElement> {
    let model = settings_sync::existing(cx)?;
    let state = model.read(cx).data(cx).state;
    let color = sync_color(state, &cx.palette())?;
    let text = cx.t(&format!("statusBar.sync.{}", state.id()));
    let item = item("sync-status", text.clone())
        .role(Role::Status)
        .aria_label(text)
        .test_support()
        .text_color(color);
    Some(if state == SyncState::Syncing {
        let pulse = Animation::new(Duration::from_secs(2)).repeat();
        item.with_animation("sync-pulse", pulse, |item, delta| {
            item.opacity(0.75 + 0.25 * (delta * TAU).cos())
        })
        .into_any_element()
    } else {
        item.into_any_element()
    })
}

/// Whether the Hub answers, once signed in.
fn hub_status(hub: &Entity<HubModel>, cx: &App) -> Option<impl IntoElement + use<>> {
    let connected = hub.read(cx).status(cx)?;
    let text = cx.t(if connected { "hub.hubConnected" } else { "hub.hubDisconnected" });
    let palette = cx.palette();
    let color = if connected { palette.accent } else { palette.content_muted };
    let item = item("hub-status", text.clone()).role(Role::Status).aria_label(text);
    Some(item.test_support().text_color(color))
}

/// The width `text` takes in the bar.
fn text_width(text: SharedString, window: &mut Window, cx: &App) -> Pixels {
    let family = gpui_kit::component::ActiveTheme::theme(cx).font_family.clone();
    let run = TextRun {
        len: text.len(),
        font: Font { family, ..window.text_style().font() },
        color: black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let size = TEXT_XS.to_pixels(window.rem_size());
    window.text_system().shape_line(text, size, &[run], None).width.ceil()
}

/// A short text of the bar, named for the tests.
fn item(id: &'static str, text: impl Into<SharedString>) -> gpui_kit::Stateful<gpui_kit::Div> {
    let text = text.into();
    div().id(id).flex_shrink_0().whitespace_nowrap().child(text)
}

fn has_active_combo(keyboard: &Keyboard) -> bool {
    (0..usize::from(keyboard.dynamic_counts.combo)).any(|i| keyboard.combo(i).is_some_and(|e| e.output != 0))
}

fn has_active_alt_repeat(keyboard: &Keyboard) -> bool {
    (0..usize::from(keyboard.dynamic_counts.alt_repeat_key))
        .any(|i| keyboard.alt_repeat_key(i).is_some_and(|e| e.enabled))
}

fn has_active_override(keyboard: &Keyboard) -> bool {
    (0..usize::from(keyboard.dynamic_counts.key_override))
        .any(|i| keyboard.key_override(i).is_some_and(|e| e.enabled))
}

impl Footer {
    pub(super) fn new(record: Entity<RecordDialog>, cx: &mut Context<Self>) -> Self {
        let state = app_state(cx);
        let (session, config, appearance, labels, editor) = (
            state.session.clone(),
            state.config.clone(),
            state.appearance.clone(),
            state.labels.clone(),
            state.editor.clone(),
        );
        let layouts = state.layouts.clone();
        let sync = settings_sync::model(cx);
        let hub = hub::model(cx);
        let subscriptions = [
            cx.observe(&session, |this: &mut Self, session, cx| {
                // The next keyboard starts with the selects.
                if matches!(session.read(cx).snapshot().connection, Connection::Disconnected) {
                    this.editing = false;
                }
                cx.notify();
            }),
            cx.observe(&config, |_, _, cx| cx.notify()),
            cx.observe(&appearance, |this: &mut Self, _, cx| this.refresh(cx)),
            cx.observe(&labels, |this: &mut Self, _, cx| this.refresh(cx)),
            cx.observe(&editor, |_, _, cx| cx.notify()),
            cx.observe(&layouts, |_, _, cx| cx.notify()),
            cx.observe(&typing_model(cx), |_, _, cx| cx.notify()),
            cx.observe(&sync, |_, _, cx| cx.notify()),
            cx.observe(&hub, |_, _, cx| cx.notify()),
        ];
        let empty = || SelectOptions::new(Vec::new());
        let mut this = Self {
            languages: empty(),
            themes: empty(),
            layouts: empty(),
            record,
            editing: false,
            hub,
            _subscriptions: subscriptions,
        };
        this.refresh(cx);
        this
    }

    /// Lists the options again: the packs or the language changed.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let state = app_state(cx);
        let (appearance, labels) = (state.appearance.clone(), state.labels.clone());
        let option = |value: &str, name: &str| SelectOption::new(value.to_owned(), name.to_owned());
        let languages = appearance.read(cx).languages();
        self.languages = SelectOptions::new(languages.iter().map(|c| option(&c.value, &c.name)).collect());
        let mut themes: Vec<SelectOption> =
            [("system", "theme.system"), ("light", "theme.light"), ("dark", "theme.dark")]
                .into_iter()
                .map(|(value, key)| SelectOption::new(value, cx.t(key)))
                .collect();
        themes.extend(appearance.read(cx).themes().iter().map(|c| option(&c.value, &c.name)));
        self.themes = SelectOptions::new(themes);
        let choices = labels.read(cx).choices().to_vec();
        let (write, view) = (cx.t("keyLabels.typeKeymapWriteShort"), cx.t("keyLabels.typeViewOnlyShort"));
        let default_name = cx.t("keyLabels.qwertyDefaultName");
        let layouts = choices
            .into_iter()
            .map(|choice| {
                if choice.id == QWERTY_LAYOUT {
                    return SelectOption::new(choice.id, default_name.clone());
                }
                let pack = labels.update(cx, |labels, _| labels.pack(&choice.id));
                let option = SelectOption::new(choice.id, choice.name);
                match pack {
                    Some(pack) if pack.writable().is_some() => option.tag(write.clone(), true),
                    Some(_) => option.tag(view.clone(), false),
                    None => option,
                }
            })
            .collect();
        self.layouts = SelectOptions::new(layouts);
        cx.notify();
    }

    fn lock_status(
        &self,
        snapshot: &Snapshot,
        keyboard: Option<&Keyboard>,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let device = snapshot.connection.mode() == Some(Mode::Device);
        let unlocked = !device || keyboard.is_some_and(Keyboard::unlocked);
        let (key, color) = if unlocked {
            ("statusBar.unlocked", palette.warning)
        } else {
            ("statusBar.locked", palette.accent)
        };
        item("lock-status", cx.t(key)).test_support().text_color(color)
    }

    fn config_value(cx: &App, key: &str, default: &str) -> SharedString {
        app_state(cx).config.read(cx).text(key).unwrap_or(default).to_owned().into()
    }

    fn selects(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Vec<gpui_kit::AnyElement> {
        let language = Self::config_value(cx, "language", "builtin:en");
        let theme = Self::config_value(cx, "theme", "system");
        let layout: SharedString = snapshot
            .settings
            .as_ref()
            .map(|s| s.prefs.keyboard_layout.to_string_lossy().into_owned())
            .unwrap_or_else(|| app_state(cx).editor.read(cx).local_layout().to_owned())
            .into();
        // In place of a stored id no list names, a select shows what is in
        // effect.
        let state = app_state(cx);
        let (appearance, labels) = (state.appearance.read(cx), state.labels.read(cx));
        let unnamed =
            |known: bool, unusable: bool, shown: SharedString| (!known && unusable).then_some(shown);
        // A language the list does not name is kept as chosen and read as
        // English.
        let language_shown = unnamed(
            appearance.languages().iter().any(|choice| language == choice.value.as_str()),
            true,
            "English".into(),
        );
        let theme_shown = unnamed(
            ["system", "light", "dark"].contains(&theme.as_ref())
                || appearance.themes().iter().any(|choice| theme == choice.value.as_str()),
            appearance.theme_problem().exists(),
            cx.t("theme.system"),
        );
        let layout_shown = unnamed(
            labels.choices().iter().any(|choice| layout == choice.id.as_str()),
            labels.problem().exists(),
            "QWERTY".into(),
        );
        let mut language =
            Select::new("language-select", cx.t("i18n.modalTitle"), self.languages.clone(), language)
                .kind(SelectKind::Footer)
                .opens(ListSide::Above)
                .on_change(|value, _, cx| set_config("language", value, cx));
        let mut theme = Select::new("theme-select", cx.t("themePacks.title"), self.themes.clone(), theme)
            .kind(SelectKind::Footer)
            .opens(ListSide::Above)
            .on_change(|value, _, cx| set_config("theme", value, cx));
        let mut select =
            Select::new("layout-select", cx.t("keyLabels.title"), self.layouts.clone(), layout.clone())
                .kind(SelectKind::Footer)
                .opens(ListSide::Above)
                .on_change(|value, _, cx| {
                    let editor = app_state(cx).editor.clone();
                    editor.update(cx, |editor, cx| editor.pick_layout(value, cx));
                });
        // The closed trigger shows the stored name without "(Default)".
        if layout.as_ref() == QWERTY_LAYOUT {
            let name = labels.choices().iter().find(|c| c.id == QWERTY_LAYOUT).map(|c| c.name.clone());
            select = select.trigger_name(name.unwrap_or_else(|| "QWERTY".to_owned()));
        }
        if let Some(name) = language_shown {
            language = language.trigger_name(name);
        }
        if let Some(name) = theme_shown {
            theme = theme.trigger_name(name);
        }
        if let Some(name) = layout_shown {
            select = select.trigger_name(name);
        }
        vec![language.into_any_element(), theme.into_any_element(), select.into_any_element()]
    }

    /// The selects, or the buttons of their windows, and the Edit button.
    fn quick_settings(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let choices = if self.editing {
            let window = |id: &'static str, key: &str, open: fn(&mut Window, &mut App), cx: &App| {
                Button::new(id, cx.t(key))
                    .variant(ButtonVariant::StatusBarInactive)
                    .on_click(move |_, window, cx| open(window, cx))
                    .into_any_element()
            };
            vec![
                window("quick-settings-language", "i18n.modalTitle", open_language_packs, cx),
                window("quick-settings-theme", "themePacks.title", open_theme_packs, cx),
                window("quick-settings-key-labels", "keyLabels.title", open_key_labels, cx),
            ]
        } else {
            self.selects(snapshot, cx)
        };
        let (label, variant) = if self.editing {
            ("common.done", ButtonVariant::StatusBarEditing)
        } else {
            ("common.edit", ButtonVariant::StatusBarInactive)
        };
        let edit = Button::new("quick-edit-button", cx.t(label)).variant(variant).on_click(cx.listener(
            |this, _, _, cx| {
                this.editing = !this.editing;
                cx.notify();
            },
        ));
        // The selects are what may be cut short: down to 64 pixels each, with
        // two gaps between them. In a bar too narrow even then they lie over
        // the last texts of the left, which the bar's own colour hides, so that
        // none shows between them.
        let mut group = div()
            .flex()
            .items_center()
            .gap(space(2.))
            .bg(cx.palette().surface_alt)
            .pl(space(2.))
            .ml(space(-2.))
            .children(choices);
        if !self.editing {
            group = group.min_w(space(54.));
        }
        // A narrower gap before Edit than the rest of the bar keeps.
        [group.into_any_element(), div().ml(space(-1.)).child(edit).into_any_element()]
    }
}

fn set_config(key: &'static str, value: &SharedString, cx: &mut App) {
    let config = app_state(cx).config.clone();
    let value = Value::from(value.as_ref());
    config.update(cx, |config, cx| config.set(key, value, cx));
}

/// The View, Test and Record buttons of a keyboard with a matrix to watch.
fn typing_buttons(record: &Entity<RecordDialog>, recording: bool, cx: &App) -> [Button; 3] {
    let model = typing_model(cx);
    let shown = model.read(cx).shown(cx);
    let button = |id: &'static str, label: &str, active: bool| {
        let variant = if active { ButtonVariant::StatusBarActive } else { ButtonVariant::StatusBarInactive };
        Button::new(id, cx.t(label)).variant(variant)
    };
    let view = {
        let model = model.clone();
        let active = model.read(cx).stored_view_only(cx);
        button("view-only-button", "statusBar.typingViewShort", active)
            .aria_label(cx.t("editor.typingTest.viewOnly"))
            .on_click(move |_, _, cx| model.update(cx, |model, cx| model.toggle_view(cx)))
    };
    let test = {
        let on = shown == TypingView::Test;
        let (label, name) = if on {
            ("statusBar.typingTestExitShort", "editor.typingTest.exitTypingMode")
        } else {
            ("statusBar.typingTestShort", "editor.typingTest.switchToTypingMode")
        };
        button("typing-test-button", label, on)
            .aria_label(cx.t(name))
            .pressed(on)
            .on_click(move |_, _, cx| model.update(cx, |model, cx| model.toggle_test(cx)))
    };
    let record = record.clone();
    let record = button("typing-record-button", "statusBar.typingRecordShort", recording)
        .on_click(move |_, _, cx| record.update(cx, RecordDialog::open));
    [view, test, record]
}

/// Analyze, from the editor or from the typing test, which it returns to.
/// The one under a test takes no click while it runs, and neither does
/// while a Key Label is being written to the keymap.
fn analyze_button(testing: bool, cx: &App) -> Button {
    let (id, origin) = if testing {
        ("status-view-analytics", AnalyzeOrigin::Test)
    } else {
        ("status-analyze-button", AnalyzeOrigin::Editor)
    };
    Button::new(id, cx.t("app.analyzeTab"))
        .variant(ButtonVariant::StatusBarInactive)
        .disabled(testing && typing_model(cx).read(cx).running() || app_state(cx).editor.read(cx).applying())
        .on_click(move |_, _, cx| analyze_model(cx).update(cx, |analyze, cx| analyze.open(origin, cx)))
}

impl Render for Footer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = Arc::clone(app_state(cx).session.read(cx).snapshot());
        let keyboard = snapshot.keyboard.clone();
        let keyboard = keyboard.as_deref();
        let mode = snapshot.connection.mode();
        let settings = snapshot.settings.as_ref();
        let name = match &snapshot.connection {
            Connection::Disconnected => String::new(),
            other => other.device().map(|d| d.info.product_name.clone()).unwrap_or_default(),
        };
        let name = if name.is_empty() { "Unknown".to_owned() } else { name };
        // The name gives way first, from its own width down to 40 pixels.
        let device_name = div()
            .id("status-device-name")
            .test_support()
            .w(space(10.))
            .flex_grow(1.)
            .max_w(text_width(name.clone().into(), window, cx))
            .truncate()
            .child(name);
        let separator = |cx: &App| status_separator(cx);
        let mut bar = StatusBar::new("status-bar").left(device_name);
        let loaded = app_state(cx).layouts.read(cx).loaded_label().to_owned();
        let loaded = Some(loaded)
            .filter(|label| !label.is_empty())
            .or_else(|| snapshot.file.as_ref().map(|file| file.label.clone()));
        if let Some(label) = loaded {
            bar = bar.left(separator(cx)).left(item("loaded-label", label).test_support());
        }
        bar = bar.left(separator(cx));
        let testing = typing_model(cx).read(cx).shown(cx) == TypingView::Test;
        if app_state(cx).editor.read(cx).auto_advance(cx) {
            let text = cx.t("statusBar.autoAdvance");
            bar = bar.left(item("auto-advance-status", text).test_support()).left(separator(cx));
        }
        if let (Some(keyboard), Some(mode)) = (keyboard, mode) {
            let capabilities = keyboard.capabilities(mode);
            let badges = [
                ("combo-status", "editor.combo.title", capabilities.combo && has_active_combo(keyboard)),
                (
                    "alt-repeat-key-status",
                    "editor.altRepeatKey.title",
                    capabilities.alt_repeat_key && has_active_alt_repeat(keyboard),
                ),
                (
                    "key-override-status",
                    "editor.keyOverride.title",
                    capabilities.key_override && has_active_override(keyboard),
                ),
            ];
            for (id, key, shown) in badges {
                if shown {
                    let text = cx.t(key);
                    bar = bar.left(item(id, text).test_support()).left(separator(cx));
                }
            }
        }
        if snapshot.matrix.tester && !testing {
            let text = cx.t("editor.keyTester.title");
            bar = bar.left(item("matrix-status", text).test_support()).left(separator(cx));
        }
        if testing {
            let text = cx.t("editor.typingTest.title");
            bar = bar.left(item("typing-test-status", text).test_support()).left(separator(cx));
        }
        bar = bar.left(self.lock_status(&snapshot, keyboard, cx));
        if let Some(sync) = sync_status(cx) {
            bar = bar.left(separator(cx)).left(sync);
        }
        if let Some(status) = hub_status(&self.hub, cx) {
            bar = bar.left(separator(cx)).left(status);
        }
        let recording = settings.is_some_and(|s| s.prefs.typing_record_enabled);
        if recording {
            let text = cx.t("editor.typingTest.recordingIndicator");
            let color = cx.palette().accent;
            bar =
                bar.left(separator(cx)).left(item("recording-status", text).test_support().text_color(color));
        }

        let [choices, edit] = self.quick_settings(&snapshot, cx);
        bar = bar.right(choices).right(edit).right(separator(cx)).right(analyze_button(testing, cx));
        let tester = keyboard.zip(mode).is_some_and(|(k, m)| k.capabilities(m).matrix_tester);
        if tester {
            let palette = cx.palette();
            let group = item("typing-group", cx.t("statusBar.typingGroup")).text_color(palette.content_muted);
            let [view, test, record] = typing_buttons(&self.record, recording, cx);
            bar = bar.right(separator(cx)).right(group);
            // The typing view is entered from the editor only.
            if !testing {
                bar = bar.right(view);
            }
            bar = bar.right(test).right(record);
        }
        // Leaving the test comes before disconnecting.
        if testing {
            return bar;
        }
        let disconnect = Button::new("disconnect-button", cx.t("common.disconnect"))
            .variant(ButtonVariant::StatusBarDanger)
            .on_click(|_, _, cx| {
                let editor = app_state(cx).editor.clone();
                editor.update(cx, |editor, cx| editor.disconnect(cx));
            });
        bar.right(separator(cx)).right(disconnect)
    }
}
