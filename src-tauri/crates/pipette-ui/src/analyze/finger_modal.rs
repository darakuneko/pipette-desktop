// SPDX-License-Identifier: GPL-2.0-or-later
//! The finger assignment dialog (FingerAssignmentModal.tsx): the keyboard
//! with each key's finger, and a popover over a clicked key to set another.
//! Nothing is written until Save.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::base::Button as BaseButton;
use gpui_kit::{
    AnyElement, AppContext as _, Bounds, Context, Entity, EventEmitter, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, TestSupportExt as _, Window, div, prelude::*,
};
use pipette_analyze::color::{Color, Theme, finger_color};
use pipette_analyze::ergonomics::finger_assignment_keys;
use pipette_analyze::filters::FingerAssignments;
use pipette_i18n::Catalog;
use pipette_layout::ergonomics::{FINGER_LIST, FingerType, HandType};
use pipette_layout::{KleKey, MatrixPos, pos_key};

use super::chart::resolve;
use crate::components::{Button, ButtonVariant, Modal, ModalHeader, Popover, RemStyled as _};
use crate::i18n::Translate as _;
use crate::keyboard::{
    Fill, KeyLegend, KeyMarks, KeyboardEvent, KeyboardOptions, KeyboardProps, KeyboardView, Slot, keyboard,
};
use crate::metrics::{LINE_SM, LINE_XS, MODAL_XL, TEXT_2XS, TEXT_SM, TEXT_XS, rem, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// The width of the popover over a key.
const POPOVER_WIDTH: f32 = 180.;

pub enum FingerEvent {
    Save(FingerAssignments),
    Close,
}

pub struct FingerModal {
    catalog: Catalog,
    theme: Theme,
    keys: Arc<[KleKey]>,
    draft: FingerAssignments,
    board: Option<(Entity<KeyboardView>, Subscription)>,
    /// The key whose finger is being picked.
    picking: Option<(MatrixPos, Bounds<Pixels>)>,
}

impl EventEmitter<FingerEvent> for FingerModal {}

fn position(pos: MatrixPos) -> String {
    pos_key(f64::from(pos.row), f64::from(pos.col))
}

impl FingerModal {
    /// `keys` are those of the keymap in use; none shows that there is no
    /// keymap.
    pub fn new(
        catalog: Catalog,
        theme: Theme,
        keys: Arc<[KleKey]>,
        assignments: FingerAssignments,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self { catalog, theme, keys, draft: assignments, board: None, picking: None };
        if !this.keys.is_empty() {
            let props = this.props(cx);
            let board = cx.new(|cx| KeyboardView::new("analyze-finger-board", props, window, cx));
            let events = cx.subscribe(&board, |this, _, event: &KeyboardEvent, cx| {
                if let KeyboardEvent::Click { slot: Slot::Key(pos), bounds, .. } = *event {
                    this.picking = Some((pos, bounds));
                    cx.notify();
                }
            });
            this.board = Some((board, events));
        }
        this
    }

    /// The keyboard with the draft's fingers on it.
    fn props(&self, cx: &Context<Self>) -> KeyboardProps {
        let fingers = finger_assignment_keys(&self.catalog, self.theme, &self.keys, &self.draft);
        let mut legends = HashMap::new();
        let mut fills = HashMap::new();
        for key in self.keys.iter() {
            let Some(Slot::Key(pos)) = Slot::of(key) else { continue };
            let Some(finger) = fingers.get(&position(pos)) else { continue };
            legends.insert(Slot::Key(pos), KeyLegend::plain(finger.label.clone()));
            let color = finger.color;
            let color = crate::keyboard::Hsl { hue: color.h, saturation: color.s, lightness: color.l };
            fills.insert(Slot::Key(pos), Fill::Hsl(color));
        }
        KeyboardProps {
            keys: Arc::clone(&self.keys),
            legends: Arc::new(legends),
            marks: KeyMarks { fills: Arc::new(fills), ..KeyMarks::default() },
            options: KeyboardOptions {
                label: cx.t("analyze.fingerAssignment.title"),
                ..KeyboardOptions::default()
            },
            ..KeyboardProps::default()
        }
    }

    fn redraw(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let props = self.props(cx);
        if let Some((board, _)) = &self.board {
            board.update(cx, |board, cx| board.set_props(props, window, cx));
        }
        cx.notify();
    }

    /// Sets the picked key's finger, or with `None` puts it back to what its
    /// place suggests, and closes the popover.
    fn pick(&mut self, finger: Option<FingerType>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((pos, _)) = self.picking.take() else { return };
        match finger {
            Some(finger) => drop(self.draft.insert(position(pos), finger)),
            None => drop(self.draft.shift_remove(&position(pos))),
        }
        self.redraw(window, cx);
    }

    fn popover(&self, pos: MatrixPos, anchor: Bounds<Pixels>, cx: &mut Context<Self>) -> AnyElement {
        let palette = cx.palette();
        let assigned = self.draft.contains_key(&position(pos));
        let current =
            self.keys.iter().find(|key| matches!(Slot::of(key), Some(Slot::Key(p)) if p == pos)).and_then(
                |key| {
                    self.draft.get(&position(pos)).copied().or_else(|| {
                        let context = pipette_layout::ergonomics::build_ergonomics_context(&self.keys)?;
                        pipette_layout::ergonomics::estimate_ergonomics_with_context(key, &context).finger
                    })
                },
            );
        let heading = |key: &str, cx: &Context<Self>| {
            div()
                .px(space(3.))
                .pt(space(2.))
                .pb(space(1.))
                .text_size(TEXT_2XS)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.palette().content_muted)
                .child(SharedString::from(cx.t(key).to_uppercase()))
        };
        let option = |finger: FingerType, cx: &mut Context<Self>| {
            let chosen = Some(finger) == current;
            let id = SharedString::from(format!("finger-select-{}", finger.as_str()));
            let name = cx.t(&format!("analyze.ergonomics.finger.{}", finger.as_str()));
            let dot = div()
                .size(rem(12.))
                .rounded_full()
                .border_rem(1.)
                .border_color(palette.edge)
                .bg(resolve(Color::Hsl(finger_color(finger, self.theme)), cx));
            BaseButton::new(id)
                .accessibility_label(name.clone())
                .aria_selected(chosen)
                .flex()
                .w_full()
                .items_center()
                .justify_between()
                .px(space(3.))
                .py(space(1.))
                .cursor_pointer()
                .map(|this| {
                    if chosen {
                        this.bg(with_alpha(palette.accent, 0.15))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.content)
                    } else {
                        this.text_color(palette.content_secondary)
                            .hover(|style| style.bg(palette.surface_dim))
                    }
                })
                .child(div().flex().items_center().gap(space(2.)).child(dot).child(name))
                .children(chosen.then_some("✓"))
                .on_click(cx.listener(move |this, _, window, cx| this.pick(Some(finger), window, cx)))
                .into_any_element()
        };
        let [left, right] = [HandType::Left, HandType::Right].map(|hand| {
            FINGER_LIST
                .iter()
                .filter(|f| f.hand() == hand)
                .map(|&finger| option(finger, cx))
                .collect::<Vec<_>>()
        });
        let reset = Button::new("finger-select-reset", cx.t("analyze.fingerAssignment.reset"))
            .variant(ButtonVariant::RowPlain)
            .disabled(!assigned)
            .on_click(cx.listener(|this, _, window, cx| this.pick(None, window, cx)));
        let view = cx.entity();
        Popover::new("finger-select-popover", cx.t("analyze.fingerAssignment.popoverLabel"), anchor)
            .on_close(move |_, cx| {
                view.update(cx, |this, cx| {
                    this.picking = None;
                    cx.notify();
                });
            })
            .w(rem(POPOVER_WIDTH))
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .child(heading("analyze.fingerAssignment.leftHand", cx))
            .children(left)
            .child(heading("analyze.fingerAssignment.rightHand", cx))
            .children(right)
            .child(div().border_top_rem(1.).border_color(palette.edge).child(reset))
            .into_any_element()
    }
}

impl Render for FingerModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let view = cx.entity();
        let close = move |_: &mut Window, cx: &mut gpui_kit::App| {
            view.update(cx, |_, cx| cx.emit(FingerEvent::Close));
        };
        let title = cx.t("analyze.fingerAssignment.title");
        let board = match &self.board {
            Some((board, _)) => div().flex().justify_center().child(keyboard(board, window, cx)),
            None => {
                let text = cx.t("analyze.fingerAssignment.noSnapshot");
                div().child(
                    div()
                        .py(space(4.))
                        .text_center()
                        .text_size(TEXT_SM)
                        .line_height(LINE_SM)
                        .text_color(palette.content_muted)
                        .child(text.clone())
                        .id("finger-assignment-empty")
                        .role(Role::Status)
                        .aria_label(text)
                        .test_support(),
                )
            }
        };
        let body = div()
            .id("finger-assignment-body")
            .px(space(5.))
            .py(space(4.))
            .overflow_scroll()
            .child(
                div()
                    .mb(space(3.))
                    .text_size(TEXT_XS)
                    .line_height(LINE_XS)
                    .text_color(palette.content_muted)
                    .child(cx.t("analyze.fingerAssignment.subtitle")),
            )
            .child(board);
        let reset_all = Button::new("finger-assignment-reset-all", cx.t("analyze.fingerAssignment.resetAll"))
            .variant(ButtonVariant::Secondary)
            .disabled(self.draft.is_empty())
            .on_click(cx.listener(|this, _, window, cx| {
                this.draft.clear();
                this.picking = None;
                this.redraw(window, cx);
            }));
        let save = Button::new("finger-assignment-save", cx.t("analyze.fingerAssignment.save"))
            .variant(ButtonVariant::Primary)
            .on_click(cx.listener(|this, _, _, cx| cx.emit(FingerEvent::Save(this.draft.clone()))));
        let footer = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(space(2.))
            .border_top_rem(1.)
            .border_color(palette.edge)
            .px(space(5.))
            .py(space(3.))
            .child(reset_all)
            .child(save);
        let popover = self.picking.map(|(pos, anchor)| self.popover(pos, anchor, cx));
        Modal::new("finger-assignment-modal", title.clone())
            .width(MODAL_XL)
            .on_close(close.clone())
            .child(ModalHeader::new(title, "finger-assignment-close", close))
            .child(body)
            .child(footer)
            .children(popover)
    }
}
