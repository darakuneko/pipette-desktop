// SPDX-License-Identifier: GPL-2.0-or-later
//! Dead keys where GPUI would type them at once. On Linux the input stack
//! composes them before the test hears of them; GPUI's Windows and macOS
//! events give the accent as a typed character. On Windows the accent is held
//! here and composed with the next key by the system's translation; on macOS
//! the key is left to the system's input context. Kana input judges keys by
//! their position and does not come through here.

use gpui_kit::{Context, Keystroke, Modifiers};
use pipette_typing_test::host::Event;

use super::keys::key_event;
use super::ports::lock;
use super::screen::TypingScreen;

/// A dead key, as the platform tells of the key being handled.
pub enum Dead {
    /// The system composes it once it is left alone.
    System,
    /// Held until the next key. `compose` reads that key and gives what the
    /// system makes of the two, or `None` when the accent no longer counts
    /// (another keyboard layout).
    Held { accent: String, compose: Box<dyn Fn() -> Option<String>> },
}

/// Tells whether the key being handled is a dead key.
pub type DeadKeys = Box<dyn FnMut() -> Option<Dead>>;

/// The dead keys of this system.
pub(super) fn platform() -> DeadKeys {
    #[cfg(target_os = "windows")]
    return Box::new(|| {
        let dead = pipette_native::dead_key()?;
        let accent = dead.accent().to_owned();
        Some(Dead::Held { accent, compose: Box::new(move || dead.compose()) })
    });
    #[cfg(target_os = "macos")]
    return Box::new(|| pipette_native::is_dead_key().then_some(Dead::System));
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    Box::new(|| None)
}

/// A dead key waiting for what comes after it.
pub(super) enum Waiting {
    Held(Box<dyn Fn() -> Option<String>>),
    System,
}

/// Whether the press types a character: not a named key, and no shortcut
/// (`AltGr` is Control with Alt and types).
fn types_a_character(keystroke: &Keystroke) -> bool {
    let modifiers = keystroke.modifiers;
    let shortcut = modifiers.platform || (modifiers.control && !modifiers.alt);
    let typed = keystroke.key_char.as_deref().is_some_and(|text| !text.chars().any(char::is_control));
    typed && !shortcut
}

impl TypingScreen {
    /// Puts `dead_keys` in the place of what the system says of dead keys.
    pub fn set_dead_keys(&mut self, dead_keys: DeadKeys) {
        self.dead_keys = dead_keys;
    }

    /// Takes what a key press has to do with a dead key: `Some` when the
    /// press is dealt with, saying whether the test took it.
    pub(super) fn dead_key_press(
        &mut self,
        keystroke: &Keystroke,
        modifiers: Modifiers,
        keycode: Option<u32>,
        repeat: bool,
        cx: &mut Context<Self>,
    ) -> Option<bool> {
        // A key that gets here was not kept by the system's composition.
        match self.waiting.take() {
            Some(Waiting::Held(compose)) => {
                for event in self.composition.end("") {
                    self.send(event, cx);
                }
                // A key that types nothing drops the accent and does its own.
                if !types_a_character(keystroke) {
                    return None;
                }
                if let Some(text) = compose() {
                    self.type_text_as_keys(&text, keystroke, modifiers, keycode, repeat, cx);
                    return Some(true);
                }
                // The accent no longer counts (another layout): the key is a
                // new one, which can be a dead key of its own.
            }
            Some(Waiting::System) | None => {}
        }
        if self.composition.is_composing()
            || !types_a_character(keystroke)
            || lock(&self.host).kana_guide().is_some()
        {
            return None;
        }
        match (self.dead_keys)()? {
            Dead::System => {
                self.waiting = Some(Waiting::System);
                Some(false)
            }
            Dead::Held { accent, compose } => {
                self.waiting = Some(Waiting::Held(compose));
                // Not an input method: nothing asks to turn one off.
                for event in self.composition.preedit(&accent, false) {
                    self.send(event, cx);
                }
                Some(true)
            }
        }
    }

    /// Types each character of `text` as the key press `keystroke` typing it,
    /// without Control and Alt: what was composed is typed already, and where
    /// Option types characters (macOS) a test takes none with `AltGr` held.
    pub(super) fn type_text_as_keys(
        &mut self,
        text: &str,
        keystroke: &Keystroke,
        modifiers: Modifiers,
        keycode: Option<u32>,
        repeat: bool,
        cx: &mut Context<Self>,
    ) {
        for character in text.chars() {
            let mut typed = keystroke.clone();
            typed.modifiers = Modifiers { control: false, alt: false, ..typed.modifiers };
            typed.key_char = Some(character.to_string());
            if let Some(key) = key_event(&typed, modifiers, keycode, repeat).for_test(false) {
                self.send(Event::Key(key), cx);
            }
        }
    }

    /// Drops an accent that waits, without telling the run: it is another one.
    pub(super) fn forget_accent(&mut self) {
        if self.waiting.take().is_some() {
            self.composition.end("");
        }
    }
}
