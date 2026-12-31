// SPDX-License-Identifier: GPL-2.0-or-later
//! The theme, the language and the zoom: what the app config and the open
//! keyboard ask for, with the installed packs, applied to the whole app.

use std::sync::Arc;

use gpui_kit::{App, AppContext as _, Context, Entity, Subscription};
use pipette_i18n::Catalog;
use pipette_js_json::{JsString, Value};
use pipette_keyboard_stores::StoreContext;
use pipette_pack_stores::i18n::{self as language_packs, BUILTIN_ENGLISH_PACK_ID};
use pipette_pack_stores::theme as theme_packs;
use pipette_session::Mode;

use super::config::ConfigModel;
use super::packs::{ListProblem, PackKind};
use super::session::SessionModel;
use crate::theme::{self, ThemePack, ThemeSelection};
use crate::{i18n, zoom};

/// The config value of the built-in English texts.
pub const BUILTIN_LANGUAGE: &str = "builtin:en";
const PACK_PREFIX: &str = "pack:";

/// One entry of the footer's theme or language select.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackChoice {
    /// The config value: `pack:{id}` for an installed pack.
    pub value: String,
    pub name: String,
}

pub struct AppearanceModel {
    stores: StoreContext,
    config: Entity<ConfigModel>,
    session: Entity<SessionModel>,
    themes: Vec<PackChoice>,
    languages: Vec<PackChoice>,
    theme: Option<String>,
    language: Option<String>,
    /// The lists of the language and theme packs that cannot be used.
    pub(super) language_problem: ListProblem,
    pub(super) theme_problem: ListProblem,
    /// A theme that is not installed is on screen.
    previewing: bool,
    /// Whether the keymap editor is what shows a keyboard.
    editor_on_screen: bool,
    _subscriptions: [Subscription; 2],
}

fn text_of(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::to_owned)
}

fn theme_choices(stores: &StoreContext) -> Vec<PackChoice> {
    let metas = theme_packs::list_metas(stores).unwrap_or_else(|err| {
        log::warn!("The theme packs could not be listed: {err:?}");
        Vec::new()
    });
    metas
        .iter()
        .filter_map(|meta| {
            let id = text_of(meta.get("id"))?;
            Some(PackChoice { value: format!("{PACK_PREFIX}{id}"), name: text_of(meta.get("name"))? })
        })
        .collect()
}

/// The enabled language packs, in the order of the store, and English.
fn language_choices(stores: &StoreContext) -> Vec<PackChoice> {
    let metas = language_packs::list_metas(stores).unwrap_or_else(|err| {
        log::warn!("The language packs could not be listed: {err:?}");
        Vec::new()
    });
    let mut choices: Vec<PackChoice> = Vec::new();
    for meta in &metas {
        if meta.get("enabled") != Some(&Value::Bool(true)) {
            continue;
        }
        let (Some(id), Some(name)) = (text_of(meta.get("id")), text_of(meta.get("name"))) else { continue };
        let value = if id == BUILTIN_ENGLISH_PACK_ID {
            BUILTIN_LANGUAGE.to_owned()
        } else {
            format!("{PACK_PREFIX}{id}")
        };
        choices.push(PackChoice { value, name });
    }
    if !choices.iter().any(|choice| choice.value == BUILTIN_LANGUAGE) {
        choices.push(PackChoice { value: BUILTIN_LANGUAGE.to_owned(), name: "English".to_owned() });
    }
    choices
}

/// Whether the store holds the language pack of the config value `value` as
/// deleted or disabled. A pack the list does not name at all may only be
/// missing from a list that was damaged, or has not arrived yet.
fn language_removed(stores: &StoreContext, value: &str) -> bool {
    let Some(id) = value.strip_prefix(PACK_PREFIX) else { return false };
    let Ok(metas) = language_packs::list_all_metas(stores) else { return false };
    metas
        .iter()
        .find(|meta| meta.id().and_then(JsString::as_str) == Some(id))
        .is_some_and(|meta| meta.is_deleted() || meta.get("enabled") != Some(&Value::Bool(true)))
}

/// The theme of a config value; a pack that cannot be read follows the
/// system.
fn selection_of(stores: &StoreContext, value: &str) -> ThemeSelection {
    match value {
        "light" => ThemeSelection::Light,
        "dark" => ThemeSelection::Dark,
        _ => {
            let Some(id) = value.strip_prefix(PACK_PREFIX) else { return ThemeSelection::System };
            let record = theme_packs::get_pack(stores, &JsString::from(id));
            let pack = record.map_err(|err| format!("{err:?}")).and_then(|record| {
                let pack = record.get("pack").ok_or_else(|| "no pack".to_owned())?;
                ThemePack::from_value(pack).map_err(|err| err.to_string())
            });
            match pack {
                Ok(pack) => ThemeSelection::Pack { id: id.to_owned(), pack: Arc::new(pack) },
                Err(err) => {
                    log::warn!("The theme pack {id} could not be read: {err}");
                    ThemeSelection::System
                }
            }
        }
    }
}

/// The texts of a config value; a pack that cannot be read leaves English.
fn catalog_of(stores: &StoreContext, value: &str) -> Catalog {
    let Some(id) = value.strip_prefix(PACK_PREFIX) else { return Catalog::english() };
    match language_packs::get_pack(stores, &JsString::from(id)) {
        Ok(record) => match record.get("pack") {
            Some(pack) => Catalog::with_pack(id, pack),
            None => Catalog::english(),
        },
        Err(err) => {
            log::warn!("The language pack {id} could not be read: {err:?}");
            Catalog::english()
        }
    }
}

impl AppearanceModel {
    pub fn new(
        stores: StoreContext,
        config: Entity<ConfigModel>,
        session: Entity<SessionModel>,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            let subscriptions = [
                cx.observe(&config, |this: &mut Self, _, cx| this.apply(cx)),
                cx.observe(&session, |this: &mut Self, _, cx| this.apply_zoom(cx)),
            ];
            let mut this = Self {
                themes: theme_choices(&stores),
                languages: language_choices(&stores),
                language_problem: ListProblem::of(&stores, PackKind::Language),
                theme_problem: ListProblem::of(&stores, PackKind::Theme),
                stores,
                config,
                session,
                theme: None,
                language: None,
                previewing: false,
                editor_on_screen: true,
                _subscriptions: subscriptions,
            };
            this.drop_removed_language(cx);
            this.apply(cx);
            this
        })
    }

    /// The installed theme packs, in their order.
    pub fn themes(&self) -> &[PackChoice] {
        &self.themes
    }

    pub fn languages(&self) -> &[PackChoice] {
        &self.languages
    }

    /// The installed packs changed: lists them again and reads the chosen
    /// ones again.
    pub fn packs_changed(&mut self, cx: &mut Context<Self>) {
        self.themes = theme_choices(&self.stores);
        self.languages = language_choices(&self.stores);
        self.language_problem.follow(&self.stores, PackKind::Language);
        self.theme_problem.follow(&self.stores, PackKind::Theme);
        self.drop_removed_language(cx);
        self.theme = None;
        self.language = None;
        self.apply(cx);
        cx.notify();
    }

    pub fn language_problem(&self) -> &ListProblem {
        &self.language_problem
    }

    pub fn theme_problem(&self) -> &ListProblem {
        &self.theme_problem
    }

    /// The user has read what is said about the list of `kind`.
    pub fn dismiss_problem(&mut self, kind: PackKind, cx: &mut Context<Self>) {
        match kind {
            PackKind::Language => self.language_problem.dismiss(),
            PackKind::Theme => self.theme_problem.dismiss(),
            PackKind::KeyLabels => {}
        }
        cx.notify();
    }

    /// Shows the colors of a theme that is not installed, until
    /// [`Self::end_preview`].
    pub fn preview(&mut self, pack: Arc<ThemePack>, cx: &mut Context<Self>) {
        self.previewing = true;
        theme::set_selection(ThemeSelection::Pack { id: "preview".to_owned(), pack }, cx);
    }

    /// Goes back to the chosen theme.
    pub fn end_preview(&mut self, cx: &mut Context<Self>) {
        self.previewing = false;
        self.theme = None;
        self.apply(cx);
    }

    /// A language pack in use that was deleted or disabled, here or on
    /// another computer, leaves English chosen.
    fn drop_removed_language(&mut self, cx: &mut Context<Self>) {
        let chosen = self.config.read(cx).text("language");
        if chosen.is_some_and(|value| language_removed(&self.stores, value)) {
            self.config.update(cx, |config, cx| config.set("language", Value::from(BUILTIN_LANGUAGE), cx));
        }
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        let config = self.config.read(cx);
        let theme = config.text("theme").unwrap_or("system").to_owned();
        let language = config.text("language").unwrap_or(BUILTIN_LANGUAGE).to_owned();
        // The preview stays until it ends, whatever changes meanwhile.
        if !self.previewing && self.theme.as_ref() != Some(&theme) {
            theme::set_selection(selection_of(&self.stores, &theme), cx);
            self.theme = Some(theme);
            cx.notify();
        }
        if self.language.as_ref() != Some(&language) {
            i18n::set_catalog(catalog_of(&self.stores, &language), cx);
            self.language = Some(language);
            cx.notify();
        }
        self.apply_zoom(cx);
    }

    /// The zoom follows the view on screen ([`super::TypingModel`] tells).
    pub(super) fn set_editor_on_screen(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.editor_on_screen != on {
            self.editor_on_screen = on;
            self.apply_zoom(cx);
        }
    }

    /// A connected keyboard in the editor has a zoom of its own when one is
    /// set; everything else has the app's.
    fn apply_zoom(&mut self, cx: &mut Context<Self>) {
        let app = self.config.read(cx).number("zoomFactor");
        let snapshot = self.session.read(cx).snapshot();
        let keyboard = snapshot
            .settings
            .as_ref()
            .filter(|_| self.editor_on_screen && snapshot.connection.mode() == Some(Mode::Device))
            .and_then(|s| s.prefs.key_editor_zoom);
        let percent = keyboard.or(app).unwrap_or(f64::from(zoom::ZOOM_FACTOR_DEFAULT));
        // The setter keeps the value in range.
        let percent = percent.round().clamp(0., 1000.) as u32;
        let percent = percent.clamp(zoom::ZOOM_FACTOR_MIN, zoom::ZOOM_FACTOR_MAX);
        if zoom::zoom_factor(cx) != percent {
            zoom::set_zoom_factor(percent, cx);
        }
    }
}
