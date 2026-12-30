// SPDX-License-Identifier: GPL-2.0-or-later
//! The theme: which one is chosen, the palette it gives, and GPUI Kit's own
//! theme kept in step with it.
//!
//! The choice is app state (a global), so it stays while no window is open.
//! Views read the colours with [`ActivePalette::palette`] while they render;
//! every change redraws the open windows.

pub mod color;
mod kit;
mod pack;
mod simulated;
mod tokens;

use std::sync::Arc;

use gpui_kit::{App, Global, WindowAppearance};

pub use pack::{PackError, ThemePack};
pub use simulated::derive_complement;
pub use tokens::Palette;

pub(crate) use kit::sync as sync_kit;

/// Which of the two built-in palettes a theme starts from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorScheme {
    #[default]
    Light,
    Dark,
}

impl From<WindowAppearance> for ColorScheme {
    fn from(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::Dark,
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::Light,
        }
    }
}

/// The user's choice.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum ThemeSelection {
    /// The scheme of the system.
    #[default]
    System,
    Light,
    Dark,
    /// An installed theme pack, by its id.
    Pack {
        id: String,
        pack: Arc<ThemePack>,
    },
}

struct ThemeState {
    selection: ThemeSelection,
    system: ColorScheme,
    scheme: ColorScheme,
    palette: Palette,
}

impl Global for ThemeState {}

impl ThemeState {
    fn resolve(selection: &ThemeSelection, system: ColorScheme) -> (ColorScheme, Palette) {
        let scheme = match selection {
            ThemeSelection::System => system,
            ThemeSelection::Light => ColorScheme::Light,
            ThemeSelection::Dark => ColorScheme::Dark,
            ThemeSelection::Pack { pack, .. } => return (pack.scheme, pack.palette()),
        };
        (scheme, Palette::builtin(scheme))
    }
}

/// Installs the theme, following the system. GPUI Kit must be initialized.
pub(crate) fn init(cx: &mut App) {
    let system = ColorScheme::from(cx.window_appearance());
    let (scheme, palette) = ThemeState::resolve(&ThemeSelection::System, system);
    cx.set_global(ThemeState { selection: ThemeSelection::System, system, scheme, palette });
    sync_kit(cx);
}

/// Chooses the theme.
pub fn set_selection(selection: ThemeSelection, cx: &mut App) {
    let system = cx.global::<ThemeState>().system;
    apply(selection, system, cx);
}

/// Takes the system's scheme, which matters while the choice is
/// [`ThemeSelection::System`].
pub fn set_system_scheme(system: ColorScheme, cx: &mut App) {
    let state = cx.global::<ThemeState>();
    if state.system != system {
        apply(state.selection.clone(), system, cx);
    }
}

fn apply(selection: ThemeSelection, system: ColorScheme, cx: &mut App) {
    let (scheme, palette) = ThemeState::resolve(&selection, system);
    cx.set_global(ThemeState { selection, system, scheme, palette });
    sync_kit(cx);
    cx.refresh_windows();
}

/// The user's current choice.
pub fn selection(cx: &App) -> &ThemeSelection {
    &cx.global::<ThemeState>().selection
}

/// The theme in effect.
pub trait ActivePalette {
    fn palette(&self) -> Palette;
    fn color_scheme(&self) -> ColorScheme;
}

impl ActivePalette for App {
    fn palette(&self) -> Palette {
        self.global::<ThemeState>().palette
    }

    fn color_scheme(&self) -> ColorScheme {
        self.global::<ThemeState>().scheme
    }
}
