// SPDX-License-Identifier: GPL-2.0-or-later
//! A layer as the typing screen shows it: the editor's drawing of it, only to
//! be looked at, and the layer's name.

use gpui_kit::{App, SharedString};
use pipette_session::Keyboard;

use super::board::layer_props;
use super::layers::layer_label;
use crate::keyboard::KeyboardProps;
use crate::state::LabelPack;

/// The `layer` of `keyboard` drawn at `scale` under the Key Label `pack`,
/// with its name from `names`.
pub(crate) fn watched_layer(
    keyboard: &Keyboard,
    layer: u8,
    names: &[String],
    pack: Option<&LabelPack>,
    scale: f64,
    cx: &App,
) -> (KeyboardProps, SharedString) {
    let label = layer_label(names, usize::from(layer), cx);
    let mut props = layer_props(keyboard, layer, None, pack, scale, label.clone());
    props.options.read_only = true;
    props.options.keyboard_access = false;
    (props, label)
}
