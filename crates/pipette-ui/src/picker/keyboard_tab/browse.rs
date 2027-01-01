// SPDX-License-Identifier: GPL-2.0-or-later
//! The lists to choose another keyboard from: connected devices and saved
//! keymaps.

use super::*;

impl KeyboardTab {
    pub(super) fn list_row(
        id: SharedString,
        name: SharedString,
        cx: &App,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let palette = cx.palette();
        let hover = palette.surface_dim;
        let accent = palette.accent;
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(name)
            .tab_index(0)
            .cursor_pointer()
            .flex()
            .flex_shrink_0()
            .w_full()
            .items_center()
            .justify_between()
            .rounded(RADIUS_LG)
            .border_rem(1.)
            .border_color(palette.edge)
            .px(space(3.))
            .py(space(2.))
            .text_size(TEXT_SM)
            .line_height(LINE_SM)
            .hover(move |style| style.bg(hover))
            .focus(|style| style.border_color(accent))
    }

    pub(super) fn note(text: SharedString, cx: &App) -> AnyElement {
        div()
            .py(space(4.))
            .text_center()
            .text_color(cx.palette().content_muted)
            .child(text)
            .into_any_element()
    }

    pub(super) fn row_name(name: SharedString, cx: &App) -> gpui_kit::Div {
        div()
            .min_w_0()
            .truncate()
            .font_weight(FontWeight::MEDIUM)
            .text_color(cx.palette().content)
            .child(name)
    }

    pub(super) fn chevron(cx: &App) -> gpui_kit::Div {
        div()
            .flex_none()
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .text_color(cx.palette().content_muted)
            .child("\u{203a}")
    }

    pub(super) fn browse_frame(
        heading: Option<AnyElement>,
        rows: Vec<AnyElement>,
        footer: Option<AnyElement>,
    ) -> gpui_kit::Div {
        div()
            .w_full()
            .max_w(rem(448.))
            .flex()
            .flex_col()
            .px(space(3.))
            .py(space(3.))
            .text_size(TEXT_XS)
            .line_height(LINE_XS)
            .child(
                div()
                    .id("picker-browse-list")
                    .test_support()
                    .h(rem(340.))
                    .flex()
                    .flex_col()
                    .gap(space(1.5))
                    .overflow_y_scroll()
                    .pb(space(2.))
                    .pr(space(1.))
                    .children(heading)
                    .children(rows),
            )
            .children(footer)
    }

    pub(super) fn heading(text: SharedString, cx: &App) -> AnyElement {
        div().mb(space(1.)).text_color(cx.palette().content_secondary).child(text).into_any_element()
    }

    pub(super) fn device_list(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let palette = cx.palette();
        let rows = match self.props.probe {
            Probe::Probing => vec![Self::note(cx.t("editor.keymap.pickerProbing"), cx)],
            Probe::Error => vec![
                div()
                    .py(space(4.))
                    .text_center()
                    .text_color(palette.danger)
                    .child(cx.t("editor.keymap.pickerProbeError"))
                    .into_any_element(),
            ],
            Probe::Idle if self.props.devices.is_empty() => {
                vec![Self::note(cx.t("editor.keymap.pickerNoDevices"), cx)]
            }
            Probe::Idle => self
                .props
                .devices
                .iter()
                .map(|device| {
                    let id = device.id.clone();
                    let row_id = SharedString::from(format!("picker-device-{id}"));
                    Self::list_row(row_id, device.name.clone(), cx)
                        .when(device.connected, |this| {
                            this.border_color(with_alpha(palette.accent, 0.4))
                                .bg(with_alpha(palette.accent, 0.05))
                        })
                        .child(Self::row_name(device.name.clone(), cx))
                        .child(Self::chevron(cx))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.select_device(id.clone(), window, cx);
                        }))
                        .test_support()
                        .into_any_element()
                })
                .collect(),
        };
        let heading = Self::heading(cx.t("editor.keymap.pickerCurrentState"), cx);
        // The room the file list's button takes, so that both lists sit at
        // the same height.
        let footer = div().mt(space(2.)).h(rem(34.)).into_any_element();
        Self::browse_frame(Some(heading), rows, Some(footer))
    }

    pub(super) fn file_list(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let palette = cx.palette();
        let mut rows = Vec::new();
        if let Some(error) = self.props.load_error.clone() {
            let this = cx.entity().downgrade();
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(space(2.))
                    .rounded(RADIUS_LG)
                    .bg(with_alpha(palette.danger, 0.1))
                    .px(space(3.))
                    .py(space(2.))
                    .text_color(palette.danger)
                    .child(
                        div()
                            .id("picker-load-error")
                            .test_support()
                            .role(Role::Alert)
                            .aria_label(error.clone())
                            .child(error),
                    )
                    .child(
                        IconButton::new("picker-load-error-dismiss", IconName::X, cx.t("common.close"))
                            .size(ICON_SM)
                            .on_click(move |_, _, cx| {
                                cx.stop_propagation();
                                this.update(cx, |_, cx| cx.emit(KeyboardTabEvent::DismissError)).ok();
                            }),
                    )
                    .into_any_element(),
            );
        }
        if self.stored.is_none() {
            rows.push(Self::heading(cx.t("editor.keymap.pickerSavedFiles"), cx));
            if self.props.stored.is_empty() {
                rows.push(Self::note(cx.t("editor.keymap.pickerNoSavedFiles"), cx));
            }
            for keyboard in self.props.stored.iter() {
                let uid = keyboard.uid.clone();
                let id = SharedString::from(format!("picker-stored-{uid}"));
                rows.push(
                    Self::list_row(id, keyboard.name.clone(), cx)
                        .child(Self::row_name(keyboard.name.clone(), cx))
                        .child(Self::chevron(cx))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.stored = Some(uid.clone());
                            cx.emit(KeyboardTabEvent::OpenStored(uid.clone()));
                            cx.notify();
                        }))
                        .test_support()
                        .into_any_element(),
                );
            }
        } else {
            let back = SharedString::from(format!("\u{2190} {}", cx.t("common.back")));
            rows.push(
                div()
                    .id("picker-stored-back")
                    .role(Role::Button)
                    .aria_label(back.clone())
                    .tab_index(0)
                    .cursor_pointer()
                    .mb(space(2.))
                    .flex_none()
                    .text_color(palette.content_secondary)
                    .child(back)
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.stored = None;
                        cx.emit(KeyboardTabEvent::CloseStored);
                        cx.notify();
                    }))
                    .test_support()
                    .into_any_element(),
            );
            if self.props.entries.is_empty() {
                rows.push(Self::note(cx.t("editor.keymap.pickerNoEntries"), cx));
            }
            for entry in self.props.entries.iter() {
                let entry_id = entry.id.clone();
                let id = SharedString::from(format!("picker-entry-{entry_id}"));
                rows.push(
                    Self::list_row(id, entry.label.clone(), cx)
                        .flex_col()
                        .items_start()
                        .child(Self::row_name(entry.label.clone(), cx))
                        .child(
                            div()
                                .text_size(TEXT_XS)
                                .line_height(LINE_XS)
                                .text_color(palette.content_muted)
                                .child(entry.saved_at.clone()),
                        )
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.stop_propagation();
                            cx.emit(KeyboardTabEvent::LoadEntry(entry_id.clone()));
                        }))
                        .test_support()
                        .into_any_element(),
                );
            }
        }
        let load = cx.t("editor.keymap.pickerLoadFile");
        let (hover, content) = (palette.surface_dim, palette.content);
        let footer = div()
            .id("picker-load-file")
            .role(Role::Button)
            .aria_label(load.clone())
            .tab_index(0)
            .cursor_pointer()
            .mt(space(2.))
            .rounded(RADIUS_LG)
            .border_rem(1.)
            .border_dashed()
            .border_color(palette.edge)
            .px(space(3.))
            .py(space(2.))
            .text_center()
            .text_color(palette.content_muted)
            .hover(move |style| style.bg(hover).text_color(content))
            .child(load)
            .on_click(cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
                cx.emit(KeyboardTabEvent::LoadFile);
            }))
            .test_support()
            .into_any_element();
        Self::browse_frame(None, rows, Some(footer))
    }
}
