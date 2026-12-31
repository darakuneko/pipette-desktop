// SPDX-License-Identifier: GPL-2.0-or-later
//! The keyboard widget: the view that holds the drawing caches and the
//! pointer's state. What it shows comes from its owner, and what the user does
//! goes back as [`KeyboardEvent`]s.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AccessibleAction, AnyElement, App, Bounds, Context, ElementId, Entity, EventEmitter, FocusHandle,
    Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point, Render, Role,
    SharedString, Size, StatefulInteractiveElement as _, StyleRefinement, Styled as _, Subscription, Task,
    TestSupportExt as _, Window, div, px, size,
};

use super::cache::Cache;
use super::canvas::Canvas;
use super::data::{ClickModifiers, KeyMarks, KeyboardEvent, KeyboardOptions, KeyboardProps, Slot};
use super::draw::Frame;
use super::fill::Part;
use super::flash::FLASH_HOLD;
use super::pointer::PointerState;
use super::scene::{KeyShape, Scene};
use crate::components::cached_view;
use crate::i18n::Translate as _;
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
    /// The shape the keyboard cursor was put on.
    pub(super) cursor: Option<usize>,
    /// The focus was last taken by a press of the pointer.
    pub(super) pointer_focus: bool,
    flash_timer: Option<Task<()>>,
    scene_builds: u64,
    pub(super) paints: u64,
    _activation: Subscription,
    _blur: Subscription,
}

impl EventEmitter<KeyboardEvent> for KeyboardView {}

impl Focusable for KeyboardView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Whether the shared values are the same one or hold the same.
/// Whether `b` would draw and behave as `a` does.
fn same_props(a: &KeyboardProps, b: &KeyboardProps) -> bool {
    same_geometry(a, b) && a.marks == b.marks && a.options == b.options
}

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
        let takes_keys = props.options.keyboard_access && !props.options.read_only;
        let focus = cx.focus_handle().tab_stop(takes_keys);
        // A drag does not survive the window losing focus.
        let activation = cx.observe_window_activation(window, |view, window, cx| {
            if !window.is_window_active() {
                view.cancel_pointer(Some(window), cx);
            }
        });
        // A focus that comes back by the keys shows the ring again.
        let blur = cx.on_blur(&focus, window, |view, _, cx| {
            view.pointer_focus = false;
            cx.notify();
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
            pointer_focus: false,
            flash_timer: None,
            scene_builds: 1,
            paints: 0,
            _activation: activation,
            _blur: blur,
        };
        view.schedule_flash(cx);
        view
    }

    /// Takes what to draw from now on. The owner redraws too when the size of
    /// the keyboard changes. Nothing is redrawn when nothing changed.
    pub fn set_props(&mut self, props: KeyboardProps, window: &mut Window, cx: &mut Context<Self>) {
        if same_props(&self.props, &props) {
            return;
        }
        let geometry = !same_geometry(&self.props, &props);
        // Legends and wires change under a press or a drag; keys that move do
        // not stay the ones it started on.
        let keys_changed = !same(&self.props.keys, &props.keys);
        let moved = keys_changed || self.props.scale != props.scale;
        let cursor = self.cursor.and_then(|at| self.scene.shapes.get(at)?.slot);
        let old = std::mem::replace(&mut self.props, props);
        if !self.props.options.drag_swap || self.props.options.read_only {
            self.pointer.forbid_drag();
            self.cancel_drag(window, cx);
        }
        if moved {
            self.cancel_pointer(Some(window), cx);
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
        if keys_changed {
            self.cursor = cursor.and_then(|slot| self.scene.find(slot));
        }
        let answers = |options: &KeyboardOptions| (options.read_only, options.hover_outer_part_only);
        if answers(&old.options) != answers(&self.props.options) {
            self.end_hover(cx);
        }
        self.focus = self.focus.clone().tab_stop(self.takes_keys());
        if !self.takes_keys() && self.focus.is_focused(window) {
            window.blur(cx);
        }
        self.marks_changed(&old.marks, cx);
        cx.notify();
    }

    /// Takes the keys' states, leaving everything else. Nothing is redrawn
    /// when they are the ones shown, so this may be called as often as the
    /// keyboard is polled.
    pub fn set_marks(&mut self, marks: KeyMarks, cx: &mut Context<Self>) {
        if self.props.marks == marks {
            return;
        }
        let old = std::mem::replace(&mut self.props.marks, marks);
        self.marks_changed(&old, cx);
        cx.notify();
    }

    fn marks_changed(&mut self, old: &KeyMarks, cx: &mut Context<Self>) {
        let started = |marks: &KeyMarks| marks.flash.as_ref().map(|flash| flash.started_at);
        if started(old) != started(&self.props.marks) {
            self.schedule_flash(cx);
        }
        // The cursor goes where the owner moves the selection.
        let selected = self.props.marks.selected;
        let on = self.cursor.and_then(|at| self.scene.shapes.get(at)?.slot);
        if selected != old.selected && selected.is_some() && on != selected {
            self.cursor = None;
        }
    }

    /// Call when the keyboard stops being shown: the hover, a press and a drag
    /// end, with their events. The widget also does this by itself after the
    /// frame that no longer draws it.
    pub fn hide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_pointer(Some(window), cx);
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
        self.scene.shapes.get(self.cursor?)?.slot
    }

    /// The index in [`Scene::shapes`] of the key the cursor is on.
    pub fn cursor_shape(&self) -> Option<usize> {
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

    /// Where a part of a key was last drawn, in window coordinates; of its
    /// first copy if the layout draws it twice.
    pub fn part_position(&self, slot: Slot, part: Part) -> Option<Point<Pixels>> {
        let shape = self.scene.shapes.get(self.scene.find(slot)?)?;
        Some(self.frame(self.area.origin).point(shape.part_point(part)))
    }

    /// The bounding box of a key as last drawn, in window coordinates; of its
    /// first copy if the layout draws it twice.
    pub fn key_bounds(&self, slot: Slot) -> Option<Bounds<Pixels>> {
        self.shape_bounds(self.scene.find(slot)?)
    }

    /// The bounding box of the shape an event names.
    pub fn shape_bounds(&self, shape: usize) -> Option<Bounds<Pixels>> {
        let shape = self.scene.shapes.get(shape)?;
        Some(self.frame(self.area.origin).rect(shape.bounds))
    }

    /// The slot and bounds of a shape a click can reach.
    fn clicked_on(&self, shape: usize) -> Option<(Slot, Bounds<Pixels>)> {
        if self.props.options.read_only {
            return None;
        }
        Some((self.scene.shapes.get(shape)?.slot?, self.shape_bounds(shape)?))
    }

    pub(super) fn click(
        &mut self,
        shape: usize,
        part: Part,
        modifiers: ClickModifiers,
        cx: &mut Context<Self>,
    ) {
        if let Some((slot, bounds)) = self.clicked_on(shape) {
            cx.emit(KeyboardEvent::Click { slot, shape, part, modifiers, bounds });
        }
    }

    pub(super) fn double_click(&mut self, shape: usize, part: Part, cx: &mut Context<Self>) {
        if let Some((slot, bounds)) = self.clicked_on(shape) {
            cx.emit(KeyboardEvent::DoubleClick { slot, shape, part, bounds });
        }
    }

    /// What one of a screen reader's buttons does. `slot` is the key the button
    /// was made for: the keys may have changed since.
    pub(super) fn press_node(
        &mut self,
        (shape, slot): (usize, Slot),
        part: Part,
        double: bool,
        cx: &mut Context<Self>,
    ) {
        if self.scene.shapes.get(shape).and_then(|shape| shape.slot) != Some(slot) {
            return;
        }
        if double {
            self.double_click(shape, part, cx);
        } else {
            self.click(shape, part, ClickModifiers::default(), cx);
        }
    }

    /// The buttons for assistive technology, placed over the drawing and built
    /// only while it is connected: one per key; on a keyboard that takes
    /// clicks also one for the inner rectangle of a tap/hold key, and one for
    /// the double click of each.
    fn nodes(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let cursor = self.cursor_at().filter(|_| self.takes_keys());
        let edit = cx.t("common.edit");
        let mut nodes = Vec::new();
        for (index, shape) in self.scene.shapes.iter().enumerate() {
            let Some(slot) = shape.slot else { continue };
            let legend = self.props.legends.get(&slot);
            // A key without a legend is named by its position.
            let named = |text: Option<String>| {
                let name = text.filter(|text| !text.is_empty()).unwrap_or_else(|| match slot {
                    Slot::Key(pos) => pos.pos_key(),
                    Slot::Encoder(pos) => pos.pos_key(),
                });
                SharedString::from(name)
            };
            let name = named(legend.map(|legend| legend.spoken()));
            let marks = &self.props.marks;
            let selected = marks.selected == Some(slot) || marks.multi_selected.contains(&slot);
            let node = |id: &'static str, label: SharedString, part: Part, double: bool| {
                self.node((id, index), label, shape, part, window).on_a11y_action(AccessibleAction::Click, {
                    let view = cx.entity();
                    move |_, _, cx| {
                        view.update(cx, |view, cx| view.press_node((index, slot), part, double, cx));
                    }
                })
            };
            nodes.push(
                node("key", name.clone(), Part::Outer, false)
                    .aria_selected(selected)
                    .when(cursor == Some(index), |node| node.aria_active_descendant())
                    .test_support()
                    .into_any_element(),
            );
            if self.props.options.read_only {
                continue;
            }
            let inner = shape.inner.map(|_| named(legend.map(|legend| legend.inner.replace('\n', " "))));
            let edited = |name: &SharedString| SharedString::from(format!("{edit} {name}"));
            nodes.push(node("key-edit", edited(&name), Part::Outer, true).test_support().into_any_element());
            if let Some(inner) = inner {
                nodes.push(
                    node("key-inner", inner.clone(), Part::Inner, false).test_support().into_any_element(),
                );
                nodes.push(
                    node("key-inner-edit", edited(&inner), Part::Inner, true)
                        .test_support()
                        .into_any_element(),
                );
            }
        }
        nodes
    }

    /// An unpainted button over `part` of a key.
    fn node(
        &self,
        id: (&'static str, usize),
        label: SharedString,
        shape: &KeyShape,
        part: Part,
        window: &Window,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let zoom = window.rem_size().as_f32() / REM_PX;
        let bounds = self.scene.bounds;
        let at = |value: f64| px(value as f32 * zoom);
        let area = shape.part_bounds(part);
        div()
            .id(id)
            .absolute()
            .left(at(area.x - bounds.origin_x))
            .top(at(area.y - bounds.origin_y))
            .w(at(area.w))
            .h(at(area.h))
            .role(Role::Button)
            .aria_label(label)
    }
}

impl Render for KeyboardView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = self.size(window);
        let takes_keys = self.takes_keys();
        let nodes = if window.is_a11y_active() { self.nodes(window, cx) } else { Vec::new() };
        div()
            .id(self.id.clone())
            .test_support()
            .relative()
            .flex_none()
            .w(size.width)
            .h(size.height)
            .role(Role::Group)
            .aria_label(self.props.options.label.clone())
            .when(takes_keys, |root| root.track_focus(&self.focus).on_key_down(cx.listener(Self::key_down)))
            .child(Canvas::new(cx.entity()))
            .children(nodes)
    }
}

/// The widget as an element. It is redrawn only when the view changes (or the
/// theme and the zoom do), so a keyboard at rest costs the window nothing but
/// replaying its last drawing.
pub fn keyboard(view: &Entity<KeyboardView>, window: &Window, cx: &App) -> AnyElement {
    let size = view.read(cx).size(window);
    let style = StyleRefinement::default().flex_none().w(size.width).h(size.height);
    cached_view(view, style, window)
}
