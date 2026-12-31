// SPDX-License-Identifier: GPL-2.0-or-later
//! Drawing the language dialog.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, Context, ElementId, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, prelude::*,
};
use pipette_i18n::Args;
use pipette_typing_test::kana_initial::KANA_ROW_COLUMNS;

use super::super::panel::option_button;
use super::entries::{Pack, Text, Work};
use super::{LanguageDialog, Row, Tab};
use crate::assets::IconName;
use crate::components::{
    Button, ButtonVariant, Icon, Modal, ModalHeader, ModalHeaderStyle, ModalHeight, RemStyled as _, RowList,
    TabBar, TabStyle, TextInput, Tooltip,
};
use crate::i18n::Translate as _;
use crate::metrics::{
    ICON_SM, LINE_SM, LINE_XS, MODAL_LG, RADIUS, RADIUS_MD, TEXT_2XS, TEXT_SM, TEXT_XS, rem, space,
};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// A row is two lines high in the catalog.
const ROW_HEIGHT: f32 = 36.;
const WORK_HEIGHT: f32 = 52.;

fn caption(text: SharedString, cx: &App) -> gpui_kit::Div {
    div()
        .flex_shrink_0()
        .text_size(TEXT_XS)
        .line_height(LINE_XS)
        .text_color(cx.palette().content_muted)
        .child(text)
}

fn romaji_badge(cx: &App) -> gpui_kit::Div {
    let palette = cx.palette();
    div()
        .flex_shrink_0()
        .rounded(RADIUS)
        .px(space(2.))
        .py(space(0.5))
        .bg(with_alpha(palette.accent, 0.2))
        .text_color(palette.accent)
        .text_size(TEXT_XS)
        .line_height(LINE_XS)
        .child(cx.t("editor.typingTest.language.romajiBadge"))
}

/// The name of a row, checked and in the accent colour for the current one.
fn name(text: SharedString, current: bool, cx: &App) -> gpui_kit::Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap(space(2.))
        .children(current.then(|| Icon::new(IconName::Check).size(ICON_SM).color(palette.accent)))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(if current { palette.accent } else { palette.content })
                .when(current, |this| this.font_weight(FontWeight::SEMIBOLD))
                .child(text),
        )
}

/// A small icon button at the end of a row, which keeps the row's click.
fn row_button(
    id: impl Into<ElementId>,
    icon: IconName,
    label: SharedString,
    act: impl Fn(&mut Window, &mut App) + 'static,
) -> Button {
    Button::icon_only(id, icon, label)
        .variant(ButtonVariant::ToolbarInactive)
        .icon_size(ICON_SM)
        .border_rem(0.)
        .p(space(1.))
        .rounded(RADIUS)
        .flex_shrink_0()
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            act(window, cx);
        })
}

/// The turning icon in place of the button of what is being fetched.
fn busy(id: impl Into<ElementId>, cx: &App) -> AnyElement {
    div()
        .id(id)
        .flex_shrink_0()
        .p(space(1.))
        .child(Icon::new(IconName::LoaderCircle).size(ICON_SM).color(cx.palette().content_muted).spinning())
        .test_support()
        .into_any_element()
}

fn row_frame(
    id: impl Into<ElementId>,
    current: bool,
    choosable: bool,
    cx: &App,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let palette = cx.palette();
    div()
        .id(id)
        .flex()
        .size_full()
        .items_center()
        .gap(space(2.))
        .px(space(4.))
        .text_size(TEXT_SM)
        .line_height(LINE_SM)
        .when(current, |row| row.bg(with_alpha(palette.accent, 0.1)))
        .when(!current && choosable, |row| row.cursor_pointer().hover(|s| s.bg(palette.surface_alt)))
}

impl LanguageDialog {
    fn choose_on_click(
        row: gpui_kit::Stateful<gpui_kit::Div>,
        chosen: Row,
        dialog: &Entity<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let dialog = dialog.clone();
        row.on_click(move |_, window, cx| {
            dialog.update(cx, |this, cx| this.choose(&chosen, window, cx));
        })
    }

    fn pack_row(&self, pack: &Pack, current: bool, at: usize, dialog: &Entity<Self>, cx: &App) -> AnyElement {
        let palette = cx.palette();
        let count = Args::new().with("count", pack.count);
        let unit = if self.tab == Tab::Sentences {
            "editor.typingTest.language.lines"
        } else {
            "editor.typingTest.language.words"
        };
        let row = row_frame(("typing-language-row", at), current, pack.downloaded, cx)
            .child(
                name(pack.shown_name().into(), current, cx)
                    .children(pack.right_to_left.then(|| {
                        div()
                            .flex_shrink_0()
                            .rounded(RADIUS)
                            .px(space(1.))
                            .bg(palette.surface_alt)
                            .text_size(TEXT_2XS)
                            .text_color(palette.content_muted)
                            .child("RTL")
                    }))
                    .children(pack.romaji().then(|| romaji_badge(cx))),
            )
            .child(caption(cx.t_args(unit, &count), cx));
        let button = if !pack.downloaded {
            let dialog = dialog.clone();
            let name = pack.name.clone();
            Some(if self.busy.contains(&pack.name) {
                busy(("typing-language-busy", at), cx)
            } else {
                let label = cx.t("keyLabels.actionDownload");
                row_button(("typing-language-download", at), IconName::Download, label, move |_, cx| {
                    dialog.update(cx, |this, cx| this.download(name.clone(), cx));
                })
                .into_any_element()
            })
        } else if pack.deletable {
            let dialog = dialog.clone();
            let name = pack.name.clone();
            let label = cx.t("common.delete");
            let delete = row_button(("typing-language-delete", at), IconName::Trash2, label, move |_, cx| {
                dialog.update(cx, |this, cx| this.delete_pack(name.clone(), cx));
            });
            Some(delete.into_any_element())
        } else {
            None
        };
        Self::choose_on_click(row, Row::Pack(pack.clone()), dialog)
            .children(button)
            .test_support()
            .into_any_element()
    }

    fn work_row(
        &self,
        work: &Work,
        text: Option<&Text>,
        current: bool,
        at: usize,
        dialog: &Entity<Self>,
        cx: &App,
    ) -> AnyElement {
        let palette = cx.palette();
        let error = self.work_errors.get(&work.id);
        let under: Option<(SharedString, gpui_kit::Rgba)> = match error {
            Some(error) => Some((error.clone(), palette.danger)),
            None => (!work.author.is_empty()).then(|| (work.author.clone().into(), palette.content_muted)),
        };
        let title = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(
                name(work.title.clone().into(), current, cx)
                    .children(text.is_some_and(|t| t.romaji).then(|| romaji_badge(cx))),
            )
            .children(under.map(|(line, color)| {
                div().truncate().text_size(TEXT_XS).line_height(LINE_XS).text_color(color).child(line)
            }));
        let chars = Args::new().with("count", work.chars);
        let row = row_frame(("typing-language-row", at), current, text.is_some(), cx)
            .gap(space(3.))
            .child(title)
            .child(caption(cx.t_args("editor.typingTest.language.estimatedChars", &chars), cx));
        let button = match text {
            None if self.busy.contains(&work.id) => busy(("typing-language-busy", at), cx),
            None => {
                let dialog = dialog.clone();
                let id = work.id.clone();
                let label = cx.t("editor.typingTest.language.catalogImportAction");
                row_button(("typing-language-download", at), IconName::Download, label, move |window, cx| {
                    dialog.update(cx, |this, cx| this.import_work(id.clone(), window, cx));
                })
                .into_any_element()
            }
            Some(text) => self.delete_text_button(text, at, dialog, cx).into_any_element(),
        };
        let chosen = Row::Work(work.clone(), text.cloned());
        Self::choose_on_click(row, chosen, dialog).child(button).test_support().into_any_element()
    }

    fn delete_text_button(&self, text: &Text, at: usize, dialog: &Entity<Self>, cx: &App) -> Button {
        let dialog = dialog.clone();
        let id = text.id.clone();
        let label = cx.t("common.delete");
        row_button(("typing-language-delete", at), IconName::Trash2, label, move |_, cx| {
            dialog.update(cx, |this, cx| this.delete_text(id.clone(), cx));
        })
    }

    fn text_row(&self, text: &Text, current: bool, at: usize, dialog: &Entity<Self>, cx: &App) -> AnyElement {
        let (words, size) = text.size();
        let unit =
            if words { "editor.typingTest.language.words" } else { "editor.typingTest.language.lines" };
        let row = row_frame(("typing-language-row", at), current, true, cx)
            .child(
                name(text.name.clone().into(), current, cx).children(text.romaji.then(|| romaji_badge(cx))),
            )
            .child(caption(cx.t_args(unit, &Args::new().with("count", size)), cx))
            .child(self.delete_text_button(text, at, dialog, cx));
        Self::choose_on_click(row, Row::Text(text.clone()), dialog).test_support().into_any_element()
    }

    fn row(&self, at: usize, dialog: &Entity<Self>, cx: &App) -> AnyElement {
        let Some(row) = self.rows.get(at) else { return div().into_any_element() };
        let current = self.is_current(row);
        match row {
            Row::Header(key) => div()
                .flex()
                .size_full()
                .items_end()
                .px(space(4.))
                .pb(space(2.))
                .bg(cx.palette().surface)
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.palette().content_muted)
                .child(SharedString::from(cx.t(key).to_uppercase()))
                .into_any_element(),
            Row::Pack(pack) => self.pack_row(pack, current, at, dialog, cx),
            Row::Work(work, text) => self.work_row(work, text.as_ref(), current, at, dialog, cx),
            Row::Text(text) => self.text_row(text, current, at, dialog, cx),
        }
    }

    /// The romaji filter beside the search and the import button.
    fn romaji_filter(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let label = cx.t("editor.typingTest.language.romajiFilter");
        let button = option_button(
            "typing-language-romaji",
            cx.t("editor.typingTest.language.romajiBadge"),
            self.filter.romaji_only,
        )
        .aria_label(label.clone())
        .on_click({
            let dialog = cx.entity();
            move |_, _, cx| {
                dialog.update(cx, |this, cx| {
                    this.filter.romaji_only = !this.filter.romaji_only;
                    this.changed(cx);
                });
            }
        });
        div().flex().child(Tooltip::new("typing-language-romaji-tip", label, button))
    }

    fn kana_buttons(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let palette = cx.palette();
        let button =
            |id: ElementId, label: char, active: bool, pick: fn(&mut Self, char), cx: &mut Context<Self>| {
                div()
                    .id(id)
                    .test_support()
                    .flex()
                    .size(rem(24.))
                    .items_center()
                    .justify_center()
                    .rounded(RADIUS)
                    .text_size(TEXT_SM)
                    .cursor_pointer()
                    .text_color(if active { palette.accent } else { palette.content_muted })
                    .when(active, |b| b.bg(with_alpha(palette.accent, 0.1)).font_weight(FontWeight::SEMIBOLD))
                    .hover(|s| s.text_color(palette.accent))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        pick(this, label);
                        this.changed(cx);
                    }))
                    .child(label.to_string())
            };
        let rows: Vec<_> = KANA_ROW_COLUMNS
            .iter()
            .map(|&(row, _)| {
                let pick = |this: &mut Self, row: char| {
                    this.filter.kana_row = (this.filter.kana_row != Some(row)).then_some(row);
                    this.filter.kana_column = None;
                };
                button(
                    ("typing-kana-row", row as usize).into(),
                    row,
                    self.filter.kana_row == Some(row),
                    pick,
                    cx,
                )
            })
            .collect();
        let line = || div().flex().flex_wrap().items_center().gap(space(1.));
        let mut grid =
            div().flex().flex_col().gap(space(2.)).child(
                line().children(rows).child(caption(cx.t("editor.typingTest.language.kanaRowLabel"), cx)),
            );
        if let Some(&(_, columns)) =
            KANA_ROW_COLUMNS.iter().find(|(row, _)| Some(*row) == self.filter.kana_row)
        {
            let columns: Vec<_> = columns
                .chars()
                .map(|column| {
                    let pick = |this: &mut Self, column: char| {
                        this.filter.kana_column = (this.filter.kana_column != Some(column)).then_some(column);
                    };
                    let active = self.filter.kana_column == Some(column);
                    button(("typing-kana-column", column as usize).into(), column, active, pick, cx)
                })
                .collect();
            grid = grid.child(line().children(columns));
        }
        grid
    }

    /// The import button, or the question whether to overwrite.
    fn import_bar(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let palette = cx.palette();
        let dialog = cx.entity();
        let mut bar = div().flex().flex_col().gap(space(1.));
        if let Some(name) = &self.overwrite {
            let prompt = cx.t_args(
                "editor.typingTest.language.importOverwritePrompt",
                &Args::new().with("name", name.as_str()),
            );
            let confirm = {
                let dialog = dialog.clone();
                Button::new("typing-import-overwrite", cx.t("editor.typingTest.language.confirmOverwrite"))
                    .variant(ButtonVariant::DangerOutline)
                    .on_click(move |_, _, cx| dialog.update(cx, |this, cx| this.confirm_overwrite(cx)))
            };
            let cancel =
                Button::new("typing-import-keep", cx.t("common.cancel")).on_click(move |_, _, cx| {
                    dialog.update(cx, |this, cx| {
                        this.overwrite = None;
                        cx.notify();
                    });
                });
            bar = bar.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(space(2.))
                    .child(div().text_size(TEXT_SM).text_color(palette.content_secondary).child(prompt))
                    .child(div().flex().gap(space(2.)).child(confirm).child(cancel)),
            );
        } else if self.importing {
            // The import button, turning while the file is chosen and read.
            bar = bar.child(
                div()
                    .id("typing-import-busy")
                    .flex()
                    .w_full()
                    .items_center()
                    .justify_center()
                    .gap(space(2.))
                    .px(space(3.))
                    .py(space(1.5))
                    .rounded(RADIUS_MD)
                    .border_rem(1.)
                    .border_color(palette.edge)
                    .opacity(0.5)
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .text_color(palette.content_secondary)
                    .child(Icon::new(IconName::LoaderCircle).size(ICON_SM).spinning())
                    .child(cx.t("editor.typingTest.language.import"))
                    .test_support(),
            );
        } else {
            bar = bar.child(
                Button::new("typing-import", cx.t("editor.typingTest.language.import"))
                    .icon(IconName::FileUp)
                    .icon_size(ICON_SM)
                    .w_full()
                    .justify_center()
                    .rounded(RADIUS_MD)
                    .on_click(move |_, _, cx| dialog.update(cx, |this, cx| this.import(cx))),
            );
        }
        bar.children(self.import_error.clone().map(|error| {
            div().flex().justify_center().text_size(TEXT_XS).text_color(palette.danger).child(error)
        }))
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let palette = cx.palette();
        let bar = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(space(2.))
            .px(space(4.))
            .py(space(2.))
            .border_bottom_rem(1.)
            .border_color(palette.edge);
        let search = |placeholder: &str, cx: &App| {
            let text = cx.t(placeholder);
            TextInput::new("typing-language-search", &self.search, text.clone()).placeholder(text)
        };
        match self.tab {
            Tab::Words | Tab::Sentences => bar
                .child(search("editor.typingTest.language.searchPlaceholder", cx))
                .child(self.romaji_filter(cx)),
            Tab::Aozora => bar
                .child(search("editor.typingTest.language.catalogSearchPlaceholder", cx))
                .child(self.kana_buttons(cx)),
            Tab::Import => bar.child(self.import_bar(cx)).child(self.romaji_filter(cx)),
        }
    }

    /// The offer of a newer dataset.
    fn banner(&self, cx: &mut Context<Self>) -> Option<gpui_kit::Div> {
        let provider = self.tab.provider().filter(|p| self.updates.contains(p))?;
        let palette = cx.palette();
        let updating = self.updating.contains(provider);
        let label = if updating {
            "editor.typingTest.language.datasetUpdating"
        } else {
            "editor.typingTest.language.datasetUpdate"
        };
        let dialog = cx.entity();
        let button = Button::new("typing-dataset-update", cx.t(label))
            .variant(ButtonVariant::AccentOutline)
            .disabled(updating)
            .on_click(move |_, _, cx| dialog.update(cx, |this, cx| this.apply_update(provider, cx)));
        Some(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_between()
                .gap(space(3.))
                .px(space(4.))
                .py(space(2.))
                .border_bottom_rem(1.)
                .border_color(palette.edge)
                .bg(with_alpha(palette.accent, 0.05))
                .child(
                    div()
                        .text_size(TEXT_SM)
                        .text_color(palette.content_secondary)
                        .child(cx.t("editor.typingTest.language.datasetUpdateAvailable")),
                )
                .child(button),
        )
    }

    /// The line shown instead of an empty list.
    fn nothing(&self, cx: &App) -> Option<gpui_kit::Div> {
        if !self.rows.is_empty() {
            return None;
        }
        let palette = cx.palette();
        let (key, color) = match self.tab {
            _ if self.failed() => ("editor.typingTest.language.catalogLoadFailed", palette.danger),
            Tab::Import => ("editor.typingTest.language.importEmpty", palette.content_muted),
            _ => ("editor.typingTest.language.noResults", palette.content_muted),
        };
        Some(
            div()
                .flex()
                .justify_center()
                .px(space(4.))
                .py(space(6.))
                .text_size(TEXT_SM)
                .text_color(color)
                .child(cx.t(key)),
        )
    }
}

impl Render for LanguageDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = cx.t("editor.typingTest.language.title");
        let dialog = cx.entity();
        let close = {
            let dialog = dialog.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| {
                dialog.update(cx, |this, cx| this.close(window, cx));
            })
        };
        let mut tabs = TabBar::new("typing-language", self.tab.id()).style(TabStyle::Pack);
        for (_, id, key) in Tab::ALL {
            tabs = tabs.tab(id, cx.t(key));
        }
        let entity = dialog.clone();
        let tabs = tabs.on_change(move |id, window, cx| {
            let Some(&(tab, ..)) = Tab::ALL.iter().find(|(_, name, _)| *name == id.as_ref()) else { return };
            entity.update(cx, |this, cx| this.select_tab(tab, window, cx));
        });
        let toolbar = self.toolbar(cx);
        let banner = self.banner(cx);
        let height = if self.tab == Tab::Aozora { WORK_HEIGHT } else { ROW_HEIGHT };
        let rows = dialog.clone();
        let list = RowList::new("typing-language-list", title.clone(), self.rows.len(), rem(height), {
            move |at, _, cx| rows.read(cx).row(at, &rows, cx)
        })
        .gap(rem(0.))
        .track_scroll(&self.scroll);
        let nothing = self.nothing(cx);
        let header_close = Rc::clone(&close);
        Modal::new("typing-language", title.clone())
            // The catalog's lists are on the window's colour (`bg-surface`).
            .bg(cx.palette().surface)
            .width(MODAL_LG)
            .height(ModalHeight::Fraction(0.8))
            .escape_from_input()
            .initial_focus(&{
                use gpui_kit::Focusable as _;
                self.search.focus_handle(cx)
            })
            .on_close(move |window, cx| close(window, cx))
            .child(
                ModalHeader::new(title, "typing-language-close", move |window, cx| header_close(window, cx))
                    .style(ModalHeaderStyle::Divided),
            )
            .child(div().flex_shrink_0().child(tabs))
            .child(toolbar)
            .children(banner)
            .children(nothing)
            .child(list)
    }
}
