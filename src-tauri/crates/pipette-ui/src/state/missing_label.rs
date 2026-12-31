// SPDX-License-Identifier: GPL-2.0-or-later
//! The connected keyboard's Key Label when it is not installed
//! (useMissingKeyLabelNotice.ts): looked for once as the keyboard's settings
//! arrive, told once per run, and replaced by QWERTY once the user has read
//! it.

use std::collections::HashSet;
use std::sync::Arc;

use gpui_kit::{App, AppContext as _, Context, Entity, Global, Subscription};
use pipette_hub::key_labels;
use pipette_js_json::Value;
use pipette_keyboard_stores::{QWERTY_ENTRY_ID, StoreContext, list_key_labels};
use pipette_services::hub::Hub;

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

/// Whether the label `layout` is not installed, with the name it is stored
/// under if any. A list that cannot be used says nothing about what is
/// installed.
fn missing_name(stores: &StoreContext, layout: &str) -> Option<Option<String>> {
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
    Some(name.filter(|name| !name.is_empty()).map(str::to_owned))
}

/// What the Hub calls the label `layout`, when it has it.
async fn hub_name(hub: &Hub, layout: &str) -> Option<String> {
    let answer = key_labels::detail(hub.http(), Some(&Value::from(layout))).await;
    let answer = pipette_js_json::parse(&answer).ok()?;
    let data = answer.as_object()?.get("data")?.as_object()?;
    data.get("name").and_then(Value::as_str).filter(|name| !name.is_empty()).map(str::to_owned)
}

impl MissingLabelModel {
    pub fn missing(&self) -> Option<&MissingLabel> {
        self.missing.as_ref()
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        let settings = self.session.read(cx).snapshot().settings.clone();
        let uid = settings.as_ref().map(|settings| settings.uid.clone());
        // Another choice has arrived, as a sync brings one: there is nothing
        // left to tell of.
        if let (Some(missing), Some(settings)) = (&self.missing, &settings)
            && missing.uid == settings.uid
            && settings.prefs.keyboard_layout.to_string_lossy() != missing.layout
        {
            self.missing = None;
            cx.notify();
        }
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
        let services = Arc::clone(&app_state(cx).backend().services);
        cx.spawn(async move |this, cx| {
            let looked = layout.clone();
            let missing = cx.background_spawn(async move { missing_name(&stores, &looked) }).await;
            let Some(stored) = missing else { return };
            let name = match stored {
                Some(name) => name,
                // A label never installed here may still be on the Hub.
                None => {
                    let (hub, asked) = (Arc::clone(&services.hub), layout.clone());
                    let found = services.spawn(async move { hub_name(&hub, &asked).await });
                    found.await.ok().flatten().unwrap_or_else(|| layout.clone())
                }
            };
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

    /// The user has read it: the keyboard shows QWERTY from now on, unless
    /// another choice has been stored meanwhile.
    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        let Some(missing) = self.missing.take() else { return };
        let settings = self.session.read(cx).snapshot().settings.clone();
        let stored = settings.is_some_and(|settings| {
            settings.uid == missing.uid && settings.prefs.keyboard_layout.to_string_lossy() == missing.layout
        });
        if stored {
            self.editor.update(cx, |editor, cx| editor.set_keyboard_layout(QWERTY_ENTRY_ID, cx));
        }
        self.read.insert((missing.uid, missing.layout));
        cx.notify();
    }
}
