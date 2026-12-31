// SPDX-License-Identifier: GPL-2.0-or-later
//! What a tooltip's trigger can be: an element that can carry the tooltip's
//! text as its description for screen readers.

use gpui_kit::{
    AnyElement, Div, InteractiveElement as _, IntoElement, ParentElement as _, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, TestSupportExt as _, div,
};

/// An element that takes a description.
pub trait Describe {
    fn described(self, description: SharedString) -> AnyElement;
}

impl Describe for Stateful<Div> {
    fn described(self, description: SharedString) -> AnyElement {
        self.aria_description(description).into_any_element()
    }
}

impl Describe for Div {
    fn described(self, description: SharedString) -> AnyElement {
        self.into_any_element().described(description)
    }
}

/// Anything else is put in a group that carries the description.
impl Describe for AnyElement {
    fn described(self, description: SharedString) -> AnyElement {
        div()
            .id("described")
            .test_support()
            .role(Role::Group)
            .aria_description(description)
            .child(self)
            .into_any_element()
    }
}

impl Describe for &'static str {
    fn described(self, description: SharedString) -> AnyElement {
        self.into_any_element().described(description)
    }
}

/// For the controls with a `description` of their own.
macro_rules! describe_controls {
    ($($control:ty),*) => {$(
        impl Describe for $control {
            fn described(self, description: SharedString) -> AnyElement {
                self.description(description).into_any_element()
            }
        }
    )*};
}

describe_controls!(
    super::Button,
    super::Checkbox,
    super::ConfirmButton,
    super::IconButton,
    super::Select,
    super::Toggle
);
