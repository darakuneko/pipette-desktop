// SPDX-License-Identifier: GPL-2.0-or-later
//! The approval of an MCP write (McpApprovalModal.tsx): what the client asks
//! to change, before and after, and the backup note. Approve writes; Reject,
//! the close button and Escape reject; a click outside does nothing. After
//! Approve it stays as "applying", its buttons disabled, until the write
//! ends. Also what Settings shows of the integration.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    AnyElement, App, Context, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Subscription, TestSupportExt as _, Window, div,
};
use pipette_mcp_tools::{ApprovalRequest, ValueChange};
use pipette_services::mcp::McpStatus;

use crate::assets::IconName;
use crate::components::{Button, ButtonVariant, Checkbox, IconButton, Modal, RemStyled as _};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_LG, LINE_SM, LINE_XS, MODAL_MD, RADIUS, TEXT_LG, TEXT_SM, TEXT_XS, space};
use crate::settings::SettingsDialog;
use crate::settings::model;
use crate::state::mcp::{Approval, McpModel, install_sidecar, mcp_model};
use crate::theme::{ActivePalette as _, color::with_alpha};

/// Rows listed per section; the rest are counted.
const MAX_ROWS: usize = 200;

/// The bridge's state as the Settings window takes it.
pub(super) fn settings_status(status: &McpStatus) -> model::McpStatus {
    model::McpStatus {
        listening: status.listening,
        error: status.error.clone(),
        clients: u32::try_from(status.clients).unwrap_or(u32::MAX),
        endpoint: status.endpoint.clone(),
        user_data: status.user_data.clone(),
        sidecar_path: status.sidecar_path.clone(),
        can_install_sidecar: status.can_install_sidecar,
        sidecar_outdated: status.sidecar_outdated,
    }
}

/// Installs the command an MCP client starts, and tells `dialog` how it went.
pub(super) fn install(dialog: Entity<SettingsDialog>, cx: &mut App) {
    let installed = install_sidecar(cx);
    cx.spawn(async move |cx| {
        let result = installed.await;
        cx.update(|cx| dialog.update(cx, |dialog, cx| dialog.mcp_installed(result, cx)));
    })
    .detach();
}

/// The approval window, drawn while a change waits or is being written.
pub(super) struct McpApproval {
    model: Option<Entity<McpModel>>,
    _subscriptions: Vec<Subscription>,
}

pub(super) fn overlay(window: &mut Window, cx: &mut App) -> Entity<McpApproval> {
    window.use_keyed_state("mcp-approval", cx, |_, cx| {
        let model = mcp_model(cx);
        let subscriptions = model.iter().map(|model| cx.observe(model, |_, _, cx| cx.notify())).collect();
        McpApproval { model, _subscriptions: subscriptions }
    })
}

/// The translation key's last part of a serialized name.
fn key_of(value: impl serde::Serialize) -> String {
    serde_json::to_value(value).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

fn note(id: &'static str, text: SharedString, cx: &App) -> AnyElement {
    let palette = cx.palette();
    div()
        .id(id)
        .test_support()
        .mt(space(4.))
        .rounded(RADIUS)
        .border_rem(1.)
        .border_color(with_alpha(palette.warning, 0.3))
        .bg(with_alpha(palette.warning, 0.1))
        .px(space(3.))
        .py(space(2.))
        .text_size(TEXT_XS)
        .line_height(LINE_XS)
        .text_color(palette.content_secondary)
        .child(text)
        .into_any_element()
}

/// One section's rows: what is named, its value now and the one asked for.
fn table(ix: usize, title: SharedString, rows: &[ValueChange], cx: &App) -> AnyElement {
    let palette = cx.palette();
    let mono = cx.theme().mono_font_family.clone();
    let row = |label: AnyElement, before: AnyElement, after: AnyElement| {
        div()
            .flex()
            .items_start()
            .gap(space(2.))
            .py(space(1.))
            .child(div().w(gpui_kit::relative(0.24)).flex_shrink_0().child(label))
            .child(div().flex_1().min_w_0().child(before))
            .child(div().flex_1().min_w_0().child(after))
    };
    let text = |text: SharedString| div().child(text).into_any_element();
    let value = |value: &str| {
        let value: SharedString =
            if value.is_empty() { cx.t("mcp.approval.none") } else { value.to_owned().into() };
        div().font_family(mono.clone()).child(value)
    };
    let header = row(
        text(SharedString::default()),
        text(cx.t("mcp.approval.before")),
        text(cx.t("mcp.approval.after")),
    )
    .font_weight(FontWeight::MEDIUM)
    .text_color(palette.content_secondary);
    let listed = rows.iter().take(MAX_ROWS).map(|change| {
        row(
            text(change.label.clone().into()),
            value(&change.before).into_any_element(),
            value(&change.after).text_color(palette.content).into_any_element(),
        )
        .border_top_rem(1.)
        .border_color(palette.edge_subtle)
        .text_color(palette.content_secondary)
    });
    let more = rows.len().saturating_sub(MAX_ROWS);
    let more = (more > 0).then(|| {
        div()
            .mt(space(1.))
            .text_color(palette.content_muted)
            .child(cx.t_args("mcp.approval.more", &Args::new().with("count", more as f64)))
    });
    div()
        .id(("mcp-approval-section", ix))
        .test_support()
        .mt(space(4.))
        .child(
            div()
                .mb(space(1.))
                .text_size(TEXT_SM)
                .line_height(LINE_SM)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.content)
                .child(title),
        )
        .child(div().text_size(TEXT_XS).line_height(LINE_XS).child(header).children(listed).children(more))
        .into_any_element()
}

/// The keymap's changes first, then each section.
fn tables(request: &ApprovalRequest, cx: &App) -> Vec<AnyElement> {
    let keys: Vec<ValueChange> = request
        .keys
        .iter()
        .flatten()
        .map(|key| {
            let args = Args::new()
                .with("layer", f64::from(key.layer))
                .with("row", f64::from(key.row))
                .with("col", f64::from(key.col));
            ValueChange {
                label: cx.t_args("mcp.approval.key", &args).to_string(),
                before: key.before.clone(),
                after: key.after.clone(),
            }
        })
        .collect();
    let keys = (!keys.is_empty()).then(|| (cx.t("mcp.approval.section.keys"), keys));
    let sections = request.sections.iter().flatten().map(|section| {
        let title = cx.t(&format!("mcp.approval.section.{}", key_of(section.title)));
        (title, section.changes.clone())
    });
    keys.into_iter()
        .chain(sections)
        .enumerate()
        .map(|(ix, (title, rows))| table(ix, title, &rows, cx))
        .collect()
}

fn dialog(model: &Entity<McpModel>, approval: &Approval, hide_auto: bool, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let Approval { request, applying, auto, offer_auto, .. } = approval;
    let (applying, auto, offer_auto) = (*applying, *auto, *offer_auto);
    let title = cx.t(if auto { "mcp.approval.autoTitle" } else { "mcp.approval.title" });
    let description = if auto { "mcp.approval.autoDescription" } else { "mcp.approval.description" };
    let close = (!applying).then(|| {
        let model = model.clone();
        IconButton::new("mcp-approval-close", IconName::X, cx.t("common.close"))
            .on_click(move |_, _, cx| model.update(cx, McpModel::reject))
    });
    let header = div()
        .mb(space(2.))
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(TEXT_LG)
                .line_height(LINE_LG)
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.clone()),
        )
        .children(close);
    let button = |id: &'static str, key: &str, variant, act: fn(&mut McpModel, &mut Context<McpModel>)| {
        let model = model.clone();
        Button::new(id, cx.t(key))
            .variant(variant)
            .disabled(applying)
            .on_click(move |_, _, cx| model.update(cx, act))
    };
    let status = applying.then(|| {
        div()
            .id("mcp-approval-applying")
            .test_support()
            .mr_auto()
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .text_color(palette.content_secondary)
            .child(cx.t("mcp.approval.applying"))
    });
    let buttons = (!auto).then(|| {
        let always = offer_auto.then(|| {
            button(
                "mcp-approval-auto",
                "mcp.approval.alwaysApprove",
                ButtonVariant::Secondary,
                McpModel::approve_always,
            )
        });
        [
            Some(button(
                "mcp-approval-reject",
                "mcp.approval.reject",
                ButtonVariant::Secondary,
                McpModel::reject,
            )),
            always,
            Some(button(
                "mcp-approval-approve",
                "mcp.approval.approve",
                ButtonVariant::Primary,
                McpModel::approve,
            )),
        ]
    });
    let footer = div()
        .mt(space(6.))
        .flex()
        .items_center()
        .justify_end()
        .gap(space(2.))
        .children(status)
        .children(buttons.into_iter().flatten().flatten());
    let hide = offer_auto.then(|| {
        let model = model.clone();
        div().mt(space(3.)).flex().justify_end().child(
            Checkbox::new("mcp-approval-hide-auto", cx.t("mcp.approval.hideAuto"), hide_auto)
                .disabled(applying)
                .on_change(move |next, _, cx| {
                    model.update(cx, |model, cx| model.set_hide_auto(next, cx));
                }),
        )
    });
    let caution = request.caution.map(|caution| {
        let key = format!("mcp.approval.caution.{}", key_of(caution));
        note("mcp-approval-caution", cx.t(&key), cx)
    });
    let backup = request.backup.then(|| note("mcp-approval-backup-note", cx.t("settings.mcpBackupNote"), cx));
    let close_model = model.clone();
    // Keyed by the request, so one that replaces another starts afresh.
    Modal::new(("mcp-approval-modal", approval.id), title)
        .width(MODAL_MD)
        .ignore_backdrop()
        .p(space(6.))
        .on_close(move |_, cx| close_model.update(cx, McpModel::reject))
        .child(header)
        .child(
            div()
                .text_size(TEXT_SM)
                .line_height(LINE_SM)
                .text_color(palette.content_secondary)
                .child(cx.t_args(description, &Args::new().with("tool", request.tool))),
        )
        .children(tables(request, cx))
        .children(caution)
        .children(backup)
        .child(footer)
        .children(hide)
        .into_any_element()
}

impl Render for McpApproval {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.model.as_ref().and_then(|model| {
            let approval = model.read(cx).approval()?;
            if approval.behind_unlock {
                return None;
            }
            let config = crate::state::app_state(cx).config.read(cx);
            let hide_auto = config.flag("mcpHideAutoApproveButton");
            Some(dialog(model, approval, hide_auto, cx))
        });
        div().children(shown)
    }
}
