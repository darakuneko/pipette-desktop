// SPDX-License-Identifier: GPL-2.0-or-later
//! The options of a [`super::Select`], shared between frames.

use std::cell::RefCell;
use std::ops::Deref;
use std::rc::Rc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, Pixels, SharedString, TextRun, Window, black, font, px};

/// The kind of a Key Label pack, shown at the end of its row.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectTag {
    pub label: SharedString,
    /// Accent for a pack that writes the keymap, secondary for a view-only one.
    pub accent: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SelectOption {
    pub id: SharedString,
    pub name: SharedString,
    pub tag: Option<SelectTag>,
}

impl SelectOption {
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self { id: id.into(), name: name.into(), tag: None }
    }

    pub fn tag(mut self, label: impl Into<SharedString>, accent: bool) -> Self {
        self.tag = Some(SelectTag { label: label.into(), accent });
        self
    }
}

/// How wide the options are at one text size.
#[derive(Clone, Copy)]
pub(crate) struct Widths {
    /// The widest name.
    pub(crate) name: Pixels,
    /// The option with the widest row, name and tag.
    pub(crate) row: usize,
}

struct Shared {
    options: Vec<SelectOption>,
    widths: RefCell<Option<(u32, SharedString, Widths)>>,
}

/// A list of options that is cheap to clone. Keep one where the options are
/// kept and hand it to the select each frame: the names are measured once.
#[derive(Clone)]
pub struct SelectOptions(Rc<Shared>);

impl SelectOptions {
    pub fn new(options: Vec<SelectOption>) -> Self {
        Self(Rc::new(Shared { options, widths: RefCell::new(None) }))
    }

    pub(crate) fn widths(&self, size: Pixels, window: &Window, cx: &App) -> Widths {
        let family = cx.theme().font_family.clone();
        let key = size.as_f32().to_bits();
        if let Some((at, of, widths)) = self.0.widths.borrow().as_ref()
            && *at == key
            && *of == family
        {
            return *widths;
        }
        let face = font(family.clone());
        let measure = |text: &SharedString| {
            let run = TextRun {
                len: text.len(),
                font: face.clone(),
                color: black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            window.text_system().layout_line(text.clone(), size, &[run], None).width
        };
        let mut widths = Widths { name: px(0.), row: 0 };
        let mut widest_row = px(0.);
        for (index, option) in self.0.options.iter().enumerate() {
            let name = measure(&option.name);
            widths.name = widths.name.max(name);
            let row = name + option.tag.as_ref().map_or(px(0.), |tag| size + measure(&tag.label));
            if row > widest_row {
                (widest_row, widths.row) = (row, index);
            }
        }
        // A pixel to spare, so that the widest name is not cut by rounding.
        widths.name += px(1.);
        *self.0.widths.borrow_mut() = Some((key, family, widths));
        widths
    }
}

impl Deref for SelectOptions {
    type Target = [SelectOption];

    fn deref(&self) -> &[SelectOption] {
        &self.0.options
    }
}

impl From<Vec<SelectOption>> for SelectOptions {
    fn from(options: Vec<SelectOption>) -> Self {
        Self::new(options)
    }
}
