// SPDX-License-Identifier: GPL-2.0-or-later
//! The keys and the input method of the window.

use gpui_kit::{
    App, Bounds, Context, EntityInputHandler, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, Pixels, Point,
    UTF16Selection, Window,
};
use pipette_typing_test::host::Event;
use pipette_typing_test::run_state::RunStatus;

use super::dead_keys::Waiting;
use super::keys::{key_event, with_system_characters};
use super::ports::lock;
use super::screen::TypingScreen;
use crate::components::modal_open;

impl TypingScreen {
    // --- Keys ---

    fn taking_keys(&self, window: &Window, cx: &App) -> bool {
        self.dialog.is_none() && !modal_open(window, cx) && !self.options.host.view_only
    }

    pub(super) fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.taking_keys(window, cx) {
            return;
        }
        let keycode = keycode();
        // GPUI's macOS characters follow Shift and Option only.
        let capped = window
            .capslock()
            .on
            .then(system_characters)
            .flatten()
            .map(|typed| with_system_characters(&event.keystroke, &typed));
        let keystroke = capped.as_ref().unwrap_or(&event.keystroke);
        if self.take_key(keystroke, window.modifiers(), keycode, event.is_held, cx) {
            cx.stop_propagation();
            window.prevent_default();
        }
    }

    /// Types one key press; `keycode` is the platform's key code, where it
    /// gives one. Returns whether the test took it, so that nothing else
    /// does.
    pub fn take_key(
        &mut self,
        keystroke: &Keystroke,
        modifiers: Modifiers,
        keycode: Option<u32>,
        is_held: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        // X11 does not say that a press repeats, so it is told from the keys
        // held. Windows and macOS do say, and macOS reports no release of a
        // key while Command is held.
        let repeat = if cfg!(any(target_os = "linux", target_os = "freebsd")) {
            self.held.press(keycode, is_held)
        } else {
            is_held
        };
        self.repeated = repeat;
        if let Some(taken) = self.dead_key_press(keystroke, modifiers, keycode, repeat, cx) {
            return taken;
        }
        if self.composition.is_composing() {
            // A key of a dead key or compose sequence, which types nothing
            // by itself.
            if keystroke.key_char.is_none() {
                return true;
            }
            // The key that completes the sequence, or one that went past the
            // input method.
            for event in self.composition.end("") {
                self.send(event, cx);
            }
        }
        let Some(key) = key_event(keystroke, modifiers, keycode, repeat).for_test(false) else {
            return false;
        };
        self.send(Event::Key(key), cx);
        true
    }

    pub(super) fn key_up(&mut self, _: &KeyUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.held.release(keycode());
    }

    pub(super) fn window_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if !active {
            // Releases made elsewhere are not seen.
            self.held.clear();
            self.waiting = None;
            for event in self.composition.end("") {
                self.send(event, cx);
            }
        }
        self.send(Event::Focus(active), cx);
    }

    // --- Input method ---

    fn guide_shown(&self) -> bool {
        let mut host = lock(&self.host);
        host.romaji_guide().is_some() || host.kana_guide().is_some()
    }

    fn accepts_text(&self, window: &Window, cx: &App) -> bool {
        let status = lock(&self.host).state().status;
        matches!(status, RunStatus::Waiting | RunStatus::Running) && self.taking_keys(window, cx)
    }

    fn send_all(&mut self, events: Vec<Event<'static>>, cx: &mut Context<Self>) {
        for event in events {
            self.send(event, cx);
        }
    }
}

/// What the system says the key press being handled types, where GPUI's
/// character can differ from it (macOS).
fn system_characters() -> Option<String> {
    #[cfg(target_os = "macos")]
    return pipette_native::typed_characters();
    #[cfg(not(target_os = "macos"))]
    None
}

/// The key code of the key event being handled, where the platform tells
/// (see `keys::physical` for what each gives).
fn keycode() -> Option<u32> {
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    {
        gpui_platform_linux::last_key_code()
    }
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        pipette_native::last_key_code()
    }
    #[cfg(not(any(target_os = "linux", target_os = "freebsd", target_os = "windows", target_os = "macos")))]
    {
        None
    }
}

impl EntityInputHandler for TypingScreen {
    fn text_for_range(
        &mut self,
        range: std::ops::Range<usize>,
        _: &mut Option<std::ops::Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let units: Vec<u16> = self.composition.marked().encode_utf16().collect();
        units.get(range.start.min(units.len())..range.end.min(units.len())).map(String::from_utf16_lossy)
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let end = self.composition.marked().encode_utf16().count();
        Some(UTF16Selection { range: end..end, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<std::ops::Range<usize>> {
        let end = self.composition.marked().encode_utf16().count();
        (end > 0).then_some(0..end)
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let events = self.composition.end("");
        self.send_all(events, cx);
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<std::ops::Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // What the system made of a dead key left to it counts as the key
        // that typed it, as a composed key does on the other systems.
        if matches!(self.waiting, Some(Waiting::System)) {
            self.waiting = None;
            for event in self.composition.end("") {
                self.send(event, cx);
            }
            let typed = Keystroke { key: text.to_owned(), ..Keystroke::default() };
            self.type_text_as_keys(text, &typed, window.modifiers(), keycode(), false, cx);
            return;
        }
        // Typed text comes without a composition only on Linux, where keys a
        // compose sequence or an input method commits reach the field alone.
        let allowed = cfg!(any(target_os = "linux", target_os = "freebsd")) && self.taking_keys(window, cx);
        let now = self.clock.monotonic_ms() as f64;
        let events = self.composition.commit(text, allowed, now);
        self.send_all(events, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<std::ops::Range<usize>>,
        new_text: &str,
        _: Option<std::ops::Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A dead key left to the system composes without an input method, and
        // an emptied one was cancelled.
        let dead = matches!(self.waiting, Some(Waiting::System));
        if dead && new_text.is_empty() {
            self.waiting = None;
        }
        let guide_shown = !dead && self.guide_shown();
        let events = self.composition.preedit(new_text, guide_shown);
        self.send_all(events, cx);
    }

    fn bounds_for_range(
        &mut self,
        _: std::ops::Range<usize>,
        element_bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        // Where the candidate window goes: at the caret.
        Some(self.caret_bounds.get().unwrap_or(element_bounds))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }

    fn accepts_text_input(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.accepts_text(window, cx)
    }
}
