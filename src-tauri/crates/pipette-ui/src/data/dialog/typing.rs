// SPDX-License-Identifier: GPL-2.0-or-later
//! A keyboard's typing days, this computer's or another device's
//! (TypingAnalyticsContent.tsx).

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, FontWeight, IntoElement, SharedString, TestSupportExt as _, div};

use super::{Content, DataDialog, DataRequest, DayRow, Shown, TypingImport};
use crate::components::{Button, ButtonVariant, Checkbox, IconButton, IconButtonTone, RemStyled as _};
use crate::data::model::format_active_ms;
use crate::i18n::{Args, Translate as _};
use crate::metrics::{ICON_SM, LINE_SM, RADIUS, TEXT_SM, rem, space};
use crate::rows::{text_sm, text_xs, with_text};
use crate::state::tray::status::format_count;
use crate::theme::{ActivePalette as _, color::with_alpha};

type Cx<'a> = Context<'a, DataDialog>;

/// What the banner over the days says about an import or export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Status {
    Importing,
    Exporting,
    Imported(TypingImport),
    Exported(u64),
}

/// The days a page's content lists.
pub(super) fn days_of(content: &Content) -> Option<&[DayRow]> {
    match content {
        Content::Typing { days, .. } => days.as_deref(),
        _ => None,
    }
}

/// The widths of the table's columns after the box.
const KEYSTROKES_WIDTH: f32 = 120.;
const ACTIVE_WIDTH: f32 = 110.;

fn line() -> Div {
    div().flex().items_center().flex_shrink_0().text_size(TEXT_SM).line_height(LINE_SM)
}

/// The box column, the date column and the two number columns.
fn columns(check: AnyElement, date: AnyElement, keystrokes: AnyElement, active: AnyElement) -> Div {
    line()
        .py(space(1.5))
        .child(div().w(space(8.)).flex_shrink_0().px(space(2.)).child(check))
        .child(div().flex_1().min_w_0().px(space(2.)).child(date))
        .child(div().w(rem(KEYSTROKES_WIDTH)).flex().justify_end().px(space(2.)).child(keystrokes))
        .child(div().w(rem(ACTIVE_WIDTH)).flex().justify_end().px(space(2.)).child(active))
}

fn banner(status: &Status, unlock: &str, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let running = matches!(status, Status::Importing | Status::Exporting);
    let rejected = matches!(status, Status::Imported(import) if !import.rejected.is_empty());
    let mut lines: Vec<SharedString> = Vec::new();
    let count = |key: &str, count: u64, cx: &Cx| cx.t_args(key, &Args::new().with("count", count as f64));
    match status {
        Status::Importing => lines.push(cx.t("dataModal.typing.importStatus.importing")),
        Status::Exporting => lines.push(cx.t("dataModal.typing.importStatus.exporting")),
        Status::Exported(written) => {
            lines.push(count("dataModal.typing.importStatus.exported", *written, cx));
        }
        Status::Imported(import) => {
            lines.push(count("dataModal.typing.importStatus.imported", import.imported, cx));
            // One line for each reason, with how many files it rejected.
            let mut reasons: Vec<(&str, usize)> = Vec::new();
            for reason in &import.rejected {
                match reasons.iter_mut().find(|(have, _)| have == reason) {
                    Some((_, files)) => *files += 1,
                    None => reasons.push((reason, 1)),
                }
            }
            for (reason, files) in reasons {
                let key = format!("dataModal.typing.importStatus.reason.{reason}");
                let mut text = cx.t_args(&key, &Args::new().with("unlock", unlock)).to_string();
                // A reason without a text is shown as it is.
                if text == key {
                    text = reason.to_owned();
                }
                let times = if files > 1 { format!(" (\u{d7}{files})") } else { String::new() };
                lines.push(format!("\u{2022} {text}{times}").into());
            }
        }
    }
    let (border, fill, color) = if running {
        (palette.edge, palette.surface_dim, palette.content_secondary)
    } else if rejected {
        (with_alpha(palette.warning, 0.4), with_alpha(palette.warning, 0.1), palette.warning)
    } else {
        (with_alpha(palette.success, 0.4), with_alpha(palette.success, 0.1), palette.success)
    };
    let dismiss = (!running).then(|| {
        IconButton::new("typing-import-status-dismiss", crate::assets::IconName::X, cx.t("common.close"))
            .size(ICON_SM)
            .tone(IconButtonTone::Muted)
            .on_click(DataDialog::click(cx, |this, _, _| this.page.typing_status = None))
    });
    let said: SharedString = lines.iter().map(SharedString::as_ref).collect::<Vec<_>>().join(" ").into();
    div()
        .id("typing-import-status")
        .role(gpui_kit::Role::Status)
        .aria_label(said)
        .test_support()
        .flex()
        .flex_shrink_0()
        .items_start()
        .gap(space(2.))
        .mb(space(2.))
        .px(space(3.))
        .py(space(2.))
        .rounded(RADIUS)
        .border_rem(1.)
        .border_color(border)
        .bg(fill)
        .text_color(color)
        .text_size(TEXT_SM)
        .line_height(LINE_SM)
        .child(div().flex().flex_col().flex_1().min_w_0().gap(space(1.)).children(lines))
        .children(dismiss)
        .into_any_element()
}

fn row(this: &DataDialog, day: &DayRow, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let date = day.date.clone();
    let label = cx.t_args("dataModal.typing.selectRow", &Args::new().with("date", date.as_str()));
    let chosen = this.page.selected.contains(&date);
    let entity = cx.entity();
    let toggled = date.clone();
    let check = Checkbox::new(SharedString::from(format!("typing-select-{date}")), label, chosen)
        .hide_label()
        .native()
        .on_change(move |on, _, cx| {
            entity.update(cx, |this, cx| {
                this.page.selected.retain(|have| *have != toggled);
                if on {
                    this.page.selected.push(toggled.clone());
                }
                cx.notify();
            });
        })
        .into_any_element();
    let keystrokes = format_count(day.keystrokes);
    let active = format_active_ms(day.active_ms);
    let said = format!("{date} {keystrokes} {active}");
    let mono = cx.theme().mono_font_family.clone();
    columns(
        check,
        div().font_family(mono).text_color(palette.content).child(date.clone()).into_any_element(),
        div().text_color(palette.content).child(keystrokes).into_any_element(),
        div().text_color(palette.content_secondary).child(active).into_any_element(),
    )
    .id(SharedString::from(format!("typing-row-{date}")))
    .role(gpui_kit::Role::Label)
    .aria_label(SharedString::from(said))
    .test_support()
    .border_bottom_rem(1.)
    .border_color(with_alpha(palette.edge, 0.5))
    .into_any_element()
}

/// The count of days and keystrokes, and the table's headings.
fn head(this: &DataDialog, days: &[DayRow], zone: &str, cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let keystrokes: f64 = days.iter().map(|day| day.keystrokes).sum();
    let summary = cx.t_args(
        "dataModal.typing.summaryLine",
        &Args::new().with("days", days.len() as f64).with("keystrokes", format_count(keystrokes)),
    );
    let all = days.iter().all(|day| this.page.selected.contains(&day.date));
    let dates: Vec<String> = days.iter().map(|day| day.date.clone()).collect();
    let entity = cx.entity();
    let select_all = Checkbox::new("typing-select-all", cx.t("dataModal.typing.selectAll"), all)
        .hide_label()
        .native()
        .on_change(move |on, _, cx| {
            entity.update(cx, |this, cx| {
                this.page.selected = if on { dates.clone() } else { Vec::new() };
                cx.notify();
            });
        })
        .into_any_element();
    let heading = |text: SharedString| div().font_weight(FontWeight::MEDIUM).child(text).into_any_element();
    let headings = columns(
        select_all,
        heading(cx.t_args("dataModal.typing.colDateZone", &Args::new().with("zone", zone))),
        heading(cx.t("dataModal.typing.colKeystrokes")),
        heading(cx.t("dataModal.typing.colActiveMs")),
    )
    .border_bottom_rem(1.)
    .border_color(palette.edge)
    .text_color(palette.content_secondary);
    div()
        .flex()
        .flex_col()
        .child(
            with_text(text_sm().id("typing-summary"), summary)
                .py(space(2.))
                .text_color(palette.content_muted),
        )
        .child(headings)
        .into_any_element()
}

/// Deleting the chosen days or every day, each asked twice, and the import and
/// export of this computer's records.
fn footer(this: &DataDialog, uid: &str, hash: Option<&str>, days: &[DayRow], cx: &mut Cx) -> AnyElement {
    let palette = cx.palette();
    let busy = this.busy();
    let chosen = this.page.selected.len();
    let remote = hash.is_some();
    let (uid, hash) = (uid.to_owned(), hash.map(str::to_owned));
    let confirming = this.page.confirming_days || this.page.confirming_all;

    let mut left: Vec<AnyElement> = Vec::new();
    if !remote && !confirming {
        let import = Button::new("typing-import", cx.t("dataModal.typing.importLabel"))
            .disabled(busy)
            .on_click(DataDialog::click(cx, |this, _, cx| {
                this.page.typing_status = Some(Status::Importing);
                this.ask(DataRequest::ImportTyping, cx);
            }));
        let request = DataRequest::ExportTyping { uid: uid.clone(), dates: this.page.selected.clone() };
        let export = Button::new("typing-export", cx.t("dataModal.typing.exportLabel"))
            .disabled(busy || chosen == 0)
            .on_click(DataDialog::click(cx, move |this, _, cx| {
                this.page.typing_status = Some(Status::Exporting);
                this.ask(request.clone(), cx);
            }));
        left = vec![import.into_any_element(), export.into_any_element()];
    }

    let ask = |text: SharedString| text_sm().min_w_0().text_color(palette.danger).child(text);
    let confirm = |id: &'static str, request: DataRequest, cx: &mut Cx| {
        Button::new(id, cx.t("common.confirmDelete"))
            .variant(ButtonVariant::DangerOutline)
            .flex_shrink_0()
            .disabled(busy)
            .on_click(DataDialog::click(cx, move |this, _, cx| this.ask(request.clone(), cx)))
            .into_any_element()
    };
    let cancel = |id: &'static str, cx: &mut Cx| {
        Button::new(id, cx.t("common.cancel"))
            .flex_shrink_0()
            .disabled(busy)
            .on_click(DataDialog::click(cx, |this, _, _| {
                this.page.confirming_days = false;
                this.page.confirming_all = false;
            }))
            .into_any_element()
    };
    let right: Vec<AnyElement> = if this.page.confirming_days {
        let key = if remote {
            "dataModal.typing.confirmDeleteSelectedDevice"
        } else {
            "dataModal.typing.confirmDeleteSelected"
        };
        let question = cx.t_args(key, &Args::new().with("count", chosen as f64));
        let request = DataRequest::DeleteTypingDays { uid, hash, dates: this.page.selected.clone() };
        vec![
            ask(question).into_any_element(),
            confirm("typing-delete-selected-confirm", request, cx),
            cancel("typing-delete-selected-cancel", cx),
        ]
    } else if this.page.confirming_all {
        let key = if remote {
            "dataModal.typing.confirmDeleteAllDevice"
        } else {
            "dataModal.typing.confirmDeleteAll"
        };
        let question = cx.t(key);
        vec![
            ask(question).into_any_element(),
            confirm("typing-delete-all-confirm", DataRequest::DeleteAllTyping { uid, hash }, cx),
            cancel("typing-delete-all-cancel", cx),
        ]
    } else {
        let label = cx.t_args("dataModal.typing.deleteSelected", &Args::new().with("count", chosen as f64));
        let selected = Button::new("typing-delete-selected", label)
            .variant(ButtonVariant::DangerOutline)
            .disabled(chosen == 0 || busy)
            .on_click(DataDialog::click(cx, |this, _, _| this.page.confirming_days = true));
        let every = Button::new("typing-delete-all", cx.t("dataModal.typing.deleteAll"))
            .variant(ButtonVariant::DangerOutline)
            .disabled(days.is_empty() || busy)
            .on_click(DataDialog::click(cx, |this, _, _| this.page.confirming_all = true));
        vec![selected.into_any_element(), every.into_any_element()]
    };
    let error = this.page.error.as_ref().map(|error| {
        with_text(text_xs().id("typing-error"), cx.t(error))
            .test_support()
            .mb(space(2.))
            .text_color(palette.danger)
    });
    div()
        .flex()
        .flex_col()
        .pt(space(3.))
        .border_top_rem(1.)
        .border_color(palette.edge)
        .children(error)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(space(2.))
                .child(div().flex().items_center().gap(space(2.)).children(left))
                .child(div().flex().flex_wrap().min_w_0().items_center().gap(space(2.)).children(right)),
        )
        .into_any_element()
}

pub(super) fn view(this: &DataDialog, uid: &str, hash: Option<&String>, cx: &mut Cx) -> Shown {
    let palette = cx.palette();
    let hash = hash.map(String::as_str);
    let read = match &this.props.content {
        Content::Typing { uid: have, hash: of, days: Some(days), zone, unlock }
            if have == uid && of.as_deref() == hash =>
        {
            Some((days, zone, unlock))
        }
        _ => None,
    };
    let Some((days, zone, unlock)) = read else {
        let loading = with_text(text_sm().id("typing-loading"), cx.t("common.loading"))
            .test_support()
            .py(space(4.))
            .text_color(palette.content_muted);
        return Shown::from(div().flex().justify_center().child(loading).into_any_element());
    };
    let status = this.page.typing_status.clone().map(|status| banner(&status, unlock, cx));
    let footer = footer(this, uid, hash, days, cx);
    if days.is_empty() {
        let empty = with_text(text_sm().id("typing-empty"), cx.t("dataModal.typing.noItems"))
            .test_support()
            .py(space(4.))
            .text_color(palette.content_muted);
        return Shown {
            head: status,
            body: Some(div().flex().justify_center().child(empty).into_any_element()),
            footer: Some(footer),
        };
    }
    let table = head(this, days, zone, cx);
    let rows: Vec<AnyElement> = days.iter().map(|day| row(this, day, cx)).collect();
    Shown {
        head: Some(div().flex().flex_col().children(status).child(table).into_any_element()),
        body: Some(
            div().id("typing-list").test_support().flex().flex_col().children(rows).into_any_element(),
        ),
        footer: Some(footer),
    }
}
