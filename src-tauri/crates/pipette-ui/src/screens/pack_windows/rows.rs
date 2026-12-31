// SPDX-License-Identifier: GPL-2.0-or-later
//! The rows of a pack window (PackListRow.tsx, PackNameCell.tsx,
//! PackDeleteActions.tsx, LanguageInstalledRow.tsx, ThemePackRow.tsx and
//! KeyLabelsInstalledTable.tsx) and the app's own themes above the theme
//! packs.

use gpui_kit::accesskit::Toggled;
use gpui_kit::base::Button as BaseButton;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, ElementId, FontWeight, KeyDownEvent, Role, SharedString, TestSupportExt as _,
    Window, div,
};
use pipette_i18n::Args;
use pipette_js_json::Value;

use super::window::{PackWindow, message};
use crate::assets::IconName;
use crate::components::{
    Button, ButtonVariant, Icon, IconButton, NameInput, RemStyled as _, focus_ring, keyed_focus,
};
use crate::i18n::Translate as _;
use crate::metrics::{
    ICON_MD, ICON_SM, ICON_XL, LINE_SM, LINE_XS, RADIUS, RADIUS_MD, TEXT_SM, TEXT_XS, rem, space,
};
use crate::state::packs::{Badge, PackKind, PackRow};
use crate::state::{BUILTIN_LANGUAGE, app_state};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// `rounded-md`, for the focus ring.
const RADIUS_MD_PX: f32 = 6.;

/// The row being dragged, shown under the pointer.
#[derive(Clone)]
struct Dragged {
    id: String,
    name: SharedString,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        div()
            .rounded(RADIUS)
            .border_rem(1.)
            .border_color(palette.accent)
            .bg(palette.surface)
            .px(space(3.))
            .py(space(2.))
            .text_size(TEXT_SM)
            .text_color(palette.content)
            .child(self.name.clone())
    }
}

/// The id a row's parts are named after: the built-in English pack goes by
/// its config value.
fn key_of(kind: PackKind, row: &PackRow) -> &str {
    if kind == PackKind::Language && row.builtin { BUILTIN_LANGUAGE } else { &row.id }
}

fn name_of(kind: PackKind, row: &PackRow, cx: &App) -> SharedString {
    if kind == PackKind::KeyLabels && row.builtin {
        cx.t("keyLabels.qwertyDefaultName")
    } else {
        row.name.clone().into()
    }
}

/// What the config holds of the theme or language in use.
fn in_use(key: &str, default: &str, cx: &App) -> String {
    app_state(cx).config.read(cx).text(key).unwrap_or(default).to_owned()
}

fn use_value(key: &'static str, value: &str, cx: &mut App) {
    let config = app_state(cx).config.clone();
    config.update(cx, |config, cx| config.set(key, Value::from(value), cx));
}

/// A column of fixed place in a row's first line.
fn column(id: SharedString, text: SharedString, cx: &App) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .role(Role::Label)
        .aria_label(text.clone())
        .flex_shrink_0()
        .whitespace_nowrap()
        .text_size(TEXT_XS)
        .line_height(LINE_XS)
        .text_color(cx.palette().content_muted)
        .child(text)
}

impl PackWindow {
    /// The themes the app has of its own, above the theme packs.
    pub(super) fn builtin_themes(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let active = in_use("theme", "system", cx);
        let importing = self.model.read(cx).importing();
        let themes = [("system", IconName::Monitor), ("light", IconName::Sun), ("dark", IconName::Moon)];
        let buttons = themes.map(|(mode, icon)| {
            let chosen = active == mode;
            let name = cx.t(&format!("theme.{mode}"));
            let label = cx.t_args("themePacks.selectTheme", &Args::new().with("name", name.as_ref()));
            let mark = if chosen { IconName::CircleCheck } else { IconName::Circle };
            let id = ElementId::Name(format!("theme-packs-builtin-{mode}").into());
            let focus = keyed_focus(&id, window, cx);
            let ring = focus_ring(&focus, RADIUS_MD_PX, window, cx);
            BaseButton::new(id)
                .track_focus(&focus)
                .disabled(importing)
                .accessibility_label(label)
                .aria_toggled(if chosen { Toggled::True } else { Toggled::False })
                .relative()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(space(1.5))
                .rounded(RADIUS_MD)
                .px(space(3.))
                .py(space(2.))
                .text_size(TEXT_SM)
                .line_height(LINE_SM)
                .font_weight(FontWeight::MEDIUM)
                .map(|this| {
                    if chosen {
                        this.bg(with_alpha(palette.accent, 0.15)).text_color(palette.accent)
                    } else {
                        this.text_color(palette.content_secondary)
                    }
                })
                .when(importing, |this| this.opacity(0.5))
                .when(!importing, |this| {
                    this.cursor_pointer()
                        .hover(move |style| if chosen { style } else { style.text_color(palette.content) })
                        .on_click(move |_, _, cx| use_value("theme", mode, cx))
                })
                .child(Icon::new(mark).size(ICON_MD))
                .child(Icon::new(icon).size(ICON_MD))
                .child(name)
                .children(ring)
        });
        div()
            .flex()
            .flex_shrink_0()
            .gap(space(0.5))
            .rounded(RADIUS)
            .border_rem(1.)
            .border_color(palette.edge)
            .bg(palette.surface)
            .p(space(1.))
            .children(buttons)
            .into_any_element()
    }

    /// The circle that chooses a theme or language pack.
    fn choose(
        &self,
        kind: PackKind,
        row: &PackRow,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (key, default, value) = match kind {
            PackKind::Language if row.builtin => ("language", BUILTIN_LANGUAGE, BUILTIN_LANGUAGE.to_owned()),
            PackKind::Language => ("language", BUILTIN_LANGUAGE, format!("pack:{}", row.id)),
            PackKind::Theme => ("theme", "system", format!("pack:{}", row.id)),
            PackKind::KeyLabels => return None,
        };
        let chosen = in_use(key, default, cx) == value;
        let text = if kind == PackKind::Language { "i18n.selectLanguage" } else { "themePacks.selectTheme" };
        let label = cx.t_args(text, &Args::new().with("name", row.name.as_str()));
        let id = SharedString::from(format!("{}-select-{}", Self::prefix(kind), key_of(kind, row)));
        let icon = if chosen { IconName::CircleCheck } else { IconName::Circle };
        Some(
            IconButton::new(id, icon, label)
                .size(ICON_XL)
                .pressed(chosen)
                .disabled(busy)
                .on_click(move |_, _, cx| use_value(key, &value, cx))
                .into_any_element(),
        )
    }

    /// The name: a text, a text that starts a rename, or the box it is typed
    /// in.
    fn name(&self, kind: PackKind, row: &PackRow, locked: bool, cx: &mut Context<Self>) -> AnyElement {
        let prefix = Self::prefix(kind);
        let key = key_of(kind, row);
        if let Some(rename) = self.rename.as_ref().filter(|rename| rename.id == row.id) {
            let id = SharedString::from(format!("{prefix}-rename-input-{key}"));
            return div()
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        window.prevent_default();
                        this.rename = None;
                        cx.notify();
                    }
                }))
                .child(NameInput::new(id, &rename.input, cx.t("common.labelPlaceholder")))
                .into_any_element();
        }
        let name = name_of(kind, row, cx);
        let can_rename = !locked
            && match kind {
                PackKind::Language => !row.builtin,
                PackKind::Theme => true,
                // Labels from the Hub are their author's to name.
                PackKind::KeyLabels => !row.builtin && self.model.read(cx).is_own(row, cx),
            };
        let text = div()
            .id(SharedString::from(format!("{prefix}-name-{key}")))
            .aria_label(name.clone())
            .w_full()
            .truncate()
            .text_color(cx.palette().content)
            .child(name);
        if can_rename {
            let renamed = row.clone();
            text.role(Role::Button)
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| this.start_rename(&renamed, window, cx)))
                .test_support()
                .into_any_element()
        } else {
            text.role(Role::Label).test_support().into_any_element()
        }
    }

    /// Export and Delete, or the delete to confirm.
    fn actions(&self, kind: PackKind, row: &PackRow, busy: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let prefix = Self::prefix(kind);
        let key = key_of(kind, row).to_owned();
        let part = |part: &str| SharedString::from(format!("{prefix}-{part}-{key}"));
        if kind == PackKind::KeyLabels && row.builtin {
            return Vec::new();
        }
        let delete_label = if kind == PackKind::Theme { "common.delete" } else { "keyLabels.actionDelete" };
        if self.confirm.as_deref() == Some(row.id.as_str()) {
            let id = row.id.clone();
            return vec![
                Button::new(part("confirm-delete"), cx.t("common.confirmDelete"))
                    .variant(ButtonVariant::LinkDanger)
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.confirm = None;
                        this.model.update(cx, |model, cx| model.delete(&id, cx));
                        cx.notify();
                    }))
                    .into_any_element(),
                Button::new(part("cancel-delete"), cx.t("common.cancel"))
                    .variant(ButtonVariant::LinkMuted)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirm = None;
                        cx.notify();
                    }))
                    .into_any_element(),
            ];
        }
        let id = row.id.clone();
        let export = Button::new(part("export"), cx.t("keyLabels.actionExport"))
            .variant(ButtonVariant::LinkMuted)
            .disabled(busy)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.model.update(cx, |model, cx| model.export(&id, cx));
            }));
        if row.builtin {
            // The room of Delete, so the right edges line up.
            let room = div()
                .invisible()
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .font_weight(FontWeight::MEDIUM)
                .child(cx.t(delete_label));
            return vec![export.into_any_element(), room.into_any_element()];
        }
        let asked = row.id.clone();
        let delete = Button::new(part("delete"), cx.t(delete_label))
            .variant(ButtonVariant::LinkDanger)
            .disabled(busy)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.confirm = Some(asked.clone());
                cx.notify();
            }));
        vec![export.into_any_element(), delete.into_any_element()]
    }

    fn badge(&self, kind: PackKind, row: &PackRow, cx: &mut Context<Self>) -> Option<AnyElement> {
        let badge = self.model.read(cx).badge(&row.id)?.clone();
        let palette = cx.palette();
        let (text, color) = match &badge {
            Badge::Done(key) => (cx.t(key), palette.accent),
            Badge::Error(error) => (message(error, cx), palette.danger),
        };
        let id = SharedString::from(format!("{}-result-{}", Self::prefix(kind), key_of(kind, row)));
        Some(
            div()
                .id(id)
                .role(Role::Status)
                .aria_label(text.clone())
                .test_support()
                .min_w_0()
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .font_weight(FontWeight::MEDIUM)
                .text_color(color)
                .child(text)
                .into_any_element(),
        )
    }

    /// The version of a pack, or the way to the keys a language is missing.
    fn version(&self, kind: PackKind, row: &PackRow, busy: bool, cx: &mut Context<Self>) -> AnyElement {
        let key = key_of(kind, row);
        if kind == PackKind::Language && !row.complete {
            let id = row.id.clone();
            return Button::new(
                SharedString::from(format!("language-packs-not-set-keys-{key}")),
                cx.t("i18n.notSetKeys"),
            )
            .variant(ButtonVariant::LinkAccent)
            .disabled(busy)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.model.update(cx, |model, cx| model.missing_keys(&id, cx));
            }))
            .into_any_element();
        }
        let version: SharedString =
            if row.version.is_empty() { SharedString::default() } else { format!("v{}", row.version).into() };
        let id = SharedString::from(format!("{}-version-{key}", Self::prefix(kind)));
        column(id, version, cx).test_support().into_any_element()
    }

    pub(super) fn row(&self, row: &PackRow, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let model = self.model.read(cx);
        let kind = model.kind();
        let importing = model.importing();
        // Nor is a list that cannot be used put in an order.
        let fixed = importing || model.unusable().is_some();
        let busy = importing || model.pending() == Some(row.id.as_str());
        let prefix = Self::prefix(kind);
        let key = key_of(kind, row).to_owned();
        let part = |part: &str| SharedString::from(format!("{prefix}-{part}-{key}"));

        let grip = div()
            .id(part("grip"))
            .test_support()
            .flex()
            .flex_shrink_0()
            .w(space(7.))
            .items_center()
            .justify_center()
            .cursor_grab()
            .child(Icon::new(IconName::GripVertical).size(ICON_SM).color(palette.content_muted));
        let name = div()
            .flex_1()
            .min_w_0()
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .font_weight(FontWeight::MEDIUM)
            .child(self.name(kind, row, importing, cx));
        let author = div()
            .w(space(32.))
            .flex_shrink_0()
            .truncate()
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .text_color(palette.content_secondary)
            .child(SharedString::from(row.author.clone()));
        // A post the Hub no longer has says so in place of its time.
        let removed = self.model.read(cx).hub_time(row, cx) == Some(None);
        let updated_text = if removed { cx.t("keyLabels.hubRemoved") } else { row.updated.clone().into() };
        let updated = column(part("timestamp"), updated_text, cx)
            .when(removed, |this| this.text_color(palette.danger))
            .test_support();
        let actions = self.actions(kind, row, busy, cx);
        let badge = self.badge(kind, row, cx);
        let hub = self.hub_actions(row, busy, cx);
        let first = div().flex().items_center().gap(space(3.)).children(self.choose(kind, row, busy, cx));

        let content = div().flex().flex_col().flex_1().min_w_0();
        let content = if kind == PackKind::KeyLabels {
            let (tag, color) = if row.writable {
                ("keyLabels.typeKeymapWrite", palette.accent)
            } else {
                ("keyLabels.typeViewOnly", palette.content_secondary)
            };
            let tag_text = cx.t(tag);
            let tag = div()
                .id(part("type"))
                .role(Role::Label)
                .aria_label(tag_text.clone())
                .test_support()
                .flex_shrink_0()
                .whitespace_nowrap()
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .when(row.writable, |this| this.font_weight(FontWeight::MEDIUM))
                .text_color(color)
                .child(tag_text);
            content
                .px(space(3.))
                .py(space(2.))
                .child(
                    first.child(name).child(author).child(div().w(space(32.)).flex().child(updated)).child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .min_w(space(24.))
                            .justify_end()
                            .gap(space(2.))
                            .children(actions),
                    ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(space(3.))
                        .mt(space(2.))
                        .h(space(4.5))
                        .child(tag)
                        .child(div().flex_1().min_w_0().children(badge))
                        .children(hub),
                )
        } else {
            let version = self.version(kind, row, busy, cx);
            content
                .child(
                    first
                        .px(space(3.))
                        .py(space(2.))
                        .child(name)
                        .child(author)
                        .child(updated)
                        .child(div().flex_shrink_0().child(version))
                        .child(div().flex().flex_shrink_0().items_center().gap(space(2.)).children(actions)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(space(3.))
                        .px(space(3.))
                        .pb(space(2.))
                        .child(div().flex_1().min_w_0().children(badge))
                        .children(hub),
                )
        };

        let chosen = match kind {
            PackKind::Language if row.builtin => in_use("language", BUILTIN_LANGUAGE, cx) == BUILTIN_LANGUAGE,
            PackKind::Language => in_use("language", BUILTIN_LANGUAGE, cx) == format!("pack:{}", row.id),
            PackKind::Theme => in_use("theme", "system", cx) == format!("pack:{}", row.id),
            PackKind::KeyLabels => false,
        };
        let border = if chosen { palette.accent } else { palette.edge };
        let dragged = Dragged { id: row.id.clone(), name: name_of(kind, row, cx) };
        let over = row.id.clone();
        let renaming = self.rename.as_ref().is_some_and(|rename| rename.id == row.id);
        div()
            .id(ElementId::Name(part("row")))
            .test_support()
            .flex()
            .flex_shrink_0()
            .rounded(RADIUS)
            .border(rem(1.))
            .border_color(border)
            .bg(palette.surface)
            .when(!fixed && !renaming, |this| {
                this.on_drag(dragged, |dragged, _, _, cx| {
                    let dragged = dragged.clone();
                    cx.new(|_| dragged)
                })
            })
            .on_drag_move::<Dragged>(cx.listener(
                move |this, event: &gpui_kit::DragMoveEvent<Dragged>, _, cx| {
                    if event.bounds.contains(&event.event.position) {
                        let id = event.drag(cx).id.clone();
                        this.drag_over(&id, &over, cx);
                    }
                },
            ))
            .child(grip)
            .child(content)
            .into_any_element()
    }
}
