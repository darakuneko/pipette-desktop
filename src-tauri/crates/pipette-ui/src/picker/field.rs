// SPDX-License-Identifier: GPL-2.0-or-later
//! A keycode shown as one key, the editors' way of holding a keycode
//! (src/renderer/components/editors/KeycodeField.tsx): a click selects it, a
//! click on a part of a masked key selects that part, a double click asks for
//! the popover.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::base::ElementExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    Bounds, Context, ElementId, Entity, EventEmitter, IntoElement, Pixels, Render, Role, SharedString,
    Subscription, Task, TestSupportExt as _, Window, div,
};
use pipette_keycodes::KeycodeTable;
use pipette_layout::geometry::{KEY_FACE_INSET, KEY_SPACING, KEY_UNIT};
use pipette_layout::{KleKey, MatrixPos};

use super::labels::tooltip_text;
use super::masked::MaskPart;
use crate::assets::IconName;
use crate::components::{Icon, Tooltip, child_id};
use crate::i18n::{self, Translate as _};
use crate::keyboard::{
    KeyLegend, KeyMarks, KeyboardEvent, KeyboardOptions, KeyboardProps, KeyboardView, Part, Slot, keyboard,
};
use crate::metrics::{ICON_SM, RADIUS, rem, space};
use crate::theme::ActivePalette as _;

/// A click waits this long for a second one before it selects.
const DOUBLE_CLICK_DELAY: Duration = Duration::from_millis(250);

/// The side of the field in design pixels: the face of a 1u key.
pub const FIELD_SIZE: f64 = 48.;

const SLOT: Slot = Slot::Key(MatrixPos { row: 0, col: 0 });

#[derive(Clone)]
pub struct FieldProps {
    pub table: Arc<KeycodeTable>,
    pub value: i64,
    /// What the field holds, for screen readers.
    pub label: SharedString,
    pub selected: bool,
    /// The selection is on the inner part of a masked key.
    pub selected_mask_part: bool,
    /// A part of a masked key can be selected on its own.
    pub mask_parts: bool,
    /// A double click is told from a click, which then waits for it.
    pub double_click: bool,
    /// Shows a delete button while the pointer is on the field.
    pub delete: bool,
    pub tooltip: bool,
    pub disabled: bool,
}

impl FieldProps {
    pub fn new(table: Arc<KeycodeTable>, value: i64, label: impl Into<SharedString>) -> Self {
        Self {
            table,
            value,
            label: label.into(),
            selected: false,
            selected_mask_part: false,
            mask_parts: false,
            double_click: false,
            delete: false,
            tooltip: true,
            disabled: false,
        }
    }

    fn masked(&self) -> bool {
        self.mask_parts && self.table.is_mask(&self.table.serialize(self.value))
    }

    fn keyboard(&self) -> KeyboardProps {
        let name = self.table.serialize(self.value);
        let legend = KeyLegend::key(&self.table, &name, None, None);
        let key = KleKey::default();
        KeyboardProps {
            keys: Arc::from(vec![key]),
            legends: Arc::new([(SLOT, legend)].into_iter().collect()),
            scale: 1.,
            marks: KeyMarks {
                selected: self.selected.then_some(SLOT),
                selected_mask_part: self.selected_mask_part,
                ..KeyMarks::default()
            },
            wires: None,
            options: KeyboardOptions {
                read_only: self.disabled,
                selected_fill: false,
                hover_mask_parts: self.masked(),
                label: self.label.clone(),
                ..KeyboardOptions::default()
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FieldEvent {
    Select,
    MaskPart(MaskPart),
    /// `bounds` are the field's or the key's in the window.
    DoubleClick {
        bounds: Bounds<Pixels>,
    },
    Delete,
}

pub struct KeycodeField {
    id: ElementId,
    props: FieldProps,
    key: Entity<KeyboardView>,
    click: Option<Task<()>>,
    area: Bounds<Pixels>,
    _events: Subscription,
}

impl EventEmitter<FieldEvent> for KeycodeField {}

impl KeycodeField {
    pub fn new(
        id: impl Into<ElementId>,
        props: FieldProps,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let id = id.into();
        let drawn = props.keyboard();
        let key_id = child_id(&id, "key");
        let key = cx.new(|cx| KeyboardView::new(key_id, drawn, window, cx));
        let events = cx.subscribe(&key, |this, _, event, cx| this.on_key(event, cx));
        Self { id, props, key, click: None, area: Bounds::default(), _events: events }
    }

    pub fn props(&self) -> &FieldProps {
        &self.props
    }

    /// The key's view, to find its parts in tests.
    pub fn key(&self) -> &Entity<KeyboardView> {
        &self.key
    }

    pub fn set_props(&mut self, props: FieldProps, window: &mut Window, cx: &mut Context<Self>) {
        let drawn = props.keyboard();
        self.key.update(cx, |key, cx| key.set_props(drawn, window, cx));
        // A click still waiting for a second one goes with what it was made on.
        if !props.double_click || (self.props.selected && !props.selected) {
            self.click = None;
        }
        self.props = props;
        cx.notify();
    }

    fn select(&mut self, cx: &mut Context<Self>) {
        if !self.props.double_click {
            cx.emit(FieldEvent::Select);
            return;
        }
        self.click = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DOUBLE_CLICK_DELAY).await;
            this.update(cx, |this, cx| {
                this.click = None;
                cx.emit(FieldEvent::Select);
            })
            .ok();
        }));
    }

    fn on_key(&mut self, event: &KeyboardEvent, cx: &mut Context<Self>) {
        if self.props.disabled {
            return;
        }
        match event {
            KeyboardEvent::Click { part, .. } if self.props.masked() => {
                let part = if *part == Part::Inner { MaskPart::Inner } else { MaskPart::Outer };
                cx.emit(FieldEvent::MaskPart(part));
            }
            // A press on the ring around the key selects too.
            KeyboardEvent::Click { .. } | KeyboardEvent::BackgroundClick { .. } => self.select(cx),
            KeyboardEvent::DoubleClick { bounds, .. } if self.props.double_click => {
                self.click = None;
                let bounds = if self.props.masked() { *bounds } else { self.area };
                cx.emit(FieldEvent::DoubleClick { bounds });
            }
            _ => {}
        }
    }
}

impl Render for KeycodeField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let props = &self.props;
        // The drawing starts at the board's padding; the field shows the face.
        let (origin_x, origin_y) = {
            let bounds = self.key.read(cx).scene().bounds;
            (bounds.origin_x, bounds.origin_y)
        };
        let face = KEY_UNIT - KEY_SPACING - 2. * KEY_FACE_INSET;
        // The face is centred in the whole pixels of the field.
        let trim = (face - FIELD_SIZE) / 2.;
        let left = origin_x - KEY_FACE_INSET - trim;
        let top = origin_y - KEY_FACE_INSET - trim;
        let group: SharedString = format!("field-{}", self.id).into();
        let ring = if props.selected { palette.accent } else { palette.picker_item_border };
        let hover_ring = palette.accent;
        let this = cx.entity().downgrade();

        let button = div()
            .id(child_id(&self.id, "button"))
            .role(Role::Group)
            .aria_label(props.label.clone())
            .group(group.clone())
            .relative()
            .flex_none()
            .size(rem(FIELD_SIZE as f32))
            .when(props.disabled, |this| this.cursor_not_allowed())
            .child(
                div().absolute().top_0().left_0().size_full().overflow_hidden().child(
                    div()
                        .absolute()
                        .left(rem(left as f32))
                        .top(rem(top as f32))
                        .child(keyboard(&self.key, window, cx)),
                ),
            )
            .child(
                // A ring just outside, which takes no room.
                div()
                    .absolute()
                    .top(rem(-1.))
                    .right(rem(-1.))
                    .bottom(rem(-1.))
                    .left(rem(-1.))
                    .rounded(RADIUS)
                    .border(rem(1.))
                    .border_color(ring)
                    .when(!props.disabled && !props.selected, |this| {
                        this.group_hover(group.clone(), move |style| style.border_color(hover_ring))
                    }),
            )
            .on_prepaint(move |bounds, _, cx| {
                this.update(cx, |this, _| this.area = bounds).ok();
            });

        let tooltip = props.tooltip.then(|| {
            let catalog = i18n::catalog(cx);
            let name = props.table.serialize(props.value);
            props.table.keycode_tooltip_with(&name, |keycode| tooltip_text(catalog, keycode))
        });
        let tooltip = tooltip.flatten();
        let trigger =
            Tooltip::new(child_id(&self.id, "tooltip"), tooltip.clone().unwrap_or_default(), button)
                .disabled(tooltip.is_none());

        let delete = props.delete.then(|| {
            let label = cx.t("editor.macro.deleteKeycode");
            div()
                .id(child_id(&self.id, "delete"))
                .test_support()
                .role(Role::Button)
                .aria_label(label)
                .tab_index(0)
                .cursor_pointer()
                .absolute()
                .top(rem(-8.))
                .right(rem(-8.))
                .flex()
                .size(space(5.))
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(palette.danger)
                .opacity(0.)
                .group_hover(group.clone(), |style| style.opacity(1.))
                .focus(|style| style.opacity(1.))
                .child(Icon::new(IconName::X).size(ICON_SM).color(palette.content_inverse))
                .on_click(cx.listener(|_, _, _, cx| {
                    cx.stop_propagation();
                    cx.emit(FieldEvent::Delete);
                }))
        });

        div()
            .id(self.id.clone())
            .test_support()
            .group(group)
            .relative()
            .flex_none()
            .child(trigger)
            .children(delete)
    }
}
