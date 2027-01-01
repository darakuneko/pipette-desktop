// SPDX-License-Identifier: GPL-2.0-or-later
//! The update window over whatever the window shows, on the app's state
//! ([`crate::state::updates`]). The first window drawn also starts the check
//! of this start.

use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, IntoElement, Render, Subscription, Window, div};

use crate::settings::notices::{InstallPhase, UpdateDialog, UpdateEvent};
use crate::state::updates::{self, UpdatesModel};

pub(super) struct Overlay {
    model: Entity<UpdatesModel>,
    /// The window of one prompt, and its number.
    dialog: Option<(u64, Entity<UpdateDialog>, Subscription)>,
    _model: Subscription,
}

impl Overlay {
    fn new(cx: &mut Context<Self>) -> Self {
        let model = updates::model(cx);
        let observe = cx.observe(&model, |this: &mut Self, _, cx| this.follow(cx));
        model.update(cx, |model, cx| model.check_at_start(cx));
        let mut this = Self { model, dialog: None, _model: observe };
        this.follow(cx);
        this
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let model = self.model.read(cx);
        let (shown, phase) = (model.shown().cloned(), model.phase());
        let Some(shown) = shown else {
            self.dialog = None;
            cx.notify();
            return;
        };
        if self.dialog.as_ref().is_none_or(|(number, ..)| *number != shown.number) {
            let dialog = cx.new(|_| UpdateDialog::new(shown.prompt, shown.can_skip));
            let events = cx.subscribe(&dialog, |this: &mut Self, _, event: &UpdateEvent, cx| {
                let model = this.model.clone();
                match event {
                    UpdateEvent::Close => model.update(cx, |model, cx| model.close(cx)),
                    UpdateEvent::Skip(version) => model.update(cx, |model, cx| model.skip(version, cx)),
                    UpdateEvent::Install(version) => {
                        model.update(cx, |model, cx| model.install(version, cx));
                    }
                    UpdateEvent::OpenReleasePage(url) => cx.open_url(url),
                }
            });
            self.dialog = Some((shown.number, dialog, events));
        }
        if let Some((_, dialog, _)) = &self.dialog {
            dialog.update(cx, |dialog, cx| dialog.set_phase(phase, cx));
        }
        cx.notify();
    }
}

impl Render for Overlay {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children(self.dialog.as_ref().map(|(_, dialog, _)| dialog.clone()))
    }
}

/// The overlay of the window that is being drawn.
pub(super) fn overlay(window: &mut Window, cx: &mut App) -> Entity<Overlay> {
    window.use_keyed_state("update-overlay", cx, |_, cx| Overlay::new(cx))
}

/// The overlay while the app quits for an update, `None` for any other quit.
pub(super) fn restarting(window: &mut Window, cx: &mut App) -> Option<Entity<Overlay>> {
    (updates::model(cx).read(cx).phase() == InstallPhase::Restarting).then(|| overlay(window, cx))
}
