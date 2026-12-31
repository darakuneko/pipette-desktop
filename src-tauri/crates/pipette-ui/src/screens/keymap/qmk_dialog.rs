// SPDX-License-Identifier: GPL-2.0-or-later
//! The dialog of one QMK settings tab (QmkSettingsModal.tsx,
//! QmkSettings.tsx): each setting the keyboard has is read when it opens,
//! Save writes what changed one setting after another, and Reset puts back the
//! firmware's defaults, or a file's values as it was opened. Its writes go to
//! the connection it was opened on only.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, EventEmitter, FontWeight, IntoElement, Render, Role, SharedString,
    Subscription, Task, TestSupportExt as _, Window, div,
};
use pipette_keyboard_data::qmk_settings::{QmkFieldKind, QmkSettingsField, QmkSettingsTab};
use pipette_session::{SessionHandle, Snapshot};

use crate::assets::IconName;
use crate::components::{
    Button, ButtonVariant, Checkbox, ConfirmAction, ConfirmButton, IconButton, Modal, NumberEvent,
    NumberInput, NumberState, new_number_state,
};
use crate::i18n::{Args, Translate as _};
use crate::metrics::{LINE_LG, LINE_SM, LINE_XS, MODAL_MD, TEXT_LG, TEXT_SM, TEXT_XS, space};
use crate::state::app_state;
use crate::state::qmk_form::QmkForm;
use crate::theme::ActivePalette as _;

/// How long "Saved" stays.
const SAVED_FLASH: Duration = Duration::from_secs(2);

/// The dialog asks to be closed.
pub(super) struct Closed;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Idle,
    Saving,
    Resetting,
    Saved,
    Failed,
}

/// Where the dialog's commands go: the connection it was opened on.
#[derive(Clone)]
struct Connection {
    session: SessionHandle,
    snapshot: Arc<Snapshot>,
}

impl Connection {
    /// Reads every setting of `qsids`, one after another; `None` for one that
    /// could not be read.
    async fn read(&self, qsids: Vec<u16>) -> Vec<(u16, Option<Vec<u8>>)> {
        let mut read = Vec::with_capacity(qsids.len());
        for qsid in qsids {
            let ticket = self.session.on(&self.snapshot).read_qmk_setting(qsid);
            let data = match ticket.await {
                Ok(Ok(data)) => Some(data),
                Ok(Err(err)) => {
                    log::warn!("The QMK setting {qsid} could not be read: {err}");
                    None
                }
                Err(_) => None,
            };
            read.push((qsid, data));
        }
        read
    }
}

/// The dialog's title of each tab.
fn title_key(tab: &str) -> &'static str {
    match tab {
        "Tap-Hold" => "editor.keymap.tapHoldSettings",
        "Mouse keys" => "editor.keymap.mouseKeysSettings",
        "Magic" => "editor.keymap.magicSettings",
        "Grave Escape" => "editor.keymap.graveEscapeSettings",
        "Auto Shift" => "editor.keymap.autoShiftSettings",
        "One Shot Keys" => "editor.keymap.oneShotKeysSettings",
        _ => "editor.keymap.comboSettings",
    }
}

pub(super) struct QmkDialog {
    connection: Connection,
    tab: &'static QmkSettingsTab,
    /// The tab's settings the keyboard has.
    qsids: Vec<u16>,
    form: QmkForm,
    numbers: BTreeMap<u16, (Entity<NumberState>, Subscription)>,
    loading: bool,
    status: Status,
    saved_flash: Option<Task<()>>,
    reset: ConfirmAction,
    revert: ConfirmAction,
}

impl EventEmitter<Closed> for QmkDialog {}

impl QmkDialog {
    pub(super) fn new(
        tab: &'static QmkSettingsTab,
        snapshot: Arc<Snapshot>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let supported =
            snapshot.keyboard.as_ref().map(|k| k.data.supported_qsids.clone()).unwrap_or_default();
        let mut qsids: Vec<u16> =
            tab.fields.iter().map(|f| f.qsid).filter(|&q| supported.contains(&f64::from(q))).collect();
        qsids.dedup();
        let session = app_state(cx).session.read(cx).handle().clone();
        let mut this = Self {
            connection: Connection { session, snapshot },
            tab,
            qsids,
            form: QmkForm::default(),
            numbers: BTreeMap::new(),
            loading: true,
            status: Status::Idle,
            saved_flash: None,
            reset: ConfirmAction::default(),
            revert: ConfirmAction::default(),
        };
        this.load(window, cx);
        this
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (connection, qsids) = (self.connection.clone(), self.qsids.clone());
        cx.spawn_in(window, async move |this, cx| {
            let read = connection.read(qsids).await;
            let _ = this.update_in(cx, |this, window, cx| this.loaded(read, window, cx));
        })
        .detach();
    }

    fn loaded(&mut self, read: Vec<(u16, Option<Vec<u8>>)>, window: &mut Window, cx: &mut Context<Self>) {
        for (qsid, data) in read {
            self.form.set_read(qsid, data.as_deref());
        }
        self.loading = false;
        if self.status == Status::Resetting {
            self.status = Status::Idle;
        }
        self.show_values(window, cx);
    }

    /// Brings the number fields in line with the form.
    fn show_values(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for field in self.tab.fields.iter().filter(|f| f.kind == QmkFieldKind::Integer) {
            let Some(value) = self.form.value(field.qsid) else {
                self.numbers.remove(&field.qsid);
                continue;
            };
            let value = i64::from(value);
            if let Some((state, _)) = self.numbers.get(&field.qsid) {
                state.update(cx, |state, cx| state.set_value(value, window, cx));
                continue;
            }
            let min = i64::from(field.min.unwrap_or(0));
            let max = i64::from(field.max.unwrap_or(u32::MAX)).max(min);
            let state = new_number_state(window, cx, value, min..=max);
            let typed = cx.subscribe(&state, move |this: &mut Self, state, event: &NumberEvent, cx| {
                // As `parseInt(value) || 0`, then kept in range.
                let value = match *event {
                    NumberEvent::Edit(value) => value.unwrap_or(0),
                    NumberEvent::Commit(_) => state.read(cx).value(),
                };
                this.typed(field, value, cx);
            });
            self.numbers.insert(field.qsid, (state, typed));
        }
        cx.notify();
    }

    fn typed(&mut self, field: &QmkSettingsField, value: i64, cx: &mut Context<Self>) {
        self.clear_failure();
        self.form.set_number(field, value);
        cx.notify();
    }

    fn clear_failure(&mut self) {
        if self.status == Status::Failed {
            self.status = Status::Idle;
        }
    }

    fn busy(&self) -> bool {
        matches!(self.status, Status::Saving | Status::Resetting)
    }

    /// Writes the changed settings in order, and stops at the first that
    /// fails. Closing the dialog does not stop the writes.
    fn save(&mut self, cx: &mut Context<Self>) {
        if self.busy() || !self.form.has_changes() {
            return;
        }
        self.status = Status::Saving;
        self.saved_flash = None;
        let connection = self.connection.clone();
        let changes: Vec<_> =
            self.form.changes().into_iter().map(|(qsid, data)| (qsid, data, self.form.mask(qsid))).collect();
        cx.spawn(async move |this, cx| {
            let mut failed = false;
            for (qsid, data, mask) in changes {
                let on = connection.session.on(&connection.snapshot);
                match on.change_qmk_setting(qsid, data.clone(), mask).await {
                    Ok(Ok(now)) => {
                        let _ = this.update(cx, |this, _| this.form.written(qsid, &data, &now));
                    }
                    Ok(Err(err)) => {
                        log::error!("The QMK setting {qsid} could not be saved: {err}");
                        failed = true;
                        break;
                    }
                    Err(_) => {
                        failed = true;
                        break;
                    }
                }
            }
            let _ = this.update(cx, |this, cx| this.save_done(failed, cx));
        })
        .detach();
        cx.notify();
    }

    fn save_done(&mut self, failed: bool, cx: &mut Context<Self>) {
        if failed {
            self.status = Status::Failed;
        } else {
            self.status = Status::Saved;
            self.saved_flash = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SAVED_FLASH).await;
                let _ = this.update(cx, |this, cx| {
                    if this.status == Status::Saved {
                        this.status = Status::Idle;
                        cx.notify();
                    }
                });
            }));
        }
        cx.notify();
    }

    fn press_reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.revert.reset();
        if !self.reset.trigger() {
            cx.notify();
            return;
        }
        self.status = Status::Resetting;
        self.saved_flash = None;
        let (connection, qsids) = (self.connection.clone(), self.qsids.clone());
        cx.spawn_in(window, async move |this, cx| {
            let ticket = connection.session.on(&connection.snapshot).reset_qmk_settings();
            let reset = ticket.await;
            let failed = !matches!(reset, Ok(Ok(())));
            if let Ok(Err(err)) = &reset {
                log::error!("The QMK settings could not be reset: {err}");
            }
            // Read again either way: a reset that failed may have changed some.
            let read = connection.read(qsids).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.loaded(read, window, cx);
                if failed {
                    this.status = Status::Failed;
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn press_revert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reset.reset();
        if self.revert.trigger() {
            self.clear_failure();
            self.form.revert();
            self.show_values(window, cx);
        }
        cx.notify();
    }

    fn field(&self, index: usize, field: &'static QmkSettingsField, cx: &mut Context<Self>) -> AnyElement {
        let label = cx.t_args(&field.i18n_key(), &Args::new().with("defaultValue", field.title));
        let id = SharedString::from(format!("qmk-field-{}-{index}", field.qsid));
        let control = match field.kind {
            QmkFieldKind::Boolean => self.form.is_on(field).map(|on| {
                Checkbox::new(id.clone(), label.clone(), on)
                    .hide_label()
                    .on_change({
                        let this = cx.entity().downgrade();
                        move |on, _, cx| {
                            this.update(cx, |this, cx| {
                                this.clear_failure();
                                this.form.set_on(field, on);
                                cx.notify();
                            })
                            .ok();
                        }
                    })
                    .into_any_element()
            }),
            QmkFieldKind::Integer => self.numbers.get(&field.qsid).map(|(state, _)| {
                NumberInput::new(id.clone(), state, label.clone())
                    .width(space(28.))
                    .align_start()
                    .into_any_element()
            }),
        };
        let control = control.unwrap_or_else(|| {
            let text = cx.t("editor.keymap.qmkSettingsUnknown");
            div()
                .id(id)
                .role(Role::Status)
                .aria_label(text.clone())
                .text_size(TEXT_XS)
                .line_height(LINE_XS)
                .text_color(cx.palette().content_muted)
                .child(text)
                .test_support()
                .into_any_element()
        });
        div()
            .flex()
            .items_start()
            .gap(space(3.))
            .child(
                div().flex_1().min_w_0().pt(space(1.)).text_size(TEXT_SM).line_height(LINE_SM).child(label),
            )
            .child(div().flex_shrink_0().child(control))
            .into_any_element()
    }

    fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let status = match self.status {
            Status::Saving => Some(("common.saving", palette.content_muted, FontWeight::NORMAL)),
            Status::Saved => Some(("common.saved", palette.success, FontWeight::MEDIUM)),
            Status::Failed => {
                Some(("editor.keymap.qmkSettingsSaveFailed", palette.danger, FontWeight::MEDIUM))
            }
            Status::Idle | Status::Resetting => None,
        };
        let status = status.map(|(key, color, weight)| {
            let text = cx.t(key);
            div()
                .id("qmk-save-status")
                .role(Role::Status)
                .aria_label(text.clone())
                .text_color(color)
                .font_weight(weight)
                .child(text)
                .test_support()
        });
        let busy = self.busy();
        let (reset, revert) = (cx.entity(), cx.entity());
        let save = cx.listener(|this, _, _, cx| this.save(cx));
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(space(2.))
            .pt(space(2.))
            .child(div().min_w_0().text_size(TEXT_XS).line_height(LINE_XS).children(status))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .gap(space(2.))
                    .child(
                        ConfirmButton::new(
                            "qmk-reset",
                            cx.t("common.reset"),
                            cx.t("common.confirmReset"),
                            self.reset.confirming,
                        )
                        .disabled(busy)
                        .on_click(move |_, window, cx| {
                            reset.update(cx, |this, cx| this.press_reset(window, cx));
                        }),
                    )
                    .child(
                        ConfirmButton::new(
                            "qmk-revert",
                            cx.t("common.revert"),
                            cx.t("common.confirmRevert"),
                            self.revert.confirming,
                        )
                        .disabled(busy)
                        .on_click(move |_, window, cx| {
                            revert.update(cx, |this, cx| this.press_revert(window, cx));
                        }),
                    )
                    .child(
                        Button::new("qmk-save", cx.t("common.save"))
                            .variant(ButtonVariant::Primary)
                            .disabled(busy || !self.form.has_changes())
                            .on_click(save),
                    ),
            )
    }
}

fn close(this: &gpui_kit::WeakEntity<QmkDialog>, cx: &mut App) {
    this.update(cx, |_, cx| cx.emit(Closed)).ok();
}

impl Render for QmkDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = cx.t(title_key(self.tab.name));
        let this = cx.entity().downgrade();
        let dismiss = this.clone();
        let header = div()
            .mb(space(4.))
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
            .child(
                IconButton::new("qmk-settings-close", IconName::X, cx.t("common.close"))
                    .on_click(move |_, _, cx| close(&this, cx)),
            );
        let body = if self.loading {
            let text = cx.t("common.loading");
            div().p(space(4.)).text_color(cx.palette().content_muted).child(text).into_any_element()
        } else {
            let fields: Vec<_> = self
                .tab
                .fields
                .iter()
                .enumerate()
                .filter(|(_, f)| self.qsids.contains(&f.qsid))
                .map(|(i, f)| self.field(i, f, cx))
                .collect();
            let footer = self.footer(cx);
            div()
                .id("editor-qmk-settings")
                .test_support()
                .flex()
                .flex_col()
                .gap(space(3.))
                .child(div().flex().flex_col().gap(space(3.)).children(fields))
                .child(footer)
                .into_any_element()
        };
        Modal::new("qmk-settings", title)
            .plain()
            .width(MODAL_MD)
            .p(space(6.))
            .on_close(move |_, cx| close(&dismiss, cx))
            .child(header)
            .child(body)
    }
}
