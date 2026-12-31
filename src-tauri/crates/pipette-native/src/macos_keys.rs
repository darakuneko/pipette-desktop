// SPDX-License-Identifier: GPL-2.0-or-later
//! What a toolkit that works the typed character out itself does not say:
//! whether a key is a dead key, and what the system says it types. The layout
//! is asked with a dead key state of this module's own, so nothing the system
//! composes is touched. Carbon's text input sources are read on the main
//! thread only.

use std::ffi::c_void;

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSEventType};
use objc2_foundation::NSString;

/// A Core Foundation object.
type CFRef = *const c_void;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyInputSourceID: CFRef;
    static kTISPropertyInputSourceType: CFRef;
    static kTISPropertyUnicodeKeyLayoutData: CFRef;
    static kTISTypeKeyboardLayout: CFRef;
    fn TISCopyCurrentKeyboardInputSource() -> CFRef;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> CFRef;
    fn TISCreateInputSourceList(properties: CFRef, include_all_installed: u8) -> CFRef;
    fn TISGetInputSourceProperty(source: CFRef, key: CFRef) -> CFRef;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const u8,
        virtual_key_code: u16,
        key_action: u16,
        modifier_key_state: u32,
        keyboard_type: u32,
        options: u32,
        dead_key_state: *mut u32,
        max_length: usize,
        actual_length: *mut usize,
        characters: *mut u16,
    ) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(object: CFRef);
    fn CFEqual(a: CFRef, b: CFRef) -> u8;
    fn CFDataGetBytePtr(data: CFRef) -> *const u8;
    fn CFArrayGetCount(array: CFRef) -> isize;
    fn CFArrayGetValueAtIndex(array: CFRef, index: isize) -> CFRef;
}

const KEY_DOWN: u16 = 0;

/// A Core Foundation object this module owns.
struct Owned(CFRef);

impl Owned {
    fn new(object: CFRef) -> Option<Self> {
        // Not `then_some`: it would build the value first and drop it for a
        // null, which `CFRelease` crashes on.
        if object.is_null() { None } else { Some(Self(object)) }
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: an object a Create or Copy call gave, released once.
        unsafe { CFRelease(self.0) };
    }
}

/// Whether the key `keycode` with Shift and Option as said is a dead key of
/// the layout of `source`.
fn dead_on(source: &Owned, keycode: u16, shift: bool, option: bool) -> Option<bool> {
    // SAFETY: `source` is a text input source, and the key one of its
    // property names.
    let data = unsafe { TISGetInputSourceProperty(source.0, kTISPropertyUnicodeKeyLayoutData) };
    if data.is_null() {
        return None;
    }
    // SAFETY: the property is the layout's data, which lives as long as
    // `source`.
    let layout = unsafe { CFDataGetBytePtr(data) };
    // UCKeyTranslate takes the Carbon modifiers shifted down by 8 bits:
    // Shift is 2 and Option is 8.
    let modifiers = u32::from(shift) << 1 | u32::from(option) << 3;
    // SAFETY: no preconditions.
    let keyboard = u32::from(unsafe { LMGetKbdType() });
    let (mut state, mut length, mut characters) = (0_u32, 0_usize, [0_u16; 4]);
    // SAFETY: the layout is the data UCKeyTranslate reads; `characters` holds
    // the number said to fit, and the state and length are written.
    let status = unsafe {
        UCKeyTranslate(
            layout,
            keycode,
            KEY_DOWN,
            modifiers,
            keyboard,
            0,
            &mut state,
            characters.len(),
            &mut length,
            characters.as_mut_ptr(),
        )
    };
    Some(status == 0 && length == 0 && state != 0)
}

/// Whether the key event the application is handling is a dead key: a key
/// press without Command or Control, of a keyboard layout and not an input
/// method, that waits for the next key.
pub fn is_dead_key() -> bool {
    dead_key_event().unwrap_or(false)
}

fn dead_key_event() -> Option<bool> {
    let event = NSApplication::sharedApplication(MainThreadMarker::new()?).currentEvent()?;
    if event.r#type() != NSEventType::KeyDown {
        return None;
    }
    let flags = event.modifierFlags();
    if flags.contains(NSEventModifierFlags::Command) || flags.contains(NSEventModifierFlags::Control) {
        return None;
    }
    // SAFETY: on the main thread; a Copy call, owned by `selected`.
    let selected = Owned::new(unsafe { TISCopyCurrentKeyboardInputSource() })?;
    // SAFETY: `selected` is a text input source.
    let kind = unsafe { TISGetInputSourceProperty(selected.0, kTISPropertyInputSourceType) };
    // An input method composes by itself.
    // SAFETY: both are strings, or the property is null, which is checked.
    if kind.is_null() || unsafe { CFEqual(kind, kTISTypeKeyboardLayout) } == 0 {
        return None;
    }
    // SAFETY: on the main thread; a Copy call, owned by `source`.
    let source = Owned::new(unsafe { TISCopyCurrentKeyboardLayoutInputSource() })?;
    let shift = flags.contains(NSEventModifierFlags::Shift);
    let option = flags.contains(NSEventModifierFlags::Option);
    dead_on(&source, event.keyCode(), shift, option)
}

/// The characters the key press being handled types by the system's own
/// account, every modifier and lock key counted, Caps Lock included.
pub fn typed_characters() -> Option<String> {
    let event = NSApplication::sharedApplication(MainThreadMarker::new()?).currentEvent()?;
    if event.r#type() != NSEventType::KeyDown {
        return None;
    }
    event.characters().map(|characters| characters.to_string())
}

/// [`is_dead_key`]'s question of the installed layout `id` (for example
/// `com.apple.keylayout.US`), enabled or not, for tests: `None` without such
/// a layout, and off the main thread.
#[doc(hidden)]
pub fn layout_has_dead_key(id: &str, keycode: u16, shift: bool, option: bool) -> Option<bool> {
    MainThreadMarker::new()?;
    // SAFETY: on the main thread; no filter and every installed source. A
    // Create call, owned by `list`.
    let list = Owned::new(unsafe { TISCreateInputSourceList(std::ptr::null(), 1) })?;
    let wanted = NSString::from_str(id);
    let wanted: *const NSString = &*wanted;
    // SAFETY: `list` is an array.
    let count = unsafe { CFArrayGetCount(list.0) };
    for index in 0..count {
        // SAFETY: an index in the array; the source lives as long as `list`.
        let source = unsafe { CFArrayGetValueAtIndex(list.0, index) };
        // SAFETY: `source` is a text input source.
        let name = unsafe { TISGetInputSourceProperty(source, kTISPropertyInputSourceID) };
        // SAFETY: both are strings (NSString is a CFString), or the property
        // is null, which is checked.
        if !name.is_null() && unsafe { CFEqual(name, wanted.cast()) } != 0 {
            // Borrowed from `list`, so not released here.
            let borrowed = std::mem::ManuallyDrop::new(Owned(source));
            return dead_on(&borrowed, keycode, shift, option);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::Owned;

    #[test]
    fn a_null_object_is_not_owned_and_not_released() {
        assert!(Owned::new(std::ptr::null()).is_none());
    }
}
