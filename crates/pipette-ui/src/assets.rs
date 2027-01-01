// SPDX-License-Identifier: GPL-2.0-or-later
//! The icons the app draws: the Lucide icons it uses, under their ISC licence
//! (assets/icons/LICENSE).

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

macro_rules! icons {
    ($($variant:ident = $file:literal,)*) => {
        /// An icon by its Lucide name.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum IconName {
            $($variant,)*
        }

        impl IconName {
            pub const ALL: &'static [IconName] = &[$(IconName::$variant,)*];

            /// The asset path of the icon.
            pub const fn path(self) -> &'static str {
                match self {
                    $(Self::$variant => concat!("icons/", $file, ".svg"),)*
                }
            }

            const fn bytes(self) -> &'static [u8] {
                match self {
                    $(Self::$variant => include_bytes!(concat!("../assets/icons/", $file, ".svg")),)*
                }
            }
        }
    };
}

icons! {
    ChartNoAxesGantt = "chart-no-axes-gantt",
    Check = "check",
    ChevronDown = "chevron-down",
    ChevronLeft = "chevron-left",
    ChevronRight = "chevron-right",
    ChevronUp = "chevron-up",
    ChevronsLeft = "chevrons-left",
    ChevronsRight = "chevrons-right",
    Circle = "circle",
    CircleCheck = "circle-check",
    Copy = "copy",
    Database = "database",
    Download = "download",
    FileUp = "file-up",
    Funnel = "funnel",
    GripVertical = "grip-vertical",
    Info = "info",
    LoaderCircle = "loader-circle",
    Minus = "minus",
    Monitor = "monitor",
    Moon = "moon",
    Pause = "pause",
    Play = "play",
    Redo2 = "redo-2",
    Settings = "settings",
    SlidersHorizontal = "sliders-horizontal",
    Square = "square",
    SquarePen = "square-pen",
    Sun = "sun",
    Trash2 = "trash-2",
    Trophy = "trophy",
    Undo2 = "undo-2",
    X = "x",
    ZoomIn = "zoom-in",
    ZoomOut = "zoom-out",
}

/// The asset source of the application.
#[derive(Clone, Copy, Debug, Default)]
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(IconName::ALL.iter().find(|icon| icon.path() == path).map(|icon| Cow::Borrowed(icon.bytes())))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(IconName::ALL
            .iter()
            .map(|icon| icon.path())
            .filter(|icon| icon.starts_with(path))
            .map(SharedString::from)
            .collect())
    }
}
