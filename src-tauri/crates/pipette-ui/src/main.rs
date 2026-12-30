// SPDX-License-Identifier: GPL-2.0-or-later
//! Feasibility trial: a GPUI window that reads the keymap of the first
//! listed keyboard through `pipette-hid`, with a text input under it.

use std::sync::Arc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::*;
use pipette_hid::{HidService, VirtualDeviceMode};

const ROWS: usize = 5;
const COLS: usize = 14;

struct Trial {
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
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Type here"));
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

    fn connect(&mut self, cx: &mut Context<Self>) {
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
        let rows = self.keys.chunks(COLS).map(|row| {
            div().flex().gap_1().children(row.iter().map(|code| {
                div()
                    .size(px(44.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(0xd8dce6))
                    .bg(rgb(0xffffff))
                    .text_xs()
                    .child(format!("{code:04X}"))
            }))
        });
        div()
            .size_full()
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .bg(rgb(0xf5f6f8))
            .text_color(rgb(0x1a1d27))
            .child(format!("{} {}", self.title, self.status))
            .child(
                Button::new("connect")
                    .primary()
                    .label("Connect")
                    .on_click(cx.listener(|this, _, _, cx| this.connect(cx))),
            )
            .children(rows)
            .child(Input::new(&self.input))
            .child(format!("入力: {}", self.typed))
    }
}

fn main() {
    let autoconnect = std::env::var_os("TRIAL_AUTOCONNECT").is_some();
    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(move |cx| {
        gpui_kit::init(cx);
        gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            cx.new(|cx| {
                let mut trial = Trial::new(window, cx);
                if autoconnect {
                    trial.connect(cx);
                }
                trial
            })
        })
        .detach_and_log_err(cx);
    });
}
