// SPDX-License-Identifier: GPL-2.0-or-later
//! The connected keyboard's Key Label when it is not installed
//! (useMissingKeyLabelNotice.ts): looked for once as the keyboard's settings
//! arrive, told once per run, and replaced by QWERTY once the user has read
//! it.

use std::collections::HashSet;

use gpui_kit::{App, AppContext as _, Context, Entity, Global, Subscription};
use pipette_js_json::Value;
use pipette_keyboard_stores::{QWERTY_ENTRY_ID, StoreContext, list_key_labels};

use super::app_state;
use super::editor::EditorModel;
use super::labels::LabelsModel;
use super::packs::{ListProblem, PackKind};
use super::session::SessionModel;

/// A keyboard's Key Label that is not installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingLabel {
    uid: String,
    layout: String,
    /// What it was called, or its id when nothing says.
    pub name: String,
}

pub struct MissingLabelModel {
    stores: StoreContext,
    session: Entity<SessionModel>,
    editor: Entity<EditorModel>,
    labels: Entity<LabelsModel>,
    /// The keyboard already looked at.
    checked: Option<String>,
    missing: Option<MissingLabel>,
    /// The keyboards and labels the user has read about.
    read: HashSet<(String, String)>,
    _follow: [Subscription; 2],
}

struct Held(Entity<MissingLabelModel>);

impl Global for Held {}

/// The one [`MissingLabelModel`] of the app.
pub fn model(cx: &mut App) -> Entity<MissingLabelModel> {
    if let Some(held) = cx.try_global::<Held>() {
        return held.0.clone();
    }
    let state = app_state(cx);
    let (session, editor, labels) = (state.session.clone(), state.editor.clone(), state.labels.clone());
    let stores = state.backend().services.stores.clone();
    let model = cx.new(|cx| {
        let follow = [
            cx.observe(&session, |this: &mut MissingLabelModel, _, cx| this.look(cx)),
            cx.observe(&labels, |this: &mut MissingLabelModel, _, cx| this.installed(cx)),
        ];
        let mut this = MissingLabelModel {
            stores,
            session,
            editor,
            labels,
            checked: None,
            missing: None,
            read: HashSet::new(),
            _follow: follow,
        };
        this.look(cx);
        this
    });
    cx.set_global(Held(model.clone()));
    model
}

/// The name of the label `layout`, when it is not installed. A list that
/// cannot be used says nothing about what is installed.
fn missing_name(stores: &StoreContext, layout: &str) -> Option<String> {
    if layout == QWERTY_ENTRY_ID || ListProblem::of(stores, PackKind::KeyLabels).exists() {
        return None;
    }
    // A deleted entry still has the name.
    let entries = list_key_labels(stores, true).ok()?;
    let entry = entries.iter().find(|entry| entry.id().and_then(|id| id.as_str()) == Some(layout));
    if entry.is_some_and(|entry| !entry.is_deleted()) {
        return None;
    }
    let name = entry.and_then(|entry| entry.get("name")).and_then(Value::as_str);
    Some(name.filter(|name| !name.is_empty()).unwrap_or(layout).to_owned())
}

impl MissingLabelModel {
    pub fn missing(&self) -> Option<&MissingLabel> {
        self.missing.as_ref()
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        let settings = self.session.read(cx).snapshot().settings.clone();
        let uid = settings.as_ref().map(|settings| settings.uid.clone());
        if uid == self.checked {
            return;
        }
        self.checked.clone_from(&uid);
        if self.missing.take().is_some() {
            cx.notify();
        }
        let Some(settings) = settings else { return };
        let layout = settings.prefs.keyboard_layout.to_string_lossy().into_owned();
        let (stores, uid) = (self.stores.clone(), settings.uid.clone());
        cx.spawn(async move |this, cx| {
            let looked = layout.clone();
            let name = cx.background_spawn(async move { missing_name(&stores, &looked) }).await;
            let Some(name) = name else { return };
            let _ = this.update(cx, |this, cx| {
                let told = this.read.contains(&(uid.clone(), layout.clone()));
                if this.checked.as_ref() == Some(&uid) && !told {
                    this.missing = Some(MissingLabel { uid, layout, name });
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The label arrived while it was asked about.
    fn installed(&mut self, cx: &mut Context<Self>) {
        let Some(missing) = &self.missing else { return };
        if self.labels.read(cx).choices().iter().any(|choice| choice.id == missing.layout) {
            self.missing = None;
            cx.notify();
        }
    }

    /// The user has read it: the keyboard shows QWERTY from now on.
    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        let Some(missing) = self.missing.take() else { return };
        if self.checked.as_ref() == Some(&missing.uid) {
            self.editor.update(cx, |editor, cx| editor.set_keyboard_layout(QWERTY_ENTRY_ID, cx));
        }
        self.read.insert((missing.uid, missing.layout));
        cx.notify();
    }
}
