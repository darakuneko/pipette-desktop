// SPDX-License-Identifier: GPL-2.0-or-later
//! What is around the keymap's card: the toolbar beside it, the Menu button
//! with its panel, and the ring shown when the layer changes.

use std::time::Duration;

use gpui_kit::base::ElementExt as _;
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, Context, IntoElement, ParentElement as _, Styled as _, Window,
    div, px,
};
use pipette_session::Snapshot;

use super::toolbar::{COLUMN_WIDTH, ToolButton};
use super::{KeymapPane, PANEL_WIDTH};
use crate::assets::IconName;
use crate::components::{Popover, PopoverAlign, PopoverSide, RemStyled as _, Side};
use crate::i18n::Translate as _;
use crate::keyboard::{FLASH_DURATION, flash_opacity};
use crate::metrics::{RADIUS_XL, rem, space};
use crate::state::{MAX_SCALE, MIN_SCALE, app_state};
use crate::theme::ActivePalette as _;

impl KeymapPane {
    pub(super) fn toolbar(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let editor = app_state(cx).editor.clone();
        let scale = editor.read(cx).keymap_scale(cx);
        let history = |id: &'static str, icon: IconName, key: &str, disabled: bool, cx: &gpui_kit::App| {
            ToolButton { id, icon, label: cx.t(key), active: false, disabled, side: Side::Right }
        };
        let undo = history(
            "undo-button",
            IconName::Undo2,
            "editor.keymap.undo",
            snapshot.history.undo.is_none(),
            cx,
        )
        .render({
            let editor = editor.clone();
            move |_, _, cx| editor.update(cx, |editor, cx| editor.undo(None, cx))
        });
        let redo = history(
            "redo-button",
            IconName::Redo2,
            "editor.keymap.redo",
            snapshot.history.redo.is_none(),
            cx,
        )
        .render({
            let editor = editor.clone();
            move |_, _, cx| editor.update(cx, |editor, cx| editor.redo(cx))
        });
        let zoom =
            |id: &'static str, icon: IconName, key: &str, by: f64, disabled: bool, cx: &gpui_kit::App| {
                let editor = editor.clone();
                history(id, icon, key, disabled, cx).render(move |_, _, cx| {
                    editor.update(cx, |editor, cx| {
                        let scale = editor.keymap_scale(cx);
                        editor.set_keymap_scale(scale + by, cx);
                    });
                })
            };
        let zoom_in =
            zoom("zoom-in-button", IconName::ZoomIn, "editor.keymap.zoomIn", 0.1, scale >= MAX_SCALE, cx);
        let zoom_out =
            zoom("zoom-out-button", IconName::ZoomOut, "editor.keymap.zoomOut", -0.1, scale <= MIN_SCALE, cx);
        let display = self.scale.clone();
        div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .self_stretch()
            .gap(space(3.))
            .w(rem(COLUMN_WIDTH))
            .child(undo)
            .child(redo)
            .child(div().flex_1())
            .child(zoom_in)
            .child(display)
            .child(zoom_out)
            .child(div().flex_1())
    }

    pub(super) fn menu_column(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let entity = cx.entity();
        let button = ToolButton {
            id: "menu-button",
            icon: IconName::SlidersHorizontal,
            label: cx.t("editorSettings.title"),
            active: self.menu_open,
            disabled: false,
            side: Side::Left,
        }
        .render(cx.listener(|this, _, _, cx| {
            // A click in the keymap's row deselects; opening the menu keeps
            // the selection.
            cx.stop_propagation();
            this.menu_open = !this.menu_open;
            cx.notify();
        }));
        div().flex_shrink_0().flex().flex_col().items_center().w(rem(COLUMN_WIDTH)).child(
            div().child(button).on_prepaint(move |bounds, _, cx| {
                entity.update(cx, |this, cx| {
                    if this.menu_button != bounds {
                        this.menu_button = bounds;
                        cx.notify();
                    }
                });
            }),
        )
    }

    pub(super) fn menu_popover(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.menu_open {
            return None;
        }
        let palette = cx.palette();
        let rem_size = window.rem_size();
        // Below its button, with its right and bottom edges on the palette's:
        // inside the editor's padding and above the status bar.
        let below = self.menu_button.bottom() + px(4.);
        let viewport = window.viewport_size();
        let height = (viewport.height - below - rem(52.).to_pixels(rem_size)).max(px(200.));
        let mut anchor = self.menu_button;
        anchor.size.width = viewport.width - space(4.).to_pixels(rem_size) - anchor.origin.x;
        let close = cx.listener(|this, _: &(), _, cx| {
            this.menu_open = false;
            cx.notify();
        });
        let popover = Popover::new("overlay-panel", cx.t("editorSettings.title"), anchor)
            .side(PopoverSide::Below)
            .align(PopoverAlign::End)
            .on_close(move |window, cx| close(&(), window, cx))
            .w(rem(PANEL_WIDTH))
            .h(height)
            .overflow_hidden()
            .bg(palette.surface_alt)
            .child(self.menu.clone());
        Some(popover.into_any_element())
    }

    /// The accent ring shown once when the layer on screen changes.
    pub(super) fn layer_ring(&self, cx: &gpui_kit::App) -> Option<AnyElement> {
        if self.layer_changes == 0 {
            return None;
        }
        let palette = cx.palette();
        let ring = div()
            .absolute()
            .top(rem(-2.))
            .right(rem(-2.))
            .bottom(rem(-2.))
            .left(rem(-2.))
            .rounded(RADIUS_XL)
            .border_rem(2.)
            .border_color(palette.accent)
            .with_animation(
                ("layer-flash", self.layer_changes),
                Animation::new(FLASH_DURATION),
                |ring, delta| {
                    let elapsed = Duration::from_secs_f32(FLASH_DURATION.as_secs_f32() * delta);
                    ring.opacity(flash_opacity(elapsed).unwrap_or(0.))
                },
            );
        Some(ring.into_any_element())
    }
}
