// SPDX-License-Identifier: GPL-2.0-or-later
//! The Hub row of a saved layout in the Save tab, and what is asked on it.

use gpui_kit::{AnyElement, App, Context, Window};

use super::save_tab::SaveTab;
use crate::screens::post_row::{LayoutRow, LayoutRowEvent, layout_post_row};
use crate::state::hub::layouts::{LayoutAction, ask_layout_upload};
use crate::state::{SavedEntry, app_state};

impl SaveTab {
    /// The row of `entry`; nothing while the Hub is not ready.
    pub(super) fn hub_row(&self, entry: &SavedEntry, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rows = self.hub.read(cx).layout_rows(cx)?;
        let state = app_state(cx);
        let disabled = state.layouts.read(cx).busy();
        let snapshot = state.session.read(cx).snapshot();
        let device = snapshot.connection.device().map(|d| d.info.product_name.as_str()).unwrap_or_default();
        let linked = state.layouts.read(cx).linked();
        let link = rows.shown(&entry.label, entry.link.as_ref(), linked);
        let orphan = link.is_none().then(|| rows.orphan(&entry.label, device, linked)).flatten();
        let result = rows.result.as_ref().filter(|result| result.entry == entry.id);
        let row = LayoutRow {
            prefix: "layout-store-hub",
            entry: &entry.id,
            link: link.as_ref(),
            removable: entry.link.is_some(),
            origin: &rows.origin,
            writes: rows.can_write,
            orphan: orphan.map(|post| post.id.as_str()),
            busy: rows.busy.as_deref(),
            disabled,
            confirming: self.hub_confirm.as_deref() == Some(entry.id.as_str()),
            result: result.map(|result| (result.failed, &result.message)),
            needs_name: !rows.can_write,
        };
        let (id, this) = (entry.id.clone(), cx.entity());
        let on = move |event: LayoutRowEvent, _: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| this.hub_asked(&id, event, cx));
        };
        Some(layout_post_row(row, on, cx))
    }

    fn hub_asked(&mut self, id: &str, event: LayoutRowEvent, cx: &mut Context<Self>) {
        cx.notify();
        match event {
            LayoutRowEvent::AskRemove => {
                self.hub_confirm = Some(id.to_owned());
                return;
            }
            LayoutRowEvent::Keep => {
                self.hub_confirm = None;
                return;
            }
            _ => {}
        }
        let layouts = app_state(cx).layouts.clone();
        let layouts = layouts.read(cx);
        let Some(target) = layouts.hub_target(id, cx) else { return };
        let entry = layouts.entries().iter().find(|entry| entry.id == id);
        let own = entry.is_some_and(|e| e.link.is_some());
        let link =
            entry.and_then(|e| self.hub.read(cx).layout_link(&e.label, e.link.as_ref(), layouts.linked()));
        let hub = self.hub.clone();
        let action = match event {
            LayoutRowEvent::Upload => return ask_layout_upload(hub, target, None, false, cx),
            LayoutRowEvent::Update => {
                if let Some(link) = link {
                    ask_layout_upload(hub, target, Some(&link), own, cx);
                }
                return;
            }
            LayoutRowEvent::Remove => {
                self.hub_confirm = None;
                LayoutAction::Remove
            }
            LayoutRowEvent::Reupload(orphan) => LayoutAction::Reupload(orphan),
            LayoutRowEvent::DeleteOrphan(orphan) => LayoutAction::DeleteOrphan(orphan),
            LayoutRowEvent::AskRemove | LayoutRowEvent::Keep => return,
        };
        hub.update(cx, |hub, cx| hub.run_layout(target, action, cx));
    }
}
