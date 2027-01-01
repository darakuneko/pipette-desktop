// SPDX-License-Identifier: GPL-2.0-or-later
//! The system's setting for less motion. While it is on, GPUI draws an
//! animation's end and does not run it.

use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use gpui_kit::{App, Window};

use super::app_state;

/// Asks the system whether it wants less motion; `None` when it does not say.
pub type ReducedMotion = Rc<dyn Fn() -> Pin<Box<dyn Future<Output = Option<bool>>>>>;

/// Asks each time the window comes to the front: the setting is changed in
/// another program's window.
pub(crate) fn follow(window: &Window, cx: &mut App) {
    if window.is_window_active() {
        ask(cx);
    }
}

pub(crate) fn ask(cx: &mut App) {
    let answer = (app_state(cx).reduced_motion)();
    cx.spawn(async move |cx| {
        if let Some(reduced) = answer.await {
            cx.update(|cx| cx.set_reduce_motion(reduced));
        }
    })
    .detach();
}

#[cfg(not(target_os = "linux"))]
pub(super) fn system(_: Option<tokio::runtime::Handle>) -> ReducedMotion {
    Rc::new(|| {
        let answer = pipette_native::reduced_motion()
            .inspect_err(|err| log::debug!("The setting for less motion is not read: {err}"))
            .ok();
        Box::pin(std::future::ready(answer))
    })
}

#[cfg(target_os = "linux")]
pub(super) fn system(runtime: Option<tokio::runtime::Handle>) -> ReducedMotion {
    Rc::new(move || {
        let Some(runtime) = &runtime else { return Box::pin(std::future::ready(None)) };
        let asked = runtime.spawn(async { tokio::time::timeout(linux::PATIENCE, linux::reduced()).await });
        Box::pin(async move { asked.await.ok()?.ok()? })
    })
}

/// The settings portal, which GNOME, KDE and others answer.
#[cfg(target_os = "linux")]
mod linux {
    use std::time::Duration;

    use zbus::{Connection, OwnedVariant, Proxy};

    /// A desktop without the portal may take long to say so.
    pub(super) const PATIENCE: Duration = Duration::from_secs(2);

    /// The setting of all desktops, or else GNOME's switch for animations.
    pub(super) async fn reduced() -> Option<bool> {
        let connection = Connection::session().await.ok()?;
        let settings = Proxy::new(
            &connection,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
        )
        .await
        .ok()?;
        let read = async |namespace: &str, key: &str| {
            settings.call::<_, _, OwnedVariant>("ReadOne", &(namespace, key)).await.ok()
        };
        let common = read("org.freedesktop.appearance", "reduced-motion").await;
        let gnome = read("org.gnome.desktop.interface", "enable-animations").await;
        let common = common.and_then(|value| u32::try_from(value).ok()).map(|value| value == 1);
        let gnome = gnome.and_then(|value| bool::try_from(value).ok()).map(|animations| !animations);
        match (common, gnome) {
            (None, None) => None,
            (common, gnome) => Some(common == Some(true) || gnome == Some(true)),
        }
    }
}
