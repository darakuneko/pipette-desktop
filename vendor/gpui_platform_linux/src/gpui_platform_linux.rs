// Modified for Pipette from gpui_platform_linux 0.3.0 (Apache-2.0).
#![cfg(any(target_os = "linux", target_os = "freebsd"))]
mod linux;

#[cfg(any(feature = "wayland", feature = "x11"))]
pub use linux::last_key_code;
pub use linux::{current_platform, linux_platform, start_next_open_dialog_in};
#[cfg(feature = "x11")]
pub use linux::release_renderer as release_x11_renderer;
#[cfg(feature = "wayland")]
pub use linux::{
    set_window_hidden as set_wayland_window_hidden, set_window_min_size as set_wayland_window_min_size,
};
