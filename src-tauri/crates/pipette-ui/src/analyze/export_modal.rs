// SPDX-License-Identifier: GPL-2.0-or-later
//! The export dialog (AnalyzeExportModal.tsx): the conditions, the
//! categories, all of them picked at first, and the write of their files into
//! a chosen directory, or their upload to the Hub.

use crate::state::pending_writes;
use std::collections::HashSet;
use std::sync::Arc;

use gpui_kit::base::Button as BaseButton;
use gpui_kit::{
    AnyElement, Context, EventEmitter, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    PathPromptOptions, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, prelude::*,
};
use pipette_analyze::export::{CATEGORIES, Category, category_available, specifics_for};
use pipette_analyze::layout_comparison::{BUILTIN_QWERTY_LAYOUT_ID, BUILTIN_QWERTY_LAYOUT_NAME};
use pipette_fs::write_user_file;

use super::export::{ExportContext, files};
use super::export_upload::UploadState;
use super::model::Format;
use super::ports::AnalyzeServices;
use crate::assets::IconName;
use crate::components::{Button, ButtonVariant, IconButton, Modal, RemStyled as _};
use crate::i18n::Translate as _;
use crate::metrics::{LINE_SM, LINE_XS, MODAL_NOTIFY, RADIUS_2XL, RADIUS_MD, TEXT_SM, TEXT_XS, space};
use crate::theme::{ActivePalette as _, Palette, color::with_alpha};

pub enum ExportEvent {
    Close,
    /// Send the post of the condition `entry` with these.
    Upload {
        entry: String,
        categories: Vec<Category>,
        targets: Vec<String>,
        apps: Vec<String>,
    },
}

pub struct ExportModal {
    services: Arc<dyn AnalyzeServices>,
    format: Format,
    context: ExportContext,
    /// The categories switched off.
    off: HashSet<Category>,
    exporting: bool,
    error: Option<SharedString>,
    /// Set for an upload to the Hub.
    pub(super) upload: Option<UploadState>,
}

impl EventEmitter<ExportEvent> for ExportModal {}

impl ExportModal {
    pub fn new(services: Arc<dyn AnalyzeServices>, format: Format, context: ExportContext) -> Self {
        Self { services, format, context, off: HashSet::new(), exporting: false, error: None, upload: None }
    }

    pub(super) fn services(&self) -> Arc<dyn AnalyzeServices> {
        Arc::clone(&self.services)
    }

    pub(super) fn context(&self) -> &ExportContext {
        &self.context
    }

    /// Takes the shown conditions, which may still be arriving.
    pub fn set_context(&mut self, context: ExportContext, cx: &mut Context<Self>) {
        if !self.context.same(&context) {
            self.context = context;
            cx.notify();
        }
    }

    fn available(&self, category: Category) -> bool {
        let target = match &self.upload {
            Some(upload) => !upload.targets.is_empty(),
            None => self.context.has_target(),
        };
        category_available(category, self.context.keymap().is_some(), target)
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        match &self.upload {
            None => self.export(cx),
            Some(upload) => {
                let (categories, busy) = (self.picked(), upload.busy);
                if !busy && !categories.is_empty() {
                    cx.emit(ExportEvent::Upload {
                        entry: upload.entry.clone(),
                        categories,
                        targets: upload.targets.clone(),
                        apps: upload.picked_apps.clone(),
                    });
                }
            }
        }
    }

    fn picked(&self) -> Vec<Category> {
        let on = |c: &Category| !self.off.contains(c) && self.available(*c);
        CATEGORIES.into_iter().filter(on).collect()
    }

    fn failed(&mut self, error: String, cx: &mut Context<Self>) {
        log::warn!("[analyze] the export failed: {error}");
        self.exporting = false;
        self.error = Some(error.into());
        cx.notify();
    }

    /// Builds the files, asks for a directory and writes them into it.
    fn export(&mut self, cx: &mut Context<Self>) {
        if self.exporting || self.picked().is_empty() {
            return;
        }
        self.exporting = true;
        self.error = None;
        let build = files(
            Arc::clone(&self.services),
            self.context.clone(),
            self.format.clone(),
            self.format.zone.clone(),
            self.picked(),
        );
        let built = cx.background_executor().spawn(build);
        let writes = pending_writes(cx);
        cx.spawn(async move |this, cx| {
            let files = built.await;
            let options =
                PathPromptOptions { files: false, directories: true, multiple: false, prompt: None };
            let chosen = cx.update(|cx| cx.prompt_for_paths(options)).await;
            let chosen = match chosen {
                Ok(Ok(paths)) => paths.and_then(|paths| paths.into_iter().next()),
                Ok(Err(err)) => {
                    let _ = this.update(cx, |this, cx| this.failed(err.to_string(), cx));
                    return;
                }
                Err(_) => None,
            };
            // A closed dialog of the directory closes this one too.
            let Some(directory) = chosen else {
                let _ = this.update(cx, |_, cx| cx.emit(ExportEvent::Close));
                return;
            };
            // A failed write does not stop the others; the first is told.
            let written = cx.background_executor().spawn(writes.track(async move {
                let mut first = None;
                for file in files {
                    if let Err(err) = write_user_file(&directory.join(&file.name), file.content.as_bytes()) {
                        first.get_or_insert_with(|| err.to_string());
                    }
                }
                first
            }));
            let failed = written.await;
            let _ = this.update(cx, |this, cx| match failed {
                Some(error) => this.failed(error, cx),
                None => cx.emit(ExportEvent::Close),
            });
        })
        .detach();
        cx.notify();
    }

    fn conditions(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let conditions = &self.context.conditions;
        let line = |key: &str, value: &str, cx: &Context<Self>| {
            let name = cx.t(&format!("analyze.export.conditionLabel.{key}"));
            div()
                .flex()
                .gap(space(1.))
                .child(div().text_color(palette.content_muted).child(format!("{name}: ")))
                .child(SharedString::from(value.to_owned()))
        };
        let read_out = [&conditions.device, &conditions.app, &conditions.keymap, &conditions.range]
            .map(String::as_str)
            .join(", ");
        // A post takes the keymap and every app of the period.
        let uploading = self.upload.is_some();
        let read_out = if uploading {
            [&conditions.device, &conditions.range].map(String::as_str).join(", ")
        } else {
            read_out
        };
        div()
            .flex()
            .flex_col()
            .gap(space(0.5))
            .rounded(RADIUS_MD)
            .border_rem(1.)
            .border_color(palette.edge)
            .bg(palette.surface)
            .px(space(3.))
            .py(space(2.))
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .text_color(palette.content_secondary)
            .child(line("device", &conditions.device, cx))
            .children((!uploading).then(|| line("app", &conditions.app, cx)))
            .children((!uploading).then(|| line("keymap", &conditions.keymap, cx)))
            .child(line("range", &conditions.range, cx))
            .id("analyze-export-common")
            .role(Role::Group)
            .aria_label(read_out)
            .test_support()
            .into_any_element()
    }

    fn category(&self, category: Category, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let available = self.available(category);
        let active = available && !self.off.contains(&category);
        let name = cx.t(&format!("analyze.export.category.{}", category.as_str()));
        // As the web app, only the built-in layout is named here.
        let layout =
            |id: &str| (id == BUILTIN_QWERTY_LAYOUT_ID).then(|| BUILTIN_QWERTY_LAYOUT_NAME.to_owned());
        // The layouts of an upload are picked under the category.
        let picking = category == Category::LayoutComparison && self.upload.is_some();
        let specifics = if picking {
            Vec::new()
        } else {
            specifics_for(
                &self.format.catalog,
                category,
                &self.context.filters,
                self.context.fingers.len(),
                layout,
            )
        };
        let read_out = std::iter::once(name.to_string()).chain(specifics.iter().cloned()).collect::<Vec<_>>();
        let id = SharedString::from(format!("analyze-export-toggle-{}", category.as_str()));
        let details = (!specifics.is_empty()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .gap_x(space(3.))
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(palette.content_muted)
                .children(specifics.into_iter().map(SharedString::from))
        });
        let button = BaseButton::new(id)
            .accessibility_label(SharedString::from(read_out.join(", ")))
            .aria_selected(active)
            .flex()
            .flex_col()
            .items_start()
            .w_full()
            .gap(space(1.))
            .when(available, |this| this.cursor_pointer())
            .child(
                div().text_size(TEXT_SM).line_height(LINE_SM).font_weight(FontWeight::SEMIBOLD).child(name),
            )
            .children(details)
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.available(category) && !this.off.remove(&category) {
                    this.off.insert(category);
                }
                cx.notify();
            }));
        match &self.upload {
            // The card holds the category and the layouts it is made of.
            Some(upload) if picking => {
                let picker = self.target_picker(upload, cx);
                card(div().flex().flex_col().gap(space(1.)), active, &palette)
                    .child(button)
                    .child(picker)
                    .into_any_element()
            }
            _ => card(button, active, &palette).when(!available, |this| this.opacity(0.6)).into_any_element(),
        }
    }
}

/// The look of a category's card (`categoryRowClass`).
fn card<S: Styled>(element: S, active: bool, palette: &Palette) -> S {
    let element = element.rounded(RADIUS_MD).border_rem(1.).px(space(3.)).py(space(2.));
    if active {
        element.border_color(palette.accent).bg(with_alpha(palette.accent, 0.1)).text_color(palette.content)
    } else {
        element.border_color(palette.edge).text_color(palette.content_muted)
    }
}

impl Render for ExportModal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let view = cx.entity();
        let close = move |_: &mut Window, cx: &mut gpui_kit::App| {
            view.update(cx, |_, cx| cx.emit(ExportEvent::Close));
        };
        let conditions = self.conditions(cx);
        let categories: Vec<_> = CATEGORIES.into_iter().map(|c| self.category(c, cx)).collect();
        let note = |id: &'static str, text: SharedString, color| {
            div()
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(color)
                .child(text.clone())
                .id(id)
                .role(Role::Status)
                .aria_label(text)
                .test_support()
        };
        let missing = self.context.keymap().is_none().then(|| {
            let text = cx.t("analyze.export.snapshotMissing");
            note("analyze-export-snapshot-warning", text, palette.content_muted)
        });
        let error = self.error.clone().map(|text| note("analyze-export-error", text, palette.danger));
        let apps = self.upload.as_ref().and_then(|upload| self.app_picker(upload, cx));
        let failure = self.upload.as_ref().and_then(|upload| upload.failure.clone());
        let failure = failure.map(|text| note("analyze-export-upload-result", text, palette.danger));
        let shut = close.clone();
        let head = div().flex().justify_end().px(space(3.)).pt(space(3.)).child(
            IconButton::new("analyze-export-close", IconName::X, cx.t("common.close"))
                .on_click(move |_, window, cx| shut(window, cx)),
        );
        let body = div()
            .id("analyze-export-body")
            .flex()
            .flex_col()
            .gap(space(3.))
            .px(space(5.))
            .pb(space(3.))
            .overflow_y_scroll()
            .child(conditions)
            .child(div().flex().flex_col().gap(space(2.)).children(categories))
            .children(apps)
            .children(missing)
            .children(error)
            .children(failure);
        let (label, busy) = match &self.upload {
            Some(upload) => (self.confirm_label(upload, cx), upload.busy),
            None => (cx.t("analyze.export.confirm"), self.exporting),
        };
        let confirm = Button::new("analyze-export-confirm", label)
            .variant(ButtonVariant::Filter)
            .disabled(busy || self.picked().is_empty())
            .on_click(cx.listener(|this, _, _, cx| this.confirm(cx)));
        let footer = div()
            .flex()
            .justify_end()
            .border_top_rem(1.)
            .border_color(palette.edge)
            // The panel clips its corners square, so the footer rounds its own.
            .rounded_bl(RADIUS_2XL)
            .rounded_br(RADIUS_2XL)
            .bg(palette.surface)
            .px(space(5.))
            .py(space(3.))
            .child(confirm);
        Modal::new("analyze-export-modal", cx.t("analyze.export.categoriesLabel"))
            .width(MODAL_NOTIFY)
            .on_close(close)
            .child(head)
            .child(body)
            .child(footer)
    }
}
