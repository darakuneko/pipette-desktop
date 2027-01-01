// SPDX-License-Identifier: GPL-2.0-or-later
//! The rows of the MCP integration (McpSettings.tsx) and the configuration a
//! client is given (McpClientConfig.tsx).

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, IntoElement, Role, SharedString, TestSupportExt as _, div,
};

use super::super::model::{McpInstall, McpStatus, client_config};
use super::parts::{label, text_xs, with_text};
use super::{COPIED_FOR, SettingsDialog, SettingsEvent};
use crate::components::{Button, RemStyled as _, ToggleRow};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{RADIUS, RADIUS_LG, space};
use crate::theme::{ActivePalette as _, color::with_alpha};

type Cx<'a> = Context<'a, SettingsDialog>;

fn switch(id: &'static str, name: &str, key: &'static str, on: bool, cx: &mut Cx) -> ToggleRow {
    let entity = cx.entity();
    ToggleRow::new(id, cx.t(name), on).on_change(move |next, _, cx| {
        entity.update(cx, |this, cx| this.set_config(vec![(key, next.into())], cx));
    })
}

/// The integration's rows; all but the first only while it is on. An app
/// without the integration shows its switch, disabled.
pub(super) fn view(this: &mut SettingsDialog, cx: &mut Cx) -> Vec<AnyElement> {
    let config = &this.props.config;
    let available = this.props.features.mcp;
    let enabled = available && config.mcp_enabled;
    let auto_approve = config.mcp_auto_approve;
    let status = this.props.mcp.clone();
    let mut row = switch("settings-mcp-row", "settings.mcpEnabled", "mcpEnabled", enabled, cx)
        .description(cx.t("settings.mcpEnabledDescription"))
        .disabled(!available);
    if enabled {
        row = match &status {
            Some(McpStatus { error: Some(error), .. }) => row.error_detail(
                cx.t_args("settings.mcpStatusFailed", &Args::new().with("error", error.as_str())),
            ),
            Some(status) if status.listening => row.detail(
                cx.t_args(
                    "settings.mcpStatusListening",
                    &Args::new()
                        .with("count", f64::from(status.clients))
                        .with("endpoint", status.endpoint.as_str()),
                ),
            ),
            _ => row.detail(cx.t("settings.mcpStatusStarting")),
        };
    }
    let mut rows = vec![row.into_any_element()];
    if enabled {
        rows.push(
            switch(
                "settings-mcp-auto-approve-row",
                "settings.mcpAutoApprove",
                "mcpAutoApprove",
                auto_approve,
                cx,
            )
            .description(cx.t("settings.mcpAutoApproveDescription"))
            .into_any_element(),
        );
        if let Some(status) = status {
            rows.push(client(this, &status, cx));
        }
    }
    rows
}

fn client(this: &SettingsDialog, status: &McpStatus, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let snippet = client_config(status, &this.install);
    let description = cx.t(match (&snippet, status.can_install_sidecar) {
        (Some(_), _) => "settings.mcpClientConfigDescription",
        (None, true) => "settings.mcpInstallFirst",
        (None, false) => "settings.mcpSidecarMissing",
    });
    let install = status.can_install_sidecar.then(|| {
        Button::new("settings-mcp-install", cx.t("settings.mcpInstallCommand"))
            .disabled(this.install == McpInstall::Installing)
            .on_click(cx.listener(|this, _, _, cx| {
                this.install = McpInstall::Installing;
                this.forget_copy();
                cx.emit(SettingsEvent::InstallMcpCommand);
                cx.notify();
            }))
    });
    let copy = snippet.clone().map(|snippet| {
        let text = cx.t(if this.copied { "settings.mcpCopied" } else { "settings.mcpCopy" });
        Button::new("settings-mcp-copy", text).on_click(cx.listener(move |this, _, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(snippet.clone()));
            this.copied = true;
            this.copy_timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(COPIED_FOR).await;
                // A window that is gone has nothing to show.
                let _ = this.update(cx, |this, cx| {
                    this.copied = false;
                    cx.notify();
                });
            }));
            cx.notify();
        }))
    });
    let outdated = status.sidecar_outdated && !matches!(this.install, McpInstall::Installed(_));
    let result: Option<(SharedString, gpui_kit::Rgba)> = match &this.install {
        McpInstall::Installed(path) => Some((
            cx.t_args("settings.mcpInstalled", &Args::new().with("path", path.as_str())),
            palette.content_muted,
        )),
        McpInstall::Failed(error) => Some((
            cx.t_args("settings.mcpInstallFailed", &Args::new().with("error", error.as_str())),
            palette.danger,
        )),
        McpInstall::Idle | McpInstall::Installing => None,
    };
    let line = |id: &'static str, text: SharedString, color| {
        with_text(text_xs().id(id), text).test_support().text_color(color)
    };
    div()
        .id("settings-mcp-client-config")
        .test_support()
        .col_span(2)
        .flex()
        .flex_col()
        .gap(space(2.))
        .px(space(4.))
        .py(space(3.))
        .rounded(RADIUS_LG)
        .border_rem(1.)
        .border_color(palette.edge)
        .bg(with_alpha(palette.surface, 0.2))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(space(4.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .gap(space(0.5))
                        .child(label(cx.t("settings.mcpClientConfig"), palette.content_secondary))
                        .child(text_xs().text_color(palette.content_muted).child(description)),
                )
                .child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(space(2.))
                        .children(install)
                        .children(copy),
                ),
        )
        .children(outdated.then(|| {
            line("settings-mcp-outdated", cx.t("settings.mcpSidecarOutdated"), palette.content_muted)
        }))
        .children(result.map(|(text, color)| line("settings-mcp-install-result", text, color)))
        .children(snippet.map(|snippet| {
            div()
                .id("settings-mcp-snippet")
                .role(Role::Code)
                .aria_label(SharedString::from(snippet.clone()))
                .test_support()
                .overflow_x_scroll()
                .px(space(2.5))
                .py(space(1.5))
                .rounded(RADIUS)
                .border_rem(1.)
                .border_color(palette.edge)
                .bg(palette.surface)
                .font_family(cx.theme().mono_font_family.clone())
                .child(text_xs().whitespace_nowrap().text_color(palette.content).children(
                    snippet.split('\n').map(|line| div().child(SharedString::from(line.to_owned()))),
                ))
        }))
        .into_any_element()
}
