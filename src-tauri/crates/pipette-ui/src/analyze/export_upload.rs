// SPDX-License-Identifier: GPL-2.0-or-later
//! The export dialog's upload mode (AnalyzeExportModal.tsx): the layouts the
//! Layout Comparison is made for, the apps with a breakdown of their own, and
//! how the upload stands. The dialog closes once the post is on the Hub.

use gpui_kit::base::ElementExt as _;
use gpui_kit::{
    AnyElement, Bounds, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Task, TestSupportExt as _, div,
};
use pipette_analyze::by_app::TYPING_APP_UNKNOWN_NAME;
use pipette_analyze::labels::toggle_selection;
use pipette_analyze::layout_comparison::{
    BUILTIN_QWERTY_LAYOUT_ID, BUILTIN_QWERTY_LAYOUT_NAME, layout_options,
};

use super::export_modal::{ExportEvent, ExportModal};
use super::ports::{Data, Query};
use crate::components::{
    Button, ButtonVariant, Checkbox, Popover, PopoverAlign, PopoverSide, RemStyled as _,
};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_XS, RADIUS_MD, TEXT_SM, TEXT_XS, rem, space};
use crate::state::hub::analyze::AnalyzeRows;
use crate::state::packs::Message;
use crate::theme::ActivePalette as _;

/// The dialog's two multi-selects.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Picker {
    Targets,
    Apps,
}

pub(super) struct UploadState {
    /// The saved condition the post is of.
    pub(super) entry: String,
    /// Whether it has a post already.
    existing: bool,
    /// The layouts to compare the source with.
    pub(super) targets: Vec<String>,
    /// The id and name of the stored key label layouts.
    stored: Vec<(String, String)>,
    /// The apps recorded in the period.
    apps: Vec<String>,
    pub(super) picked_apps: Vec<String>,
    open: Option<Picker>,
    /// Where the open multi-select's button was drawn.
    anchor: Bounds<Pixels>,
    pub(super) busy: bool,
    /// The actions that had ended when the dialog was opened.
    ended: u64,
    /// The failure of the last try.
    pub(super) failure: Option<SharedString>,
    _reads: Task<()>,
}

impl ExportModal {
    /// Turns the dialog into the upload of the post of the condition `entry`;
    /// `existing` when it has one.
    pub fn upload(
        mut self,
        entry: String,
        existing: bool,
        hub: &AnalyzeRows,
        cx: &mut Context<Self>,
    ) -> Self {
        let services = self.services();
        let context = self.context();
        let (uid, device, window) =
            (context.scope.uid.clone(), context.scope.device.clone(), context.range.into());
        let labels = services.query(Query::KeyLabels);
        let apps = services.query(Query::Apps { uid, device, window });
        let reads = cx.spawn(async move |this, cx| {
            let (labels, apps) = (labels.await, apps.await);
            let _ = this.update(cx, |this, cx| {
                let Some(upload) = &mut this.upload else { return };
                if let Ok(Data::KeyLabels(labels)) = labels {
                    upload.stored = labels;
                }
                if let Ok(Data::Names(names)) = apps {
                    upload.apps = names.into_iter().filter(|name| name != TYPING_APP_UNKNOWN_NAME).collect();
                    upload.picked_apps = upload.apps.clone();
                }
                cx.notify();
            });
        });
        let targets = context.filters.layout_comparison.target_layout_id.iter().cloned().collect();
        self.upload = Some(UploadState {
            entry,
            existing,
            targets,
            stored: Vec::new(),
            apps: Vec::new(),
            picked_apps: Vec::new(),
            open: None,
            anchor: Bounds::default(),
            busy: false,
            ended: hub.ended,
            failure: None,
            _reads: reads,
        });
        self
    }

    /// Takes how the Hub actions stand: a success of this upload closes the
    /// dialog.
    pub fn set_hub(&mut self, hub: &AnalyzeRows, cx: &mut Context<Self>) {
        let Some(upload) = &self.upload else { return };
        let busy = hub.busy.as_deref() == Some(upload.entry.as_str());
        let ended = hub
            .result
            .as_ref()
            .filter(|result| hub.ended > upload.ended && result.entry == upload.entry)
            .map(|result| match &result.message {
                Message::Key(key) => (result.failed, cx.t(key)),
                Message::Text(text) => (result.failed, text.clone().into()),
            });
        let Some(upload) = &mut self.upload else { return };
        upload.busy = busy;
        match ended {
            Some((false, _)) => cx.emit(ExportEvent::Close),
            Some((true, message)) => upload.failure = Some(message),
            None if busy => upload.failure = None,
            None => {}
        }
        cx.notify();
    }

    pub(super) fn confirm_label(&self, upload: &UploadState, cx: &Context<Self>) -> SharedString {
        cx.t(match (upload.busy, upload.existing) {
            (true, true) => "hub.updating",
            (true, false) => "hub.uploading",
            (false, true) => "hub.updateOnHub",
            (false, false) => "hub.uploadToHub",
        })
    }

    fn open_multi(&mut self, picker: Picker, cx: &mut Context<Self>) {
        if let Some(upload) = &mut self.upload {
            upload.open = (upload.open != Some(picker)).then_some(picker);
            cx.notify();
        }
    }

    /// The button of a multi-select and, while open, its boxes.
    fn multi(
        &self,
        upload: &UploadState,
        picker: Picker,
        (id, name, text): (&'static str, SharedString, SharedString),
        children: Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = upload.open == Some(picker);
        let view = cx.entity();
        let button = div()
            .child(
                Button::new(id, text)
                    .variant(ButtonVariant::Format)
                    .aria_label(name.clone())
                    .expanded(open)
                    .on_click(cx.listener(move |this, _, _, cx| this.open_multi(picker, cx))),
            )
            .on_prepaint(move |bounds, _, cx| {
                view.update(cx, |this, cx| {
                    let Some(upload) = &mut this.upload else { return };
                    if upload.open == Some(picker) && upload.anchor != bounds {
                        upload.anchor = bounds;
                        cx.notify();
                    }
                });
            });
        let popover = open.then(|| {
            let view = cx.entity();
            Popover::new("analyze-export-multi", name, upload.anchor)
                .side(PopoverSide::Above)
                .align(PopoverAlign::Start)
                .on_close(move |_, cx| {
                    view.update(cx, |this, cx| {
                        if let Some(upload) = &mut this.upload {
                            upload.open = None;
                            cx.notify();
                        }
                    });
                })
                .child(
                    div()
                        .id("analyze-export-multi-list")
                        .flex()
                        .flex_col()
                        .gap(space(1.))
                        .p(space(2.))
                        .min_w(rem(200.))
                        .max_h(rem(288.))
                        .overflow_y_scroll()
                        .text_size(TEXT_XS)
                        .children(children),
                )
        });
        div().child(button).children(popover).into_any_element()
    }

    /// The layouts the Layout Comparison is made of, under its category.
    pub(super) fn target_picker(&self, upload: &UploadState, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let source = self.context().filters.layout_comparison.source_layout_id.clone();
        let options = layout_options(&upload.stored, Some(&source), true);
        let name_of =
            |id: &str| options.iter().find(|o| o.0 == id).map_or_else(|| id.to_owned(), |o| o.1.clone());
        let text = match upload.targets.as_slice() {
            [] => cx.t("analyze.layoutComparison.noTargetOption"),
            [only] => name_of(only).into(),
            [first, rest @ ..] => format!("{} +{}", name_of(first), rest.len()).into(),
        };
        let source_name =
            if source == BUILTIN_QWERTY_LAYOUT_ID { BUILTIN_QWERTY_LAYOUT_NAME.to_owned() } else { source };
        let source_line = format!("{}: {source_name}", cx.t("analyze.layoutComparison.sourceLabel"));
        let targets = upload.targets.clone();
        let boxes: Vec<AnyElement> = {
            options
                .into_iter()
                .map(|(id, label)| {
                    let view = cx.entity();
                    let checked = targets.contains(&id);
                    let targets = targets.clone();
                    Checkbox::new(SharedString::from(format!("analyze-export-target-{id}")), label, checked)
                        .native()
                        .on_change(move |_, _, cx| {
                            let next = toggle_selection(&targets, &id);
                            view.update(cx, |this, cx| {
                                if let Some(upload) = &mut this.upload {
                                    upload.targets = next;
                                    cx.notify();
                                }
                            });
                        })
                        .into_any_element()
                })
                .collect()
        };
        let label = cx.t("analyze.layoutComparison.targetLabel");
        let button = ("analyze-export-target", label.clone(), text);
        let picker = self.multi(upload, Picker::Targets, button, boxes, cx);
        div()
            .mt(space(1.))
            .flex()
            .flex_col()
            .gap(space(1.))
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .text_color(palette.content_muted)
            .child(SharedString::from(source_line))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space(2.))
                    .child(SharedString::from(format!("{label}:")))
                    .child(picker),
            )
            .into_any_element()
    }

    /// The apps with a breakdown of their own, when two or more were recorded.
    pub(super) fn app_picker(&self, upload: &UploadState, cx: &mut Context<Self>) -> Option<AnyElement> {
        if upload.apps.len() < 2 {
            return None;
        }
        let palette = cx.palette();
        let text: SharedString = match upload.picked_apps.as_slice() {
            [] => cx.t("analyze.export.appDataApps.none"),
            picked if picked.len() == upload.apps.len() => cx.t("analyze.export.appDataApps.all"),
            [only] => only.clone().into(),
            [first, rest @ ..] => format!("{first} +{}", rest.len()).into(),
        };
        let (apps, picked) = (upload.apps.clone(), upload.picked_apps.clone());
        let boxes: Vec<AnyElement> = {
            let all = apps.clone();
            let every = Button::new("analyze-export-apps-all", cx.t("analyze.export.appDataApps.selectAll"))
                .variant(ButtonVariant::LinkAccent)
                .on_click(cx.listener(move |this, _, _, cx| this.pick_apps(all.clone(), cx)));
            let none =
                Button::new("analyze-export-apps-none", cx.t("analyze.export.appDataApps.deselectAll"))
                    .variant(ButtonVariant::LinkAccent)
                    .on_click(cx.listener(|this, _, _, cx| this.pick_apps(Vec::new(), cx)));
            let palette = cx.palette();
            let slash = div().text_color(palette.content_muted).child("/");
            let head = div()
                .flex()
                .gap(space(1.))
                .pb(space(1.))
                .border_bottom_rem(1.)
                .border_color(palette.edge)
                .child(every)
                .child(slash)
                .child(none)
                .into_any_element();
            let rows = apps.into_iter().map(|app| {
                let view = cx.entity();
                let checked = picked.contains(&app);
                let picked = picked.clone();
                Checkbox::new(SharedString::from(format!("analyze-export-app-{app}")), app.clone(), checked)
                    .native()
                    .on_change(move |_, _, cx| {
                        let next = toggle_selection(&picked, &app);
                        view.update(cx, |this, cx| this.pick_apps(next, cx));
                    })
                    .into_any_element()
            });
            std::iter::once(head).chain(rows).collect()
        };
        let label = cx.t("analyze.export.appDataApps.label");
        let button = ("analyze-export-apps", label.clone(), text);
        let picker = self.multi(upload, Picker::Apps, button, boxes, cx);
        let hint = cx.t("analyze.export.appDataApps.hint");
        Some(
            div()
                .flex()
                .flex_col()
                .gap(space(1.))
                .rounded(RADIUS_MD)
                .border_rem(1.)
                .border_color(palette.edge)
                .px(space(3.))
                .py(space(2.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(space(2.))
                        .child(
                            div()
                                .text_size(TEXT_SM)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.content)
                                .child(label),
                        )
                        .child(picker),
                )
                .child(
                    div()
                        .text_size(TEXT_XS)
                        .line_height(LINE_XS)
                        .text_color(palette.content_muted)
                        .child(hint.clone())
                        .id("analyze-export-apps-hint")
                        .role(Role::Status)
                        .aria_label(hint)
                        .test_support(),
                )
                .into_any_element(),
        )
    }

    fn pick_apps(&mut self, apps: Vec<String>, cx: &mut Context<Self>) {
        if let Some(upload) = &mut self.upload {
            upload.picked_apps = apps;
            cx.notify();
        }
    }
}
