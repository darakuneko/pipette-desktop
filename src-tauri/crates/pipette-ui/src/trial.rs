// SPDX-License-Identifier: GPL-2.0-or-later
//! A trial window that reads the keymap of the first listed keyboard through
//! `pipette-hid`, with a text input under it.

use std::sync::Arc;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use pipette_hid::{HidService, VirtualDeviceMode};

use crate::components::{Button, ButtonVariant, RemStyled as _, TextInput, new_input_state};
use crate::metrics::{KEY_SIZE, RADIUS_MD, TEXT_XS, space};
use crate::shell::WindowShell;
use crate::theme::ActivePalette as _;

const ROWS: usize = 5;
const COLS: usize = 14;

pub struct Trial {
    hid: Arc<HidService>,
    title: String,
    keys: Vec<u16>,
    status: String,
    input: Entity<InputState>,
    typed: String,
    _subscription: Subscription,
}

fn read_keymap(hid: &HidService) -> Result<(String, Vec<u16>), String> {
    let device = hid.list_devices().map_err(|e| e.to_string())?.into_iter().next().ok_or("no keyboard")?;
    hid.open_device(device.vendor_id, device.product_id).map_err(|e| e.to_string())?;
    let total = ROWS * COLS * 2;
    let mut bytes = Vec::with_capacity(total);
    while bytes.len() < total {
        let size = (total - bytes.len()).min(28);
        let offset = bytes.len() as u16;
        let request = [0x12, (offset >> 8) as u8, offset as u8, size as u8];
        let reply = hid.send_receive(&request).map_err(|e| e.to_string())?;
        bytes.extend_from_slice(&reply[4..4 + size]);
    }
    let keys = bytes.as_chunks::<2>().0.iter().map(|b| u16::from_be_bytes(*b)).collect();
    Ok((device.product_name, keys))
}

impl Trial {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = new_input_state(window, cx);
        let subscription = cx.subscribe(&input, |this, state, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.typed = state.read(cx).value().to_string();
                cx.notify();
            }
        });
        Self {
            hid: Arc::new(HidService::new(VirtualDeviceMode::from_env())),
            title: "Not connected".into(),
            keys: Vec::new(),
            status: String::new(),
            input,
            typed: String::new(),
            _subscription: subscription,
        }
    }

    pub fn connect(&mut self, cx: &mut Context<Self>) {
        let hid = self.hid.clone();
        let read = cx.background_spawn(async move { read_keymap(&hid) });
        cx.spawn(async move |this, cx| {
            let result = read.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok((name, keys)) => {
                        this.status = format!("{} keys read", keys.len());
                        this.title = name;
                        this.keys = keys;
                    }
                    Err(err) => this.status = err,
                }
                println!("{}: {}", this.title, this.status);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl Render for Trial {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.palette();
        let entity = cx.entity();
        let rows = self.keys.chunks(COLS).map(|row| {
            div().flex().gap(space(1.)).children(row.iter().map(|code| {
                div()
                    .size(KEY_SIZE)
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(RADIUS_MD)
                    .border_rem(1.)
                    .border_color(palette.key_border)
                    .bg(palette.key_bg)
                    .text_color(palette.key_label)
                    .text_size(TEXT_XS)
                    .child(format!("{code:04X}"))
            }))
        });
        WindowShell::new(crate::app::APP_TITLE).child(
            div()
                .p(space(4.))
                .flex()
                .flex_col()
                .items_start()
                .gap(space(2.))
                .child(format!("{} {}", self.title, self.status))
                .child(
                    Button::new("connect", "Connect")
                        .variant(ButtonVariant::Primary)
                        .on_click(move |_, _, cx| entity.update(cx, |this, cx| this.connect(cx))),
                )
                .children(rows)
                .child(
                    div().w(space(64.)).child(
                        TextInput::new("trial-input", &self.input, "Type here").placeholder("Type here"),
                    ),
                )
                .child(format!("入力: {}", self.typed)),
        )
    }
}
