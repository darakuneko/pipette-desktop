// SPDX-License-Identifier: GPL-2.0-or-later
//! Dead keys, which a toolkit that reads keys by `ToUnicode` without keeping
//! its state reports as typed accents. The accent is kept with the layout and
//! modifiers it was pressed with, and put together with the next key by
//! asking the system to translate the two one after the other.
//!
//! `ToUnicodeEx` holds a dead key in the system until the next translation,
//! and the flag that asks it to leave the state alone does not keep it from
//! doing so on every system. So every question and composition here ends by
//! typing Space until nothing is held, and starts from there: no accent turns
//! up in a later key, field or program, whoever left it held.

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, GetKeyboardState, HKL, ToUnicodeEx, VK_SPACE,
};

use crate::windows_keys::last_key;

const SPACE_SCAN: u32 = 0x39;
/// The most Spaces it takes to let go of what is held.
const SPACES: usize = 4;

/// One key press, as `ToUnicodeEx` reads it.
#[derive(Clone, Copy)]
struct Press {
    vk: u16,
    scan: u32,
    /// The modifiers and lock keys, by virtual key.
    state: [u8; 256],
}

/// A dead key that was pressed.
pub struct DeadKey {
    layout: HKL,
    press: Press,
    accent: String,
}

/// The number of characters `press` gives on `layout`, -1 for a dead key, and
/// the characters.
fn translate(layout: HKL, press: &Press, flags: u32) -> (i32, String) {
    let mut out = [0_u16; 8];
    // SAFETY: `state` is the 256 bytes the call reads, and `out` holds the
    // number of characters said to fit.
    let count = unsafe {
        ToUnicodeEx(
            u32::from(press.vk),
            press.scan & 0xff,
            press.state.as_ptr(),
            out.as_mut_ptr(),
            out.len() as i32,
            flags,
            layout,
        )
    };
    let length = (count.unsigned_abs() as usize).min(out.len());
    #[cfg(test)]
    tests::note(layout, press, flags, count, &out);
    (count, String::from_utf16_lossy(&out[..length]))
}

/// Lets go of what the system holds, by typing Space until it types a space
/// and nothing else, and gives what came before that: the accent let go.
fn flush(layout: HKL) -> String {
    let space = Press { vk: VK_SPACE, scan: SPACE_SCAN, state: [0; 256] };
    let mut let_go = String::new();
    for _ in 0..SPACES {
        let (count, text) = translate(layout, &space, 0);
        if count == 1 && text == " " {
            break;
        }
        let_go.push_str(&text);
    }
    let_go
}

fn dead_key_of(layout: HKL, press: Press) -> Option<DeadKey> {
    // With nothing held, so that the key is not put together with an accent
    // left over, and nothing held after.
    flush(layout);
    let (count, accent) = translate(layout, &press, 0);
    flush(layout);
    if count < 0 { Some(DeadKey { layout, press, accent }) } else { None }
}

/// What `dead` and then `next` type.
fn compose_of(dead: &DeadKey, next: &Press) -> String {
    // Whatever was left held belongs to someone else's typing.
    flush(dead.layout);
    translate(dead.layout, &dead.press, 0);
    let (count, text) = translate(dead.layout, next, 0);
    let held = flush(dead.layout);
    // A second dead key can be held in turn instead of typing: both accents.
    if count < 0 { format!("{}{held}", dead.accent) } else { text }
}

fn current_layout() -> HKL {
    // SAFETY: the calling thread's layout; no preconditions.
    unsafe { GetKeyboardLayout(0) }
}

/// The key message being handled, with the modifiers as they were with it.
fn current_press() -> Option<Press> {
    let (vk, scan) = last_key()?;
    let mut state = [0_u8; 256];
    // SAFETY: `state` is the 256 bytes the call writes.
    let read = unsafe { GetKeyboardState(state.as_mut_ptr()) };
    (read != 0).then_some(Press { vk, scan, state })
}

/// The dead key of the key message the calling thread is handling, if it is
/// one. Needs [`crate::watch_keys`] to have run on the thread.
pub fn dead_key() -> Option<DeadKey> {
    dead_key_of(current_layout(), current_press()?)
}

impl DeadKey {
    /// The accent, as shown while it waits.
    pub fn accent(&self) -> &str {
        &self.accent
    }

    /// What this key and then the key message being handled type: the accented
    /// character, both characters when they do not combine, or the accent for
    /// Space. `None` when the layout is another one by now, or the key types
    /// nothing.
    pub fn compose(&self) -> Option<String> {
        if current_layout() != self.layout {
            return None;
        }
        Some(compose_of(self, &current_press()?)).filter(|text| !text.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::ptr;
    use std::time::{Duration, Instant};

    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        ActivateKeyboardLayout, GetKeyboardLayoutList, KLF_NOTELLSHELL, KLF_SUBSTITUTE_OK,
        LoadKeyboardLayoutW, MAPVK_VSC_TO_VK_EX, MapVirtualKeyExW, UnloadKeyboardLayout, VK_CAPITAL,
        VK_SHIFT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, HWND_MESSAGE, MSG, PM_REMOVE, PeekMessageW, PostMessageW, WM_KEYDOWN,
    };

    use super::*;

    const FRENCH: &str = "0000040c";
    const GERMAN: &str = "00000407";
    const US_INTERNATIONAL: &str = "00020409";

    // Scan codes, by the place of the key on a US board.
    const E: u32 = 0x12;
    const O: u32 = 0x18;
    const X: u32 = 0x2d;
    const C: u32 = 0x2e;
    const EQUAL: u32 = 0x0d;
    const BRACKET_LEFT: u32 = 0x1a;
    const APOSTROPHE: u32 = 0x28;

    /// `ToUnicodeEx` leaves the keyboard state as it is, by its documentation
    /// (Windows 10 1607 and newer). GPUI reads every key with it.
    const KEEP_STATE: u32 = 1 << 2;

    thread_local! {
        static SEEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    /// Records one translation: what was asked and what came back.
    pub(super) fn note(layout: HKL, press: &Press, flags: u32, count: i32, out: &[u16]) {
        let line = format!(
            "layout {:#010x} vk {:#04x} scan {:#04x} shift {:#04x} caps {:#04x} flags {flags}: {count} {:04x?}",
            layout as usize,
            press.vk,
            press.scan,
            press.state[usize::from(VK_SHIFT)],
            press.state[usize::from(VK_CAPITAL)],
            &out[..out.len().min(4)],
        );
        SEEN.with_borrow_mut(|seen| seen.push(line));
    }

    /// Everything seen so far in this test.
    fn seen() -> String {
        let thread = current_layout() as usize;
        let lines = SEEN.with_borrow(|seen| seen.join("\n"));
        format!("\nthe thread's layout is {thread:#010x}\n{lines}")
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn loaded() -> Vec<HKL> {
        // SAFETY: a null list of length 0 asks for the number of layouts.
        let count = unsafe { GetKeyboardLayoutList(0, ptr::null_mut()) };
        let mut layouts = vec![ptr::null_mut(); usize::try_from(count).unwrap_or(0)];
        // SAFETY: `layouts` holds `count` handles.
        unsafe { GetKeyboardLayoutList(count, layouts.as_mut_ptr()) };
        layouts
    }

    /// A layout loaded for the test, and unloaded again if it was not there.
    struct Layout {
        handle: HKL,
        added: bool,
    }

    impl Layout {
        fn load(name: &str) -> Self {
            let before = loaded();
            let id = wide(name);
            // SAFETY: `id` ends in a nul; the layout is loaded, not activated.
            let handle = unsafe { LoadKeyboardLayoutW(id.as_ptr(), KLF_NOTELLSHELL | KLF_SUBSTITUTE_OK) };
            assert!(!handle.is_null(), "the layout {name} did not load");
            let line = format!("layout {name} is {:#010x}", handle as usize);
            SEEN.with_borrow_mut(|seen| seen.push(line));
            Self { handle, added: !before.contains(&handle) }
        }

        fn press(&self, scan: u32, shift: bool, caps: bool) -> Press {
            // SAFETY: a scan code and a loaded layout.
            let vk = unsafe { MapVirtualKeyExW(scan, MAPVK_VSC_TO_VK_EX, self.handle) } as u16;
            let mut state = [0; 256];
            if shift {
                state[usize::from(VK_SHIFT)] = 0x80;
            }
            if caps {
                state[usize::from(VK_CAPITAL)] = 0x01;
            }
            Press { vk, scan, state }
        }

        fn dead(&self, scan: u32, shift: bool) -> DeadKey {
            let dead = dead_key_of(self.handle, self.press(scan, shift, false));
            dead.unwrap_or_else(|| panic!("no dead key{}", seen()))
        }
    }

    impl Drop for Layout {
        fn drop(&mut self) {
            if self.added {
                // SAFETY: the handle this value loaded.
                unsafe { UnloadKeyboardLayout(self.handle) };
            }
        }
    }

    #[test]
    fn french_accents_compose_as_the_system_does() {
        let french = Layout::load(FRENCH);
        let circumflex = french.dead(BRACKET_LEFT, false);
        let diaeresis = french.dead(BRACKET_LEFT, true);
        assert_eq!((circumflex.accent(), diaeresis.accent()), ("^", "¨"), "{}", seen());
        for (dead, scan, shift, caps, typed) in [
            (&circumflex, E, false, false, "ê"),
            (&circumflex, E, true, false, "Ê"),
            (&circumflex, E, false, true, "Ê"),
            (&diaeresis, E, false, false, "ë"),
            (&circumflex, X, false, false, "^x"),
            (&circumflex, SPACE_SCAN, false, false, "^"),
            (&circumflex, BRACKET_LEFT, false, false, "^^"),
            (&circumflex, BRACKET_LEFT, true, false, "^¨"),
        ] {
            assert_eq!(compose_of(dead, &french.press(scan, shift, caps)), typed, "{}", seen());
        }
        assert!(dead_key_of(french.handle, french.press(E, false, false)).is_none(), "{}", seen());
    }

    #[test]
    fn german_and_us_international_accents_compose() {
        let german = Layout::load(GERMAN);
        let acute = german.dead(EQUAL, false);
        assert_eq!(compose_of(&acute, &german.press(E, false, false)), "é", "{}", seen());
        assert_eq!(compose_of(&acute, &german.press(E, true, false)), "É", "{}", seen());

        let international = Layout::load(US_INTERNATIONAL);
        let apostrophe = international.dead(APOSTROPHE, false);
        assert_eq!(apostrophe.accent(), "'", "{}", seen());
        for (scan, typed) in [(E, "é"), (C, "ç"), (X, "'x")] {
            let press = international.press(scan, false, false);
            assert_eq!(compose_of(&apostrophe, &press), typed, "{}", seen());
        }
        let quote = international.dead(APOSTROPHE, true);
        assert_eq!(compose_of(&quote, &international.press(O, false, false)), "ö", "{}", seen());
    }

    #[test]
    fn neither_asking_nor_composing_leaves_an_accent_held() {
        let german = Layout::load(GERMAN);
        let next = || translate(german.handle, &german.press(E, false, false), 0).1;
        let acute = german.dead(EQUAL, false);
        assert_eq!(next(), "e", "after asking{}", seen());
        compose_of(&acute, &german.press(E, false, false));
        assert_eq!(next(), "e", "after composing{}", seen());
    }

    /// GPUI asks about every key of the thread's own layout with the flag that
    /// keeps the state. An accent held by that would show up in text fields.
    #[test]
    fn asking_with_the_flag_about_the_thread_s_layout_holds_nothing() {
        let german = Layout::load(GERMAN);
        // SAFETY: activates the layout for this thread.
        unsafe { ActivateKeyboardLayout(german.handle, 0) };
        flush(german.handle);
        let (count, _) = translate(german.handle, &german.press(EQUAL, false, false), KEEP_STATE);
        assert_eq!(count, -1, "{}", seen());
        let next = translate(german.handle, &german.press(E, false, false), 0).1;
        assert_eq!(next, "e", "{}", seen());
    }

    /// Key messages through a real window and the thread's queue, with a
    /// layout of the thread's own: the hook notes them as they are taken off,
    /// and the system translates them. The messages are posted, so this says
    /// nothing of the path from the keyboard to the queue, or of the app's own
    /// message loop.
    #[test]
    fn posted_key_messages_give_a_dead_key_and_its_letter() {
        let french = Layout::load(FRENCH);
        // SAFETY: activates the layout for this thread.
        unsafe { ActivateKeyboardLayout(french.handle, 0) };
        crate::watch_keys().expect("a keyboard hook");
        let class = wide("STATIC");
        // SAFETY: a message-only window of a system class; no parameters are
        // read.
        let window = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            )
        };
        assert!(!window.is_null(), "no window can be made here");
        for scan in [BRACKET_LEFT, E] {
            let press = french.press(scan, false, false);
            let lparam = ((scan << 16) | 1) as isize;
            // SAFETY: posts to the window made above.
            let posted = unsafe { PostMessageW(window, WM_KEYDOWN, usize::from(press.vk), lparam) };
            assert_ne!(posted, 0, "the key was not posted");
        }
        let take = || {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let mut message = MSG::default();
                // SAFETY: `message` is written by the call.
                let found = unsafe { PeekMessageW(&mut message, window, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE) };
                if found != 0 {
                    return;
                }
                assert!(Instant::now() < deadline, "the key did not arrive");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        take();
        assert_eq!(crate::last_key_code(), Some(BRACKET_LEFT), "the hook did not see the key");
        let dead = dead_key();
        assert!(dead.is_some(), "the key is a dead key{}", seen());
        let dead = dead.expect("checked above");
        take();
        assert_eq!((dead.accent(), dead.compose().as_deref()), ("^", Some("ê")), "{}", seen());
        // SAFETY: the window made above.
        unsafe { DestroyWindow(window) };
    }
}
