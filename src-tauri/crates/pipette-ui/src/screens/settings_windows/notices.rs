// SPDX-License-Identifier: GPL-2.0-or-later
//! The notices of this start, over whatever the window shows
//! (NotificationModal.tsx).

use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, IntoElement, Render, Subscription, Window, div};

use crate::settings::notices::{self, NoticeDialog, NoticeEvent};
use crate::state::settings_notices::{self, NoticesModel};
use crate::state::settings_sync::dates;

pub(in crate::screens) struct Overlay {
    model: Entity<NoticesModel>,
    dialog: Option<(Entity<NoticeDialog>, Subscription)>,
    _model: Subscription,
}

impl Overlay {
    fn new(cx: &mut Context<Self>) -> Self {
        let model = settings_notices::model(cx);
        let observe = cx.observe(&model, |this: &mut Self, _, cx| this.follow(cx));
        let mut this = Self { model, dialog: None, _model: observe };
        this.follow(cx);
        this
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let unseen = self.model.read(cx).unseen();
        if unseen.is_empty() {
            self.dialog = None;
        } else if self.dialog.is_none() {
            let shown = notices::shown(unseen, dates::day);
            let dialog = cx.new(|_| NoticeDialog::new(shown));
            let events = cx.subscribe(&dialog, |this: &mut Self, _, event: &NoticeEvent, cx| {
                let NoticeEvent::Close = event;
                this.model.update(cx, |model, cx| model.dismiss(cx));
            });
            self.dialog = Some((dialog, events));
        }
        cx.notify();
    }
}

impl Render for Overlay {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children(self.dialog.as_ref().map(|(dialog, _)| dialog.clone()))
    }
}

/// The overlay of the window that is being drawn.
pub(in crate::screens) fn overlay(window: &mut Window, cx: &mut App) -> Entity<Overlay> {
    window.use_keyed_state("notices-overlay", cx, |_, cx| Overlay::new(cx))
}
