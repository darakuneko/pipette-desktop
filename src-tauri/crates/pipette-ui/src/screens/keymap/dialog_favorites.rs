// SPDX-License-Identifier: GPL-2.0-or-later
//! The favorites column of the entry and macro dialogs: made with its dialog,
//! told what the draft holds, and putting what is loaded into the draft.

use std::sync::Arc;

use gpui_kit::{AppContext as _, Context, Entity, Subscription, Window};
use pipette_keyboard_data::MacroAction;
use pipette_keyboard_data::macros::is_valid_macro_text;
use pipette_keyboard_stores::FavoriteType;
use pipette_session::Keyboard;

use super::KeymapPane;
use super::dialogs::{Dialog, View};
use super::favorites::FavoritesPanel;
use crate::picker::entries::EntryKind;
use crate::state::favorites::{FavoriteValue, FavoritesModel, Loaded};

pub(super) struct Favorites {
    pub(super) panel: Entity<FavoritesPanel>,
    model: Entity<FavoritesModel>,
    _loaded: Subscription,
}

impl KeymapPane {
    /// The favorites column of the dialog of an entry of `kind`.
    pub(super) fn favorites(
        kind: EntryKind,
        keyboard: &Keyboard,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Favorites {
        let kind = match kind {
            EntryKind::TapDance => FavoriteType::TapDance,
            EntryKind::Combo => FavoriteType::Combo,
            EntryKind::KeyOverride => FavoriteType::KeyOverride,
            EntryKind::AltRepeatKey => FavoriteType::AltRepeatKey,
            EntryKind::Macro => FavoriteType::Macro,
        };
        let table = Arc::new(keyboard.table.clone());
        let model = FavoritesModel::new(kind, table, keyboard.data.vial_protocol as i32, cx);
        let panel = cx.new(|cx| FavoritesPanel::new(model.clone(), window, cx));
        let loaded = cx.subscribe_in(&model, window, |this, _, loaded: &Loaded, window, cx| {
            this.load_favorite(&loaded.0, window, cx);
        });
        Favorites { panel, model, _loaded: loaded }
    }

    /// Tells the favorites column what Save and Export would take.
    pub(super) fn follow_draft(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog { view, favorites: Some(favorites), .. }) = &self.dialog else { return };
        let (target, current) = match view {
            View::Entry(view) => {
                let entry = view.read(cx).draft().entry();
                (0, entry.is_configured().then_some(FavoriteValue::Entry(entry)))
            }
            View::Macro(view) => {
                let editor = view.read(cx).editor();
                let actions = editor.actions();
                let typable = actions.iter().all(|action| match action {
                    MacroAction::Text(text) => is_valid_macro_text(text),
                    _ => true,
                });
                let keep = !actions.is_empty() && typable;
                (editor.active(), keep.then(|| FavoriteValue::Macro(actions.to_vec())))
            }
            View::Json(_) | View::Qmk(_) | View::Lighting(_) => return,
        };
        favorites.model.clone().update(cx, |model, cx| {
            model.set_target(target);
            model.set_current(current, cx);
        });
    }

    /// Puts a favorite into the draft of the open dialog.
    fn load_favorite(&mut self, value: &FavoriteValue, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = &self.dialog else { return };
        match (&dialog.view, value) {
            (View::Entry(view), FavoriteValue::Entry(entry)) => {
                view.clone().update(cx, |view, cx| view.load(*entry, window, cx));
            }
            (View::Macro(view), FavoriteValue::Macro(actions)) => {
                view.clone().update(cx, |view, cx| view.load(actions.clone(), window, cx));
            }
            _ => {}
        }
    }
}
