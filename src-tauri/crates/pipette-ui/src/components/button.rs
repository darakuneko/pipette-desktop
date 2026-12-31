// SPDX-License-Identifier: GPL-2.0-or-later
//! The text buttons, in the variants of src/renderer/constants/ui-tokens.ts
//! and the footer buttons of StatusBar.tsx.

use std::rc::Rc;

use gpui_kit::accesskit::Toggled;
use gpui_kit::base::Button as BaseButton;
use gpui_kit::{
    App, ClickEvent, ElementId, FocusHandle, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Refineable as _, Rems, RenderOnce, Rgba, SharedString,
    StatefulInteractiveElement as _, StyleRefinement, Styled, Window, div, prelude::*,
};

use super::{Icon, RemStyled as _, focus_ring, keeping_words, keyed_focus};
use crate::assets::IconName;
use crate::metrics::{ICON_SM, rem, space};
use crate::theme::{ActivePalette as _, Palette, color::with_alpha};

/// A colour of a variant, from the palette in effect.
type Color = fn(&Palette) -> Rgba;

/// How a variant looks, in design pixels.
#[derive(Clone, Copy)]
struct ButtonLook {
    radius: f32,
    pad_x: f32,
    pad_y: f32,
    text_size: f32,
    line_height: f32,
    weight: f32,
    nowrap: bool,
    text: Option<Color>,
    background: Option<Color>,
    border: Option<Color>,
    hover_text: Option<Color>,
    hover_background: Option<Color>,
    hover_border: Option<Color>,
    /// The opacity of the disabled button; `None` when it has no disabled look.
    disabled_opacity: Option<f32>,
    not_allowed_when_disabled: bool,
    hover_underline: bool,
}

/// `rounded px-3 py-1.5 text-sm` with the usual disabled look.
const STANDARD: ButtonLook = ButtonLook {
    radius: 4.,
    pad_x: 12.,
    pad_y: 6.,
    text_size: 14.,
    line_height: 20.,
    weight: 400.,
    nowrap: false,
    text: None,
    background: None,
    border: None,
    hover_text: None,
    hover_background: None,
    hover_border: None,
    disabled_opacity: Some(0.5),
    not_allowed_when_disabled: true,
    hover_underline: false,
};

const ON_ACCENT: ButtonLook = ButtonLook { weight: 500., text: Some(|p| p.content_inverse), ..STANDARD };

const PRIMARY: ButtonLook = ButtonLook {
    background: Some(|p| p.accent),
    hover_background: Some(|p| with_alpha(p.accent, 0.9)),
    ..ON_ACCENT
};

const DANGER: ButtonLook = ButtonLook {
    background: Some(|p| p.danger),
    hover_background: Some(|p| with_alpha(p.danger, 0.9)),
    ..ON_ACCENT
};

/// The text buttons of a list row: `rounded px-2 py-1 text-xs font-medium`.
const ROW: ButtonLook =
    ButtonLook { pad_x: 8., pad_y: 4., text_size: 12., line_height: 16., weight: 500., ..STANDARD };

const fn small(look: ButtonLook) -> ButtonLook {
    ButtonLook { radius: 8., text_size: 12., line_height: 16., weight: 600., ..look }
}

/// A text action in a pack's row: `text-xs font-medium hover:underline`.
const LINK: ButtonLook =
    ButtonLook { pad_x: 0., pad_y: 0., hover_underline: true, not_allowed_when_disabled: false, ..ROW };

/// The toolbar toggles: `rounded-md border p-2`.
const TOOLBAR: ButtonLook = ButtonLook {
    radius: 6.,
    pad_x: 8.,
    pad_y: 8.,
    disabled_opacity: None,
    not_allowed_when_disabled: false,
    ..STANDARD
};

/// The compact toggles: `rounded border px-2 py-1 text-sm`.
const TOGGLE: ButtonLook =
    ButtonLook { pad_x: 8., pad_y: 4., disabled_opacity: None, not_allowed_when_disabled: false, ..STANDARD };

/// A segment inside a bordered group: `rounded px-1.5 py-0.5 text-xs`.
const SEGMENT: ButtonLook = ButtonLook { pad_x: 6., pad_y: 2., text_size: 12., line_height: 16., ..TOGGLE };

/// The footer's buttons: `rounded border px-2.5 py-1 text-xs leading-none`.
const FOOTER: ButtonLook = ButtonLook {
    pad_x: 10.,
    pad_y: 4.,
    text_size: 12.,
    line_height: 12.,
    nowrap: true,
    disabled_opacity: Some(0.4),
    ..STANDARD
};

/// The accent text on a faint accent fill, in an accent border: an "on" state.
const fn on(look: ButtonLook) -> ButtonLook {
    ButtonLook {
        text: Some(|p| p.accent),
        background: Some(|p| with_alpha(p.accent, 0.1)),
        border: Some(|p| p.accent),
        ..look
    }
}

/// The secondary text in an edge border, the content colour on hover.
const fn off(look: ButtonLook) -> ButtonLook {
    ButtonLook {
        text: Some(|p| p.content_secondary),
        border: Some(|p| p.edge),
        hover_text: Some(|p| p.content),
        ..look
    }
}

macro_rules! variants {
    ($($(#[$doc:meta])* $variant:ident => $look:expr,)*) => {
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub enum ButtonVariant {
            $($(#[$doc])* $variant,)*
        }

        impl ButtonVariant {
            pub const ALL: &'static [ButtonVariant] = &[$(Self::$variant,)*];

            fn look(self) -> ButtonLook {
                match self {
                    $(Self::$variant => const { $look },)*
                }
            }
        }
    };
}

variants! {
    Primary => PRIMARY,
    #[default]
    Secondary => ButtonLook {
        text: Some(|p| p.content_secondary),
        border: Some(|p| p.edge),
        hover_background: Some(|p| p.surface_dim),
        ..STANDARD
    },
    DangerOutline => ButtonLook {
        text: Some(|p| p.danger),
        border: Some(|p| p.danger),
        hover_background: Some(|p| with_alpha(p.danger, 0.1)),
        ..STANDARD
    },
    Danger => DANGER,
    PrimaryXs => small(PRIMARY),
    DangerXs => small(DANGER),
    ToolbarActive => on(TOOLBAR),
    ToolbarInactive => off(TOOLBAR),
    ToggleActive => on(TOGGLE),
    ToggleInactive => off(TOGGLE),
    SegmentActive => ButtonLook { border: None, ..on(SEGMENT) },
    SegmentInactive => ButtonLook { border: None, ..off(SEGMENT) },
    AccentOutline => ButtonLook { hover_background: Some(|p| with_alpha(p.accent, 0.2)), ..on(STANDARD) },
    /// The on state of a button that toggles a setting.
    AccentOutlineXs => ButtonLook {
        hover_background: Some(|p| with_alpha(p.accent, 0.2)),
        disabled_opacity: None,
        not_allowed_when_disabled: false,
        ..small(on(STANDARD))
    },
    /// An export or import under a list: `rounded border px-4 py-2 text-sm`.
    FileAction => ButtonLook {
        pad_x: 16.,
        pad_y: 8.,
        border: Some(|p| p.edge),
        hover_background: Some(|p| p.surface_dim),
        ..STANDARD
    },
    /// The two sides of a choice: `rounded-md border px-3 py-1.5 text-sm`.
    ChoiceActive => ButtonLook { radius: 6., ..on(STANDARD) },
    ChoiceInactive => ButtonLook { radius: 6., ..off(STANDARD) },
    /// An action on a saved entry's post (`HUB_BTN`).
    HubRow => ButtonLook {
        pad_x: 8.,
        pad_y: 2.,
        text_size: 12.,
        line_height: 16.,
        weight: 500.,
        border: Some(|p| with_alpha(p.accent, 0.3)),
        hover_background: Some(|p| with_alpha(p.accent, 0.2)),
        hover_border: Some(|p| with_alpha(p.accent, 0.5)),
        not_allowed_when_disabled: false,
        ..on(STANDARD)
    },
    /// A small action in a panel's row (`IMPORT_BTN`).
    OutlineXs => ButtonLook {
        text: Some(|p| p.content_muted),
        background: Some(|p| with_alpha(p.surface, 0.3)),
        border: Some(|p| p.edge),
        hover_text: Some(|p| p.content),
        ..small(STANDARD)
    },
    /// A file format a layout is exported as (`FORMAT_BTN`).
    /// The Analyze filters' button (`FILTER_BUTTON`): `rounded-md border px-2
    /// py-1 text-xs` on the surface.
    Filter => ButtonLook {
        radius: 6.,
        pad_x: 8.,
        pad_y: 4.,
        text_size: 12.,
        line_height: 16.,
        background: Some(|p| p.surface),
        border: Some(|p| p.edge),
        hover_background: Some(|p| p.surface_dim),
        disabled_opacity: Some(0.4),
        ..STANDARD
    },
    Format => ButtonLook {
        radius: 4.,
        pad_x: 8.,
        pad_y: 2.,
        text_size: 12.,
        line_height: 16.,
        weight: 500.,
        text: Some(|p| p.content_muted),
        background: Some(|p| with_alpha(p.surface, 0.5)),
        border: Some(|p| p.edge),
        hover_text: Some(|p| p.content),
        ..STANDARD
    },
    /// A borderless action in a saved entry's row, and its two tones
    /// (`ACTION_BTN`, `LOAD_BTN`, `DELETE_BTN`).
    RowPlain => ButtonLook { text: Some(|p| p.content), ..ROW },
    RowAccent => ButtonLook {
        text: Some(|p| p.accent),
        hover_background: Some(|p| with_alpha(p.accent, 0.1)),
        ..ROW
    },
    RowDanger => ButtonLook {
        text: Some(|p| p.danger),
        hover_background: Some(|p| with_alpha(p.danger, 0.1)),
        ..ROW
    },
    /// The buttons under a picker tab: `rounded border px-3 py-1 text-xs`.
    FooterAction => ButtonLook {
        pad_y: 4.,
        text_size: 12.,
        line_height: 16.,
        hover_background: Some(|p| p.surface_dim),
        ..off(STANDARD)
    },
    PrimaryFooter => ButtonLook { pad_x: 10., pad_y: 4., text_size: 12., line_height: 12., ..PRIMARY },
    LinkMuted => ButtonLook { text: Some(|p| p.content_muted), ..LINK },
    LinkAccent => ButtonLook { text: Some(|p| p.accent), ..LINK },
    LinkDanger => ButtonLook { text: Some(|p| p.danger), ..LINK },
    PackToolbar => ButtonLook {
        weight: 500.,
        text: Some(|p| p.content),
        background: Some(|p| p.surface),
        border: Some(|p| p.edge),
        hover_background: Some(|p| p.surface_hover),
        not_allowed_when_disabled: false,
        ..STANDARD
    },
    StatusBarActive => on(FOOTER),
    StatusBarInactive => off(FOOTER),
    /// Done, while the footer's selects are being edited.
    StatusBarEditing => ButtonLook { text: Some(|p| p.accent), border: Some(|p| p.accent), ..FOOTER },
    StatusBarDanger => ButtonLook {
        text: Some(|p| p.danger),
        hover_text: Some(|p| with_alpha(p.danger, 0.8)),
        ..off(FOOTER)
    },
}

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A button with a text, an icon before it, or an icon alone. It always has a
/// name: its text, or the one an icon-only button is given.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    /// The text drawn; `None` for an icon alone.
    label: Option<SharedString>,
    name: SharedString,
    icon: Option<IconName>,
    icon_size: Option<Rems>,
    variant: ButtonVariant,
    disabled: bool,
    pressed: Option<bool>,
    expanded: Option<bool>,
    description: Option<SharedString>,
    focus: Option<FocusHandle>,
    style: StyleRefinement,
    on_click: Option<ClickHandler>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        let label = label.into();
        Self {
            id: id.into(),
            name: label.clone(),
            label: Some(label),
            icon: None,
            icon_size: None,
            variant: ButtonVariant::default(),
            disabled: false,
            pressed: None,
            expanded: None,
            description: None,
            focus: None,
            style: StyleRefinement::default(),
            on_click: None,
        }
    }

    /// A button showing only `icon`, named `name` for screen readers.
    pub fn icon_only(id: impl Into<ElementId>, icon: IconName, name: impl Into<SharedString>) -> Self {
        Self { label: None, icon: Some(icon), ..Self::new(id, name) }
    }

    /// An icon before the text.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The icon's size, in place of the one the button's text gives it.
    pub fn icon_size(mut self, size: Rems) -> Self {
        self.icon_size = Some(size);
        self
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The state of a button that stays pressed (`aria-pressed`).
    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = Some(pressed);
        self
    }

    /// Whether what the button opens is open (`aria-expanded`).
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// The accessible name, when it differs from the text.
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.name = label.into();
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Uses the caller's focus handle, to move focus to the button.
    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl Styled for Button {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Button {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let look = self.variant.look();
        let palette = cx.palette();
        let focus = self.focus.take().unwrap_or_else(|| keyed_focus(&self.id, window, cx));
        let disabled = self.disabled;
        let of = |color: Option<Color>| color.map(|color| color(&palette));
        let hover_text = of(look.hover_text);
        let hover_background = of(look.hover_background);
        let hover_border = of(look.hover_border);
        let has_text = self.label.is_some();

        let mut button = BaseButton::new(self.id)
            .track_focus(&focus)
            .disabled(disabled)
            .accessibility_label(self.name)
            .relative()
            .flex()
            .map(|this| keeping_words(this, self.label.as_deref().unwrap_or_default()))
            .gap(space(1.))
            .when(look.nowrap, |this| this.whitespace_nowrap().flex_shrink_0())
            .px(rem(look.pad_x))
            .py(rem(look.pad_y))
            .text_size(rem(look.text_size))
            .line_height(rem(look.line_height))
            .font_weight(FontWeight(look.weight))
            .rounded(rem(look.radius))
            .when_some(of(look.text), |this, color| this.text_color(color))
            .when_some(of(look.background), |this, color| this.bg(color))
            .when_some(of(look.border), |this, color| this.border_rem(1.).border_color(color))
            .when_some(self.pressed, |this, pressed| {
                this.aria_toggled(if pressed { Toggled::True } else { Toggled::False })
            })
            .when_some(self.expanded, |this, expanded| this.aria_expanded(expanded))
            .when_some(self.description, |this, text| this.aria_description(text))
            .when(!disabled, |this| {
                this.cursor_pointer().hover(|mut style| {
                    if let Some(color) = hover_background {
                        style = style.bg(color);
                    }
                    if let Some(color) = hover_text {
                        style = style.text_color(color);
                    }
                    if let Some(color) = hover_border {
                        style = style.border_color(color);
                    }
                    if look.hover_underline {
                        style = style.underline();
                    }
                    style
                })
            })
            .when(disabled, |this| {
                this.when_some(look.disabled_opacity, |this, opacity| this.opacity(opacity))
                    .when(look.not_allowed_when_disabled, |this| this.cursor_not_allowed())
            })
            .when_some(self.on_click, |this, on_click| {
                this.on_click(move |event, window, cx| on_click(event, window, cx))
            });
        button.style().refine(&self.style);

        let icon_size = self.icon_size;
        button
            .when_some(self.icon, |this, icon| {
                // An icon alone keeps the height of a text button.
                let size = icon_size.unwrap_or_else(|| if has_text { ICON_SM } else { rem(look.text_size) });
                this.child(Icon::new(icon).size(size))
            })
            .when_some(self.label, |this, label| this.child(div().min_w_0().child(label)))
            .children(focus_ring(&focus, look.radius, window, cx))
    }
}

#[cfg(test)]
#[path = "button_tests.rs"]
mod tests;
