// SPDX-License-Identifier: GPL-2.0-or-later
//! The Hub row of a saved condition (AnalyzeFilterStoreHubRow.tsx).

use gpui_kit::{AnyElement, App, Context, Window};

use super::{StoreEvent, StorePanel};
use crate::analyze::ports::SavedCondition;
use crate::screens::post_row::{LayoutRow, LayoutRowEvent, layout_post_row};
use crate::state::hub::analyze::AnalyzeRows;

impl StorePanel {
    /// Takes what the rows show of the Hub, and reads the list again when an
    /// action on a post ended.
    pub fn set_hub(&mut self, hub: Option<AnalyzeRows>, cx: &mut Context<Self>) {
        if self.hub == hub {
            return;
        }
        let ended = |rows: &Option<AnalyzeRows>| rows.as_ref().map_or(0, |rows| rows.ended);
        let changed = ended(&self.hub) != ended(&hub);
        self.hub = hub;
        if changed {
            self.read(cx);
        }
        cx.notify();
    }

    /// The Hub row of `entry`; nothing without a Hub.
    pub(super) fn post_row(&self, entry: &SavedCondition, cx: &mut Context<Self>) -> Option<AnyElement> {
        let hub = self.hub.as_ref()?;
        let result = hub.result.as_ref().filter(|result| result.entry == entry.id);
        let row = LayoutRow {
            prefix: "analyze-filter-store-hub",
            entry: &entry.id,
            link: entry.link.as_ref(),
            removable: true,
            origin: &hub.origin,
            writes: true,
            orphan: None,
            busy: hub.busy.as_deref(),
            // An upload and an update read the condition into the screen.
            disabled: self.loading || !self.ready,
            confirming: self.hub_confirm.as_deref() == Some(entry.id.as_str()),
            result: result.map(|result| (result.failed, &result.message)),
            needs_name: false,
        };
        let (id, this) = (entry.id.clone(), cx.entity());
        let on = move |event: LayoutRowEvent, _: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| {
                match event {
                    LayoutRowEvent::Upload | LayoutRowEvent::Update => {
                        cx.emit(StoreEvent::Publish(id.clone()));
                    }
                    LayoutRowEvent::AskRemove => this.hub_confirm = Some(id.clone()),
                    LayoutRowEvent::Keep => this.hub_confirm = None,
                    LayoutRowEvent::Remove => {
                        this.hub_confirm = None;
                        cx.emit(StoreEvent::Unpublish(id.clone()));
                    }
                    // Not offered here.
                    LayoutRowEvent::Reupload(_) | LayoutRowEvent::DeleteOrphan(_) => {}
                }
                cx.notify();
            });
        };
        Some(layout_post_row(row, on, cx))
    }
}
