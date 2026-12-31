// SPDX-License-Identifier: GPL-2.0-or-later
//! The Find on Hub tab of a pack window (PackHubTab.tsx,
//! PackHubResultRow.tsx, ThemeHubRow.tsx, the HubTable of
//! KeyLabelsInstalledTable.tsx and PackHubEmptyState.tsx).

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, FontWeight, Role, SharedString, TestSupportExt as _, Window, div};
use pipette_i18n::{Args, Span};

use super::window::PackWindow;
use crate::components::{Button, ButtonVariant, RemStyled as _, TextInput, with_scrollbar};
use crate::i18n::{Translate as _, catalog};
use crate::metrics::{LINE_SM, LINE_XS, RADIUS, TEXT_SM, TEXT_XS, space};
use crate::state::packs::{HubItem, PackKind};
use crate::theme::ActivePalette as _;

/// The Hub page of the posts of `kind`, under `origin`.
pub(super) fn post_url(origin: &str, kind: PackKind, post: &str) -> String {
    let route = match kind {
        PackKind::Language => "i18n-packs",
        PackKind::Theme => "theme-packs",
        PackKind::KeyLabels => "key-labels",
    };
    // As `encodeURIComponent` writes it.
    let id: String = post
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect();
    format!("{}/{route}/{id}", origin.trim_end_matches('/'))
}

/// The Hub's list of everything of `kind`.
fn category_url(origin: &str, kind: PackKind) -> String {
    let category = match kind {
        PackKind::Language => "i18nPacks",
        PackKind::Theme => "themePacks",
        PackKind::KeyLabels => "keyLabels",
    };
    format!("{}/?category={category}", origin.trim_end_matches('/'))
}

impl PackWindow {
    /// The search box and its button, above the Hub tab.
    pub(super) fn search_bar(&self, kind: PackKind, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let prefix = Self::prefix(kind);
        let searching = self.model.read(cx).search_state().searching();
        let typed = self.search.read(cx).value().trim().encode_utf16().count();
        let label = match (searching, kind) {
            (true, _) => "keyLabels.searching",
            (false, PackKind::KeyLabels) => "keyLabels.search",
            (false, _) => "i18n.search",
        };
        let input = TextInput::new(
            SharedString::from(format!("{prefix}-search-input")),
            &self.search,
            cx.t("common.searchPlaceholder"),
        )
        .placeholder(cx.t("common.searchPlaceholder"));
        let button = Button::new(SharedString::from(format!("{prefix}-search-button")), cx.t(label))
            .variant(ButtonVariant::Primary)
            .disabled(searching || typed < 2)
            .on_click(cx.listener(|this, _, _, cx| this.search_now(cx)));
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(space(2.))
            .px(space(4.))
            .py(space(3.))
            .border_bottom_rem(1.)
            .border_color(palette.edge)
            .child(div().flex_1().min_w_0().child(input))
            .child(div().flex_shrink_0().child(button))
            .into_any_element()
    }

    pub(super) fn search_now(&mut self, cx: &mut Context<Self>) {
        let query = self.search.read(cx).value().trim().to_owned();
        self.model.update(cx, |model, cx| model.run_search(query, cx));
    }

    /// Nothing found, or before a search where to look.
    fn hub_empty(&self, kind: PackKind, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let prefix = Self::prefix(kind);
        let model = self.model.read(cx);
        let searched = model.search_state().searched();
        let origin = model.origin(cx);
        let found_none = match kind {
            PackKind::Language => "i18n.hubEmpty",
            PackKind::Theme => "themePacks.hubEmpty",
            PackKind::KeyLabels => "keyLabels.hubEmpty",
        };
        let line = div()
            .id(SharedString::from(format!("{prefix}-hub-empty")))
            .test_support()
            .flex()
            .flex_wrap()
            .justify_center()
            .py(space(4.))
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .text_color(palette.content_muted);
        if searched {
            let text = cx.t(found_none);
            return line.role(Role::Status).aria_label(text.clone()).child(text).into_any_element();
        }
        let spans = catalog(cx).rich("common.findOnHubHint", &Args::new(), &["hub"]);
        let parts = spans.into_iter().map(|span| match span {
            Span::Text(text) => div().child(text).into_any_element(),
            Span::Tag { children, .. } => {
                let text: String = children
                    .into_iter()
                    .filter_map(|child| match child {
                        Span::Text(text) => Some(text),
                        Span::Tag { .. } => None,
                    })
                    .collect();
                let url = category_url(&origin, kind);
                Button::new(SharedString::from(format!("{prefix}-hub-initial-link")), text)
                    .variant(ButtonVariant::LinkAccent)
                    .text_size(TEXT_SM)
                    .line_height(LINE_SM)
                    .on_click(move |_, _, cx| cx.open_url(&url))
                    .into_any_element()
            }
        });
        line.children(parts).into_any_element()
    }

    fn hub_row(&self, kind: PackKind, item: &HubItem, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let prefix = Self::prefix(kind);
        let model = self.model.read(cx);
        let busy = model.importing() || model.pending() == Some(item.post.as_str());
        let installed = model.installed(item);
        let previewing = model.previewing() == Some(item.post.as_str());
        let origin = model.origin(cx);
        let part = |name: &str| SharedString::from(format!("{prefix}-{name}-{}", item.post));
        let post = item.post.clone();
        let download = (!installed).then(|| {
            let id = if kind == PackKind::KeyLabels { part("download") } else { part("hub-download") };
            Button::new(id, cx.t("keyLabels.actionDownload"))
                .variant(ButtonVariant::LinkAccent)
                .disabled(busy)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.model.update(cx, |model, cx| model.download(&post, cx));
                }))
        });
        let installed = installed.then(|| {
            let text = cx.t("common.installed");
            div()
                .id(part("hub-installed"))
                .role(Role::Label)
                .aria_label(text.clone())
                .test_support()
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(palette.content_muted)
                .child(text)
        });
        let preview = (kind == PackKind::Theme).then(|| {
            let post = item.post.clone();
            let label = if previewing { "themePacks.previewing" } else { "themePacks.preview" };
            let color = if previewing { palette.success } else { palette.content_secondary };
            Button::new(part("hub-preview"), cx.t(label))
                .variant(ButtonVariant::LinkMuted)
                .text_color(color)
                .pressed(previewing)
                .disabled(busy)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.model.update(cx, |model, cx| model.preview(&post, cx));
                }))
        });
        let name = div()
            .truncate()
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .font_weight(FontWeight::MEDIUM)
            .text_color(palette.content)
            .child(SharedString::from(item.name.clone()));
        let row = div()
            .id(part("hub-row"))
            .test_support()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(space(3.))
            .rounded(RADIUS)
            .border_rem(1.)
            .border_color(palette.edge)
            .bg(palette.surface)
            .px(space(3.))
            .py(space(2.));
        if kind == PackKind::KeyLabels {
            let url = post_url(&origin, kind, &item.post);
            let open = Button::new(part("hub-open"), cx.t("hub.openInBrowser"))
                .variant(ButtonVariant::LinkAccent)
                .on_click(move |_, _, cx| cx.open_url(&url));
            return row
                .child(div().flex_1().min_w_0().child(name))
                .child(
                    div()
                        .w(space(40.))
                        .truncate()
                        .text_size(TEXT_XS)
                        .line_height(LINE_XS)
                        .text_color(palette.content_secondary)
                        .child(SharedString::from(item.author.clone())),
                )
                .child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .w(space(32.))
                        .items_center()
                        .justify_end()
                        .gap(space(3.))
                        .child(open)
                        .children(download)
                        .children(installed),
                )
                .into_any_element();
        }
        let about = if item.author.is_empty() {
            format!("v{}", item.version)
        } else {
            format!("v{} · {}", item.version, item.author)
        };
        row.child(div().flex_1().min_w_0().child(name).child(
            div().text_size(TEXT_XS).line_height(LINE_XS).text_color(palette.content_muted).child(about),
        ))
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(space(2.))
                .children(preview)
                .children(download)
                .children(installed),
        )
        .into_any_element()
    }

    /// The posts found.
    pub(super) fn hub_list(&self, kind: PackKind, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let prefix = Self::prefix(kind);
        let found: Vec<HubItem> = self.model.read(cx).search_state().results().to_vec();
        let children: Vec<AnyElement> = if found.is_empty() {
            vec![self.hub_empty(kind, cx)]
        } else {
            found.iter().map(|item| self.hub_row(kind, item, cx)).collect()
        };
        let scroll = div()
            .id(SharedString::from(format!("{prefix}-hub-list")))
            .test_support()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(space(2.))
            .px(space(4.))
            .py(space(2.))
            .overflow_y_scroll()
            .track_scroll(&self.hub_scroll)
            .children(children);
        let bar = SharedString::from(format!("{prefix}-hub-scrollbar"));
        with_scrollbar(bar.into(), &self.hub_scroll, scroll).into_any_element()
    }
}

/// Opens the Hub page of the installed pack's post.
pub(super) fn open_post(origin: &str, kind: PackKind, post: &str) -> impl Fn(&mut App) + use<> {
    let url = post_url(origin, kind, post);
    move |cx| cx.open_url(&url)
}
