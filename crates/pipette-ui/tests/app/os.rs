// SPDX-License-Identifier: GPL-2.0-or-later
//! A tray and a sign-in entry that only take note of what the app asks, so no
//! test touches the desktop.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use pipette_ui::state::Inbound;
use pipette_ui::state::os::{OsHooks, TrayEvent, TrayPort};
use pipette_ui::state::tray::status::TrayStatus;
use tokio::sync::mpsc::UnboundedSender;

/// What the fake tray says when it is put up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Answer {
    #[default]
    Shown,
    /// No host draws icons.
    NoHost,
    /// Nothing at all.
    Silent,
}

#[derive(Default)]
pub struct Asked {
    pub answer: Cell<Answer>,
    /// The generation of every showing.
    pub shown: RefCell<Vec<u64>>,
    pub updates: RefCell<Vec<TrayStatus>>,
    pub removed: Cell<usize>,
    pub autostart: RefCell<Vec<bool>>,
    /// The window shown (`true`) and hidden, in turn.
    pub visible: RefCell<Vec<bool>>,
    /// What the system is to refuse of the window: showing it (`true`) or
    /// hiding it.
    pub refused: Cell<Option<bool>>,
    /// The system's setting for less motion.
    pub less_motion: Cell<Option<bool>>,
}

impl Asked {
    pub fn last(&self) -> TrayStatus {
        self.updates.borrow().last().cloned().unwrap_or_default()
    }

    pub fn generation(&self) -> u64 {
        *self.shown.borrow().last().expect("the tray was put up")
    }
}

struct FakeTray {
    asked: Rc<Asked>,
    inbound: UnboundedSender<Inbound>,
}

impl TrayPort for FakeTray {
    fn show(&mut self, generation: u64, status: &TrayStatus) {
        self.asked.shown.borrow_mut().push(generation);
        self.asked.updates.borrow_mut().push(status.clone());
        let event = match self.asked.answer.get() {
            Answer::Shown => TrayEvent::Shown { generation },
            Answer::NoHost => TrayEvent::Unavailable { generation, reason: "no host".to_owned() },
            Answer::Silent => return,
        };
        self.inbound.send(Inbound::Tray(event)).unwrap();
    }

    fn update(&mut self, status: &TrayStatus) {
        self.asked.updates.borrow_mut().push(status.clone());
    }

    fn remove(&mut self) {
        self.asked.removed.set(self.asked.removed.get() + 1);
    }
}

pub fn hooks(asked: &Rc<Asked>, inbound: UnboundedSender<Inbound>) -> OsHooks {
    let autostart = Rc::clone(asked);
    let visibility = Rc::clone(asked);
    let motion = Rc::clone(asked);
    OsHooks {
        tray: Box::new(FakeTray { asked: Rc::clone(asked), inbound }),
        autostart: Box::new(move |enabled| autostart.autostart.borrow_mut().push(enabled)),
        visibility: Rc::new(move |_| {
            let asked = Rc::clone(&visibility);
            Some(Box::new(move |shown| {
                asked.visible.borrow_mut().push(shown);
                asked.refused.get() != Some(shown)
            }))
        }),
        // As on macOS, so that the tests go through it.
        leaves_full_screen_to_hide: true,
        reduced_motion: Rc::new(move || Box::pin(std::future::ready(motion.less_motion.get()))),
    }
}
