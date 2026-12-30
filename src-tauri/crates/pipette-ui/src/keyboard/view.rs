// SPDX-License-Identifier: GPL-2.0-or-later
//! The keyboard widget: the view that holds the drawing caches and the
//! pointer's state. What it shows comes from its owner, and what the user does
//! goes back as [`KeyboardEvent`]s.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AccessibleAction, AnyElement, AnyView, App, Bounds, Context, ElementId, Entity, EventEmitter,
    FocusHandle, Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point, Render,
    Role, SharedString, Size, StatefulInteractiveElement as _, StyleRefinement, Styled as _, Subscription,
    Task, TestSupportExt as _, Window, div, px, size,
};

use super::cache::Cache;
use super::canvas::Canvas;
use super::data::{ClickModifiers, KeyboardEvent, KeyboardProps, Slot};
use super::draw::Frame;
use super::fill::Part;
use super::flash::FLASH_HOLD;
use super::pointer::PointerState;
use super::scene::Scene;
use crate::metrics::REM_PX;

/// How often the widget did the work its caches save.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RenderStats {
    /// Geometry built from the keys and legends.
    pub scene_builds: u64,
    /// Legends shaped.
    pub legend_builds: u64,
    /// Paths of turned and stepped keys built.
    pub path_builds: u64,
    /// Frames the keyboard was painted in.
    pub paints: u64,
}

pub struct KeyboardView {
    id: ElementId,
    pub(super) props: KeyboardProps,
    pub(super) scene: Rc<Scene>,
    revision: u64,
    pub(super) cache: Cache,
    pub(super) focus: FocusHandle,
    /// Where the keyboard was last drawn, and at which zoom.
    pub(super) area: Bounds<Pixels>,
    pub(super) zoom: f32,
    pub(super) pointer: PointerState,
    /// The key the keyboard cursor is on.
    pub(super) cursor: Option<Slot>,
    flash_timer: Option<Task<()>>,
    scene_builds: u64,
    pub(super) paints: u64,
    _activation: Subscription,
}

impl EventEmitter<KeyboardEvent> for KeyboardView {}

impl Focusable for KeyboardView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Whether the shared values are the same one or hold the same.
fn same<T: PartialEq + ?Sized>(a: &Arc<T>, b: &Arc<T>) -> bool {
    Arc::ptr_eq(a, b) || a == b
}

fn same_geometry(a: &KeyboardProps, b: &KeyboardProps) -> bool {
    a.scale == b.scale
        && same(&a.keys, &b.keys)
        && same(&a.legends, &b.legends)
        && match (&a.wires, &b.wires) {
            (None, None) => true,
            (Some(a), Some(b)) => same(a, b),
            _ => false,
        }
}

fn build_scene(props: &KeyboardProps) -> Rc<Scene> {
    Rc::new(Scene::build(props.keys.clone(), &props.legends, props.scale, props.wires.as_deref()))
}

impl KeyboardView {
    /// `id` names the widget's element.
    pub fn new(
        id: impl Into<ElementId>,
        props: KeyboardProps,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle().tab_stop(!props.options.read_only);
        // A drag does not survive the window losing focus.
        let activation = cx.observe_window_activation(window, |view, window, cx| {
            if !window.is_window_active() {
                view.cancel_pointer(window, cx);
            }
        });
        let mut view = Self {
            id: id.into(),
            scene: build_scene(&props),
            props,
            revision: 0,
            cache: Cache::default(),
            focus,
            area: Bounds::default(),
            zoom: 1.,
            pointer: PointerState::default(),
            cursor: None,
            flash_timer: None,
            scene_builds: 1,
            paints: 0,
            _activation: activation,
        };
        view.schedule_flash(cx);
        view
    }

    /// Takes what to draw from now on. The owner redraws too when the size of
    /// the keyboard changes.
    pub fn set_props(&mut self, props: KeyboardProps, window: &mut Window, cx: &mut Context<Self>) {
        let geometry = !same_geometry(&self.props, &props);
        // Legends and wires change under a press or a drag; keys that move do
        // not stay the ones it started on.
        let moved = self.props.scale != props.scale || !same(&self.props.keys, &props.keys);
        let flashed = self.props.marks.flash.as_ref().map(|flash| flash.started_at)
            != props.marks.flash.as_ref().map(|flash| flash.started_at);
        if self.props.options.read_only != props.options.read_only {
            self.focus = self.focus.clone().tab_stop(!props.options.read_only);
        }
        let old = std::mem::replace(&mut self.props, props);
        if !self.props.options.drag_swap || self.props.options.read_only {
            self.cancel_drag(window, cx);
        }
        if moved {
            self.cancel_pointer(window, cx);
        }
        if geometry {
            let bounds = self.scene.bounds;
            self.scene = build_scene(&self.props);
            self.scene_builds += 1;
            self.revision += 1;
            if self.scene.bounds != bounds {
                // The owner lays the widget out by its size.
                cx.refresh_windows();
            }
        }
        if old.options.read_only != self.props.options.read_only {
            self.forget_hover(cx);
        }
        if flashed {
            self.schedule_flash(cx);
        }
        cx.notify();
    }

    /// Draws again once the flash has held, to start its fade.
    fn schedule_flash(&mut self, cx: &mut Context<Self>) {
        let Some(flash) = &self.props.marks.flash else {
            self.flash_timer = None;
            return;
        };
        let elapsed = cx.background_executor().now().saturating_duration_since(flash.started_at);
        self.flash_timer = FLASH_HOLD.checked_sub(elapsed).map(|wait| {
            cx.spawn(async move |view, cx| {
                cx.background_executor().timer(wait + Duration::from_millis(1)).await;
                view.update(cx, |_, cx| cx.notify()).ok();
            })
        });
    }

    pub fn props(&self) -> &KeyboardProps {
        &self.props
    }

    /// The geometry in design pixels.
    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    pub fn stats(&self) -> RenderStats {
        RenderStats {
            scene_builds: self.scene_builds,
            legend_builds: self.cache.legend_builds,
            path_builds: self.cache.path_builds,
            paints: self.paints,
        }
    }

    /// Counts the geometry builds; the paint caches follow it.
    pub(super) fn revision(&self) -> u64 {
        self.revision
    }

    /// The key under the pointer.
    pub fn hovered(&self) -> Option<Slot> {
        self.pointer.hovered()
    }

    /// The dragged slot and the one it is over.
    pub fn dragging(&self) -> Option<(Slot, Option<Slot>)> {
        self.pointer.dragging()
    }

    /// The key the keyboard cursor is on.
    pub fn cursor(&self) -> Option<Slot> {
        self.cursor
    }

    /// The size of the drawing at the window's zoom.
    pub fn size(&self, window: &Window) -> Size<Pixels> {
        let zoom = window.rem_size().as_f32() / REM_PX;
        let bounds = self.scene.bounds;
        size(px(bounds.width as f32 * zoom), px(bounds.height as f32 * zoom))
    }

    /// The frame of the drawing when its top left corner is at `origin`.
    pub(super) fn frame(&self, origin: Point<Pixels>) -> Frame {
        let start = (self.scene.bounds.origin_x, self.scene.bounds.origin_y);
        Frame { origin, start, zoom: self.zoom }
    }

    /// Where a part of a key was last drawn, in window coordinates.
    pub fn part_position(&self, slot: Slot, part: Part) -> Option<Point<Pixels>> {
        let shape = self.scene.shapes.get(self.scene.find(slot)?)?;
        Some(self.frame(self.area.origin).point(shape.part_point(part)))
    }

    /// The bounding box of a key as last drawn, in window coordinates.
    pub fn key_bounds(&self, slot: Slot) -> Option<Bounds<Pixels>> {
        let shape = self.scene.shapes.get(self.scene.find(slot)?)?;
        Some(self.frame(self.area.origin).rect(shape.bounds))
    }

    pub(super) fn click(
        &mut self,
        slot: Slot,
        part: Part,
        modifiers: ClickModifiers,
        cx: &mut Context<Self>,
    ) {
        if !self.props.options.read_only {
            cx.emit(KeyboardEvent::Click { slot, part, modifiers });
        }
    }

    /// One button per key for assistive technology, placed over the drawing.
    /// They are built only while a screen reader is connected.
    fn key_nodes(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let zoom = window.rem_size().as_f32() / REM_PX;
        let bounds = self.scene.bounds;
        let at = |value: f64| px(value as f32 * zoom);
        let cursor = self.cursor_slot();
        self.scene
            .shapes
            .iter()
            .enumerate()
            .filter_map(|(index, shape)| {
                let slot = shape.slot?;
                let marks = &self.props.marks;
                let legend = self.props.legends.get(&slot).map(|legend| legend.spoken());
                // A key without a legend is named by its position.
                let name = legend.filter(|name| !name.is_empty()).unwrap_or_else(|| match slot {
                    Slot::Key(pos) => pos.pos_key(),
                    Slot::Encoder(pos) => pos.pos_key(),
                });
                let selected = marks.selected == Some(slot) || marks.multi_selected.contains(&slot);
                let view = cx.entity();
                Some(
                    div()
                        .id(("key", index))
                        .test_support()
                        .absolute()
                        .left(at(shape.bounds.x - bounds.origin_x))
                        .top(at(shape.bounds.y - bounds.origin_y))
                        .w(at(shape.bounds.w))
                        .h(at(shape.bounds.h))
                        .role(Role::Button)
                        .aria_label(SharedString::from(name))
                        .aria_selected(selected)
                        .when(cursor == Some(slot), |node| node.aria_active_descendant())
                        .on_a11y_action(AccessibleAction::Click, move |_, _, cx| {
                            view.update(cx, |view, cx| {
                                view.click(slot, Part::Outer, ClickModifiers::default(), cx);
                            });
                        })
                        .into_any_element(),
                )
            })
            .collect()
    }
}

impl Render for KeyboardView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = self.size(window);
        let interactive = !self.props.options.read_only;
        let nodes = if window.is_a11y_active() { self.key_nodes(window, cx) } else { Vec::new() };
        div()
            .id(self.id.clone())
            .test_support()
            .relative()
            .flex_none()
            .w(size.width)
            .h(size.height)
            .role(Role::Group)
            .aria_label(self.props.options.label.clone())
            .when(interactive, |root| root.track_focus(&self.focus).on_key_down(cx.listener(Self::key_down)))
            .child(Canvas::new(cx.entity()))
            .children(nodes)
    }
}

/// The widget as an element. It is redrawn only when the view changes (or the
/// theme and the zoom do), so a keyboard at rest costs the window nothing but
/// replaying its last drawing.
pub fn keyboard(view: &Entity<KeyboardView>, window: &Window, cx: &App) -> impl IntoElement + use<> {
    let size = view.read(cx).size(window);
    let style = StyleRefinement::default().flex_none().w(size.width).h(size.height);
    AnyView::from(view.clone()).cached(style)
}
