// SPDX-License-Identifier: GPL-2.0-or-later
//! Recording a macro from the computer's keyboard. While it runs the dialog
//! takes every key. It stops at the Stop button, when another dialog opens over
//! this one, and with the dialog. Keys held when the window loses the focus are
//! closed there, as their releases go elsewhere.

use gpui_kit::{
    Context, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, ModifiersChangedEvent, Subscription, Window,
};

use super::MacroDialog;
use crate::components::modal_count;
use crate::editors::macros::recorder::{Recorder, key_name};

pub(super) struct Recording {
    recorder: Recorder,
    /// The modifiers held, which report no key presses of their own.
    modifiers: Modifiers,
    /// Whether Caps Lock is on; unset until it is told again after the window
    /// was away.
    capslock: Option<bool>,
    /// The dialogs open when it started.
    modals: usize,
    _keys: Subscription,
}

/// Each modifier: whether it is held, its GPUI name and its
/// `KeyboardEvent.key` name.
fn named(modifiers: Modifiers) -> [(bool, &'static str, &'static str); 4] {
    [
        (modifiers.shift, "shift", "Shift"),
        (modifiers.control, "control", "Control"),
        (modifiers.alt, "alt", "Alt"),
        (modifiers.platform, "platform", "Meta"),
    ]
}

impl MacroDialog {
    pub fn recording(&self) -> bool {
        self.recording.is_some()
    }

    pub(super) fn start_recording(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.recording.is_some() || self.editor.locked() || self.editor.selected().is_some() {
            return;
        }
        let this = cx.weak_entity();
        let window_id = window.window_handle().window_id();
        // Before any key binding or control sees the key.
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle().window_id() == window_id {
                this.update(cx, |this, cx| this.record_down(&event.keystroke, window, cx)).ok();
            }
        });
        self.recording = Some(Recording {
            recorder: Recorder::default(),
            modifiers: window.modifiers(),
            capslock: Some(window.capslock().on),
            modals: modal_count(window, cx),
            _keys: keys,
        });
        // The releases reach the dialog only while the focus is in it.
        window.focus(&self.focus, cx);
        self.after_change(window, cx);
    }

    /// Ends the recording and adds what was recorded.
    pub(super) fn stop_recording(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(recording) = self.recording.take() else { return };
        let now = cx.background_executor().now();
        let actions = recording.recorder.finish(&self.props.picker.table, now);
        self.editor.append(actions);
        self.after_change(window, cx);
    }

    /// Stops when the dialog no longer has the keyboard to itself.
    pub(super) fn check_recording(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let covered =
            self.recording.as_ref().is_some_and(|recording| modal_count(window, cx) > recording.modals);
        if covered {
            self.stop_recording(window, cx);
        }
    }

    /// The window gained or lost the focus: without it no release arrives.
    pub(super) fn window_activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.is_window_active() {
            return;
        }
        let now = cx.background_executor().now();
        if let Some(recording) = &mut self.recording {
            recording.recorder.release_all(now);
            recording.modifiers = Modifiers::default();
            recording.capslock = None;
        }
    }

    fn record_down(&mut self, keystroke: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let Some(recording) = &mut self.recording else { return };
        // A dialog that is not drawn or is covered takes no keys.
        if !self.focus.is_rendered(window) || modal_count(window, cx) > recording.modals {
            self.stop_recording(window, cx);
            return;
        }
        let name = key_name(&keystroke.key, keystroke.key_char.as_deref());
        recording.recorder.down(&keystroke.key, name, now);
        window.prevent_default();
        cx.stop_propagation();
    }

    pub(super) fn record_key_down(&mut self, _: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.recording.is_some() {
            cx.stop_propagation();
        }
    }

    pub(super) fn record_up(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        if let Some(recording) = &mut self.recording {
            recording.recorder.up(&event.keystroke.key, &self.props.picker.table, now);
            cx.stop_propagation();
        }
    }

    pub(super) fn record_modifiers(
        &mut self,
        event: &ModifiersChangedEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = cx.background_executor().now();
        let Some(recording) = &mut self.recording else { return };
        // Caps Lock reports no key press either, only its state. A press of it
        // changes no modifier, so a state that differs along with one was
        // changed elsewhere.
        let on = event.capslock.on;
        let pressed = recording.capslock.replace(on).is_some_and(|was| was != on)
            && event.modifiers == recording.modifiers;
        if pressed {
            recording.recorder.down("capslock", "CapsLock".to_owned(), now);
            recording.recorder.up("capslock", &self.props.picker.table, now);
        }
        let before = named(recording.modifiers);
        recording.modifiers = event.modifiers;
        for ((was, key, name), (is, ..)) in before.into_iter().zip(named(event.modifiers)) {
            if is && !was {
                recording.recorder.down(key, name.to_owned(), now);
            } else if was && !is {
                recording.recorder.up(key, &self.props.picker.table, now);
            }
        }
        cx.stop_propagation();
    }
}
