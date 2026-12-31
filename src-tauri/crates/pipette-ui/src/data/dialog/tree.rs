// SPDX-License-Identifier: GPL-2.0-or-later
//! The tree of pages (DataNavTree.tsx).

use std::collections::BTreeSet;

use gpui_kit::base::Button as BaseButton;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, ElementId, FontWeight, IntoElement, SharedString, TestSupportExt as _, div,
};

use super::{DataDialog, DataEvent};
use crate::components::DisclosureRow;
use crate::data::model::{
    FAVORITE_KINDS, Keyboard, NavPath, by_name, device_label, kind_name, local_keyboards, sync_keyboards,
    sync_typing_keyboards,
};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, LINE_XS, RADIUS, TEXT_SM, TEXT_XS, rem, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

type Cx<'a> = Context<'a, DataDialog>;

/// The indentation of a level of the tree (`depth * 14 + 8` pixels).
/// The group of a keyboard's other devices in Sync > Typing, before its uid.
pub(super) const DEVICES: &str = "sync-typing-";

fn indent(depth: u8) -> gpui_kit::Rems {
    rem(f32::from(depth) * 14. + 8.)
}

struct Tree<'a, 'b> {
    this: &'a DataDialog,
    cx: &'a mut Cx<'b>,
    rows: Vec<AnyElement>,
}

impl Tree<'_, '_> {
    /// A group's heading; whether its rows are to follow.
    fn branch(&mut self, id: &str, label: SharedString, depth: u8) -> bool {
        let open = self.this.expanded.contains(id);
        let entity = self.cx.entity();
        let node = id.to_owned();
        let row = DisclosureRow::new(format!("nav-{id}"), label, open).indent(indent(depth)).on_toggle(
            move |_, cx| {
                entity.update(cx, |this, cx| {
                    if !this.expanded.remove(&node) {
                        this.expanded.insert(node.clone());
                    }
                    // The devices are read the first time a keyboard is opened.
                    if let Some(uid) = node.strip_prefix(DEVICES) {
                        cx.emit(DataEvent::ShowDevices(uid.to_owned()));
                    }
                    cx.notify();
                });
            },
        );
        self.rows.push(row.into_any_element());
        open
    }

    fn leaf(&mut self, id: String, label: SharedString, depth: u8, active: bool, run: Option<Box<Run>>) {
        let palette = self.cx.palette();
        let enabled = run.is_some();
        let row = BaseButton::new(ElementId::Name(id.into()))
            .accessibility_label(label.clone())
            .aria_selected(active)
            .disabled(!enabled)
            .flex()
            .flex_shrink_0()
            .w_full()
            .justify_start()
            .py(space(1.))
            .pl(indent(depth))
            .rounded(RADIUS)
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .map(|this| {
                if active {
                    this.bg(palette.surface_dim).text_color(palette.content).font_weight(FontWeight::MEDIUM)
                } else if enabled {
                    let (content, fill) = (palette.content, with_alpha(palette.surface_dim, 0.5));
                    this.text_color(palette.content_secondary)
                        .cursor_pointer()
                        .hover(move |style| style.text_color(content).bg(fill))
                } else {
                    this.text_color(palette.content_secondary).opacity(0.5)
                }
            })
            .when_some(run, |this, run| {
                let click = DataDialog::click(self.cx, move |this, _, cx| run(this, cx));
                this.on_click(click)
            })
            .child(div().min_w_0().truncate().child(label));
        self.rows.push(row.into_any_element());
    }

    /// A leaf that opens `path`.
    fn page(&mut self, id: String, label: SharedString, depth: u8, path: NavPath) {
        let active = self.this.path.as_ref().is_some_and(|open| open.same_page(&path));
        self.leaf(id, label, depth, active, Some(Box::new(move |this, cx| this.open(path.clone(), cx))));
    }

    /// A line saying that there is nothing, or what is happening.
    fn note(&mut self, id: impl Into<SharedString>, text: SharedString, depth: u8, color: gpui_kit::Rgba) {
        self.rows.push(
            div()
                .id(ElementId::Name(id.into()))
                .role(gpui_kit::Role::Label)
                .aria_label(text.clone())
                .test_support()
                .flex_shrink_0()
                .py(space(1.))
                .pl(indent(depth))
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(color)
                .child(text)
                .into_any_element(),
        );
    }

    fn local(&mut self) {
        let muted = self.cx.palette().content_muted;
        let title = self.cx.t("dataModal.local");
        if !self.branch("local", title, 0) {
            return;
        }
        let title = self.cx.t("dataModal.keyboards");
        if self.branch("local-keyboards", title, 1) {
            let keyboards = local_keyboards(&self.this.props.stored);
            if keyboards.is_empty() {
                let text = self.cx.t("dataModal.noKeyboards");
                self.note("nav-no-keyboards", text, 3, muted);
            }
            for keyboard in keyboards {
                let path = NavPath::Keyboard { uid: keyboard.uid.clone(), name: keyboard.name.clone() };
                self.page(format!("nav-kb-{}", keyboard.uid), keyboard.name.clone().into(), 2, path);
            }
        }
        let title = self.cx.t("dataModal.favorites");
        if self.branch("local-favorites", title, 1) {
            for kind in FAVORITE_KINDS {
                let label = self.cx.t(&format!("editor.{}.title", kind_name(kind)));
                self.page(format!("nav-fav-{}", kind_name(kind)), label, 2, NavPath::Favorites(kind));
            }
        }
        let title = self.cx.t("dataModal.typing.title");
        if self.branch("local-typing", title, 1) {
            let mut keyboards: Vec<&Keyboard> = self.this.props.typing.iter().collect();
            keyboards.sort_by(|a, b| by_name(&a.name, &b.name));
            if keyboards.is_empty() {
                let text = self.cx.t("dataModal.typing.noKeyboards");
                self.note("nav-no-typing", text, 3, muted);
            }
            for keyboard in keyboards {
                let path = NavPath::Typing { uid: keyboard.uid.clone(), name: keyboard.name.clone() };
                self.page(format!("nav-typing-{}", keyboard.uid), keyboard.name.clone().into(), 2, path);
            }
        }
        let application = self.cx.t("dataModal.application");
        self.page("nav-local-application".to_owned(), application, 1, NavPath::Application);
    }

    fn sync(&mut self) {
        let palette = self.cx.palette();
        let title = self.cx.t("dataModal.sync");
        if !self.branch("sync", title, 0) {
            return;
        }
        let this = self.this;
        match &this.props.scan {
            _ if this.props.scanning => {
                let text = self.cx.t("sync.scanning");
                self.note("nav-sync-scanning", text, 2, palette.content_muted);
            }
            None => {
                let text = self.cx.t("sync.noRemoteData");
                self.note("nav-sync-none", text, 2, palette.content_muted);
            }
            Some(scan) => {
                let keyboards = sync_keyboards(scan, &this.props.stored);
                if keyboards.is_empty() {
                    let text = self.cx.t("dataModal.syncNoOrphans");
                    self.note("nav-sync-empty", text, 2, palette.content_muted);
                } else {
                    let title = self.cx.t("dataModal.keyboards");
                    if self.branch("sync-keyboards", title, 1) {
                        for keyboard in keyboards {
                            self.sync_keyboard(&keyboard.uid, &keyboard.name);
                        }
                    }
                }
            }
        }
        self.sync_typing();
        let cloud = self.cx.t("dataModal.cloudData");
        self.page("nav-sync-cloud-data".to_owned(), cloud, 1, NavPath::CloudData);
        let trash = self.cx.t("dataModal.trash");
        self.page("nav-sync-trash".to_owned(), trash, 1, NavPath::Trash);
    }

    /// Sync > Typing: each keyboard's other devices.
    fn sync_typing(&mut self) {
        let this = self.this;
        if !this.props.sync_enabled || this.props.scanning {
            return;
        }
        let keyboards =
            sync_typing_keyboards(this.props.scan.as_ref(), &this.props.stored, &this.props.typing);
        if keyboards.is_empty() {
            return;
        }
        let title = self.cx.t("dataModal.typing.title");
        if !self.branch("sync-typing", title, 1) {
            return;
        }
        for keyboard in keyboards {
            let node = format!("{DEVICES}{}", keyboard.uid);
            if !self.branch(&node, keyboard.name.clone().into(), 2) {
                continue;
            }
            let devices = this.props.devices.iter().find(|(uid, _)| *uid == keyboard.uid);
            let hashes = devices.map(|(_, hashes)| hashes.as_slice()).unwrap_or_default();
            if hashes.is_empty() {
                let text = self.cx.t("dataModal.typing.noRemoteDevices");
                let muted = self.cx.palette().content_muted;
                self.note(format!("nav-{node}-empty"), text, 4, muted);
            }
            for hash in hashes {
                let path = NavPath::DeviceTyping {
                    uid: keyboard.uid.clone(),
                    name: keyboard.name.clone(),
                    hash: hash.clone(),
                };
                self.page(format!("nav-{node}-{hash}"), device_label(hash).into(), 3, path);
            }
        }
    }

    /// The keyboards the account has posts of.
    fn hub(&mut self) {
        let this = self.this;
        let Some(hub) = &this.props.hub_posts else { return };
        let title = self.cx.t("dataModal.hub");
        if !self.branch("hub", title, 0) {
            return;
        }
        let names: BTreeSet<&str> = hub.posts.iter().map(|post| post.keyboard.as_str()).collect();
        if names.is_empty() {
            let text = self.cx.t("hub.noPosts");
            let muted = self.cx.palette().content_muted;
            self.note("nav-hub-empty", text, 2, muted);
            return;
        }
        let title = self.cx.t("dataModal.keyboards");
        if !self.branch("hub-keyboards", title, 1) {
            return;
        }
        for name in names {
            let path = NavPath::Hub { keyboard: name.to_owned() };
            self.page(format!("nav-hub-kb-{name}"), name.to_owned().into(), 2, path);
        }
    }

    fn sync_keyboard(&mut self, uid: &str, name: &str) {
        let this = self.this;
        let downloading = this.props.downloading.as_deref() == Some(uid);
        let label: SharedString = if downloading {
            format!("{name} ({})", self.cx.t("sync.downloading")).into()
        } else {
            name.to_owned().into()
        };
        // One download at a time: a second would be skipped while one runs.
        let free = this.props.downloading.is_none();
        let target = uid.to_owned();
        let run: Box<Run> = Box::new(move |_, cx| {
            if free {
                cx.emit(DataEvent::DownloadKeyboard(target.clone()));
            }
        });
        // Once downloaded it is a stored keyboard, listed under Local.
        self.leaf(format!("nav-sync-kb-{uid}"), label, 2, false, Some(run));
        if let Some((_, error)) = this.props.download_errors.iter().find(|(have, _)| have == uid) {
            let danger = self.cx.palette().danger;
            self.note(format!("nav-sync-kb-{uid}-error"), error.clone().into(), 2, danger);
        }
    }
}

type Run = dyn Fn(&mut DataDialog, &mut Cx);

pub(super) fn view(this: &DataDialog, cx: &mut Cx) -> AnyElement {
    let mut tree = Tree { this, cx, rows: Vec::new() };
    tree.local();
    tree.sync();
    tree.hub();
    div()
        .id("data-nav-tree")
        .test_support()
        .flex()
        .flex_col()
        .gap(space(0.5))
        .py(space(2.))
        .px(space(1.))
        .children(tree.rows)
        .into_any_element()
}
