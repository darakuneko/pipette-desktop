// SPDX-License-Identifier: GPL-2.0-or-later
//! What floats over each window, in the order it opened: modals, popovers
//! and open lists. The order gives the drawing level and says which one takes
//! Escape and the focus.

use std::collections::HashMap;

use gpui_kit::{App, Bounds, Context, EntityId, Global, Pixels, WeakFocusHandle, Window, WindowId};

/// The drawing priority of the first layer; each further one is drawn above.
const LAYER_PRIORITY: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LayerKind {
    Modal,
    Popover,
    List,
}

pub(crate) struct Layer {
    pub(crate) id: EntityId,
    pub(crate) kind: LayerKind,
    /// Where the focus was when a modal opened.
    pub(crate) previous: Option<WeakFocusHandle>,
    /// Where a popover or a list was last drawn.
    pub(crate) bounds: Bounds<Pixels>,
}

#[derive(Default)]
struct Layers(HashMap<WindowId, Vec<Layer>>);

impl Global for Layers {}

fn stack<'a>(window: &Window, cx: &'a App) -> &'a [Layer] {
    cx.try_global::<Layers>()
        .and_then(|layers| layers.0.get(&window.window_handle().window_id()))
        .map_or(&[], Vec::as_slice)
}

/// Adds the layer of the entity being built, and takes it away when that
/// entity goes: when whatever drew it stops drawing it. `gone` gets the layer
/// and its place, with the layers still open.
pub(crate) fn push<T: 'static>(
    kind: LayerKind,
    previous: Option<WeakFocusHandle>,
    window: &mut Window,
    cx: &mut Context<T>,
    gone: impl FnOnce(Layer, usize, &mut [Layer], &mut Window, &mut App) + 'static,
) {
    let id = cx.entity_id();
    let handle = window.window_handle();
    let window_id = handle.window_id();
    cx.default_global::<Layers>().0.entry(window_id).or_default().push(Layer {
        id,
        kind,
        previous,
        bounds: Bounds::default(),
    });
    cx.on_release(move |_, cx| {
        let Some(stack) = cx.default_global::<Layers>().0.get_mut(&window_id) else {
            return;
        };
        let Some(at) = stack.iter().position(|layer| layer.id == id) else {
            return;
        };
        let layer = stack.remove(at);
        let mut rest = std::mem::take(stack);
        // The window may be gone with the layer.
        handle.update(cx, |_, window, cx| gone(layer, at, &mut rest, window, cx)).ok();
        cx.default_global::<Layers>().0.insert(window_id, rest);
    })
    .detach();
}

/// Records where a popover or a list is drawn.
pub(crate) fn set_bounds(id: EntityId, bounds: Bounds<Pixels>, window: &Window, cx: &mut App) {
    let window_id = window.window_handle().window_id();
    if let Some(layer) = cx
        .default_global::<Layers>()
        .0
        .get_mut(&window_id)
        .and_then(|stack| stack.iter_mut().find(|layer| layer.id == id))
    {
        layer.bounds = bounds;
    }
}

/// The drawing priority of the layer `id`.
pub(crate) fn priority(id: EntityId, window: &Window, cx: &App) -> usize {
    let stack = stack(window, cx);
    LAYER_PRIORITY + stack.iter().position(|layer| layer.id == id).unwrap_or(stack.len())
}

/// Whether the layer `id` is the last one opened.
pub(crate) fn is_top(id: EntityId, window: &Window, cx: &App) -> bool {
    stack(window, cx).last().is_some_and(|layer| layer.id == id)
}

/// Whether `id` is the modal opened last.
pub(crate) fn is_top_modal(id: EntityId, window: &Window, cx: &App) -> bool {
    stack(window, cx)
        .iter()
        .rev()
        .find(|layer| layer.kind == LayerKind::Modal)
        .is_some_and(|layer| layer.id == id)
}

/// Whether a layer opened after `id` covers the point.
pub(crate) fn covered_at(id: EntityId, at: gpui_kit::Point<Pixels>, window: &Window, cx: &App) -> bool {
    stack(window, cx)
        .iter()
        .skip_while(|layer| layer.id != id)
        .skip(1)
        .any(|layer| layer.kind == LayerKind::Modal || layer.bounds.contains(&at))
}

/// Whether a popover or a select's list is open.
pub(crate) fn has_popover(window: &Window, cx: &App) -> bool {
    stack(window, cx).iter().any(|layer| layer.kind != LayerKind::Modal)
}

pub(crate) fn modal_count(window: &Window, cx: &App) -> usize {
    stack(window, cx).iter().filter(|layer| layer.kind == LayerKind::Modal).count()
}

/// Whether a modal is open in the window. A shortcut a screen binds (an
/// action, a keystroke observer) checks this first: a modal keeps key presses
/// from the screen under it, but not actions bound above it.
pub fn modal_open(window: &Window, cx: &App) -> bool {
    modal_count(window, cx) > 0
}
