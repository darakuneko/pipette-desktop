// SPDX-License-Identifier: GPL-2.0-or-later
//! The number of every physical key on the three systems.
//!
//! The values are those of Linux's `input-event-codes.h`, the Windows scan
//! codes and Apple's `Events.h`; `tao` has the same ones where it names the
//! key, but for the volume keys of macOS, where Apple's header counts.

use pipette_typing_test::key::{KeyEvent, PhysicalKey};

/// `KeyboardEvent.code`, evdev code, Windows scan code (`0xe0xx` when
/// extended) and macOS virtual key code.
type Row = (&'static str, u32, Option<u16>, Option<u16>);

const KEYS: [Row; 132] = [
    ("KeyA", 30, Some(0x001e), Some(0x0000)),
    ("KeyB", 48, Some(0x0030), Some(0x000b)),
    ("KeyC", 46, Some(0x002e), Some(0x0008)),
    ("KeyD", 32, Some(0x0020), Some(0x0002)),
    ("KeyE", 18, Some(0x0012), Some(0x000e)),
    ("KeyF", 33, Some(0x0021), Some(0x0003)),
    ("KeyG", 34, Some(0x0022), Some(0x0005)),
    ("KeyH", 35, Some(0x0023), Some(0x0004)),
    ("KeyI", 23, Some(0x0017), Some(0x0022)),
    ("KeyJ", 36, Some(0x0024), Some(0x0026)),
    ("KeyK", 37, Some(0x0025), Some(0x0028)),
    ("KeyL", 38, Some(0x0026), Some(0x0025)),
    ("KeyM", 50, Some(0x0032), Some(0x002e)),
    ("KeyN", 49, Some(0x0031), Some(0x002d)),
    ("KeyO", 24, Some(0x0018), Some(0x001f)),
    ("KeyP", 25, Some(0x0019), Some(0x0023)),
    ("KeyQ", 16, Some(0x0010), Some(0x000c)),
    ("KeyR", 19, Some(0x0013), Some(0x000f)),
    ("KeyS", 31, Some(0x001f), Some(0x0001)),
    ("KeyT", 20, Some(0x0014), Some(0x0011)),
    ("KeyU", 22, Some(0x0016), Some(0x0020)),
    ("KeyV", 47, Some(0x002f), Some(0x0009)),
    ("KeyW", 17, Some(0x0011), Some(0x000d)),
    ("KeyX", 45, Some(0x002d), Some(0x0007)),
    ("KeyY", 21, Some(0x0015), Some(0x0010)),
    ("KeyZ", 44, Some(0x002c), Some(0x0006)),
    ("Digit0", 11, Some(0x000b), Some(0x001d)),
    ("Digit1", 2, Some(0x0002), Some(0x0012)),
    ("Digit2", 3, Some(0x0003), Some(0x0013)),
    ("Digit3", 4, Some(0x0004), Some(0x0014)),
    ("Digit4", 5, Some(0x0005), Some(0x0015)),
    ("Digit5", 6, Some(0x0006), Some(0x0017)),
    ("Digit6", 7, Some(0x0007), Some(0x0016)),
    ("Digit7", 8, Some(0x0008), Some(0x001a)),
    ("Digit8", 9, Some(0x0009), Some(0x001c)),
    ("Digit9", 10, Some(0x000a), Some(0x0019)),
    ("Minus", 12, Some(0x000c), Some(0x001b)),
    ("Equal", 13, Some(0x000d), Some(0x0018)),
    ("IntlYen", 124, Some(0x007d), Some(0x005d)),
    ("IntlRo", 89, Some(0x0073), Some(0x005e)),
    ("IntlBackslash", 86, Some(0x0056), Some(0x000a)),
    ("BracketLeft", 26, Some(0x001a), Some(0x0021)),
    ("BracketRight", 27, Some(0x001b), Some(0x001e)),
    ("Backslash", 43, Some(0x002b), Some(0x002a)),
    ("Semicolon", 39, Some(0x0027), Some(0x0029)),
    ("Quote", 40, Some(0x0028), Some(0x0027)),
    ("Backquote", 41, Some(0x0029), Some(0x0032)),
    ("Comma", 51, Some(0x0033), Some(0x002b)),
    ("Period", 52, Some(0x0034), Some(0x002f)),
    ("Slash", 53, Some(0x0035), Some(0x002c)),
    ("Space", 57, Some(0x0039), Some(0x0031)),
    ("Enter", 28, Some(0x001c), Some(0x0024)),
    ("NumpadEnter", 96, Some(0xe01c), Some(0x004c)),
    ("Backspace", 14, Some(0x000e), Some(0x0033)),
    ("Tab", 15, Some(0x000f), Some(0x0030)),
    ("Escape", 1, Some(0x0001), Some(0x0035)),
    ("CapsLock", 58, Some(0x003a), Some(0x0039)),
    ("ShiftLeft", 42, Some(0x002a), Some(0x0038)),
    ("ShiftRight", 54, Some(0x0036), Some(0x003c)),
    ("ControlLeft", 29, Some(0x001d), Some(0x003b)),
    ("ControlRight", 97, Some(0xe01d), Some(0x003e)),
    ("AltLeft", 56, Some(0x0038), Some(0x003a)),
    ("AltRight", 100, Some(0xe038), Some(0x003d)),
    ("MetaLeft", 125, Some(0xe05b), Some(0x0037)),
    ("MetaRight", 126, Some(0xe05c), Some(0x0036)),
    ("ContextMenu", 127, Some(0xe05d), Some(0x006e)),
    ("F1", 59, Some(0x003b), Some(0x007a)),
    ("F2", 60, Some(0x003c), Some(0x0078)),
    ("F3", 61, Some(0x003d), Some(0x0063)),
    ("F4", 62, Some(0x003e), Some(0x0076)),
    ("F5", 63, Some(0x003f), Some(0x0060)),
    ("F6", 64, Some(0x0040), Some(0x0061)),
    ("F7", 65, Some(0x0041), Some(0x0062)),
    ("F8", 66, Some(0x0042), Some(0x0064)),
    ("F9", 67, Some(0x0043), Some(0x0065)),
    ("F10", 68, Some(0x0044), Some(0x006d)),
    ("F11", 87, Some(0x0057), Some(0x0067)),
    ("F12", 88, Some(0x0058), Some(0x006f)),
    ("F13", 183, Some(0x0064), Some(0x0069)),
    ("F14", 184, Some(0x0065), Some(0x006b)),
    ("F15", 185, Some(0x0066), Some(0x0071)),
    ("F16", 186, Some(0x0067), Some(0x006a)),
    ("F17", 187, Some(0x0068), Some(0x0040)),
    ("F18", 188, Some(0x0069), Some(0x004f)),
    ("F19", 189, Some(0x006a), Some(0x0050)),
    ("F20", 190, Some(0x006b), Some(0x005a)),
    ("F21", 191, Some(0x006c), None),
    ("F22", 192, Some(0x006d), None),
    ("F23", 193, Some(0x006e), None),
    ("F24", 194, Some(0x0076), None),
    ("PrintScreen", 99, Some(0xe037), None),
    ("ScrollLock", 70, Some(0x0046), None),
    ("Pause", 119, Some(0x0045), None),
    ("Insert", 110, Some(0xe052), Some(0x0072)),
    ("Delete", 111, Some(0xe053), Some(0x0075)),
    ("Home", 102, Some(0xe047), Some(0x0073)),
    ("End", 107, Some(0xe04f), Some(0x0077)),
    ("PageUp", 104, Some(0xe049), Some(0x0074)),
    ("PageDown", 109, Some(0xe051), Some(0x0079)),
    ("ArrowUp", 103, Some(0xe048), Some(0x007e)),
    ("ArrowLeft", 105, Some(0xe04b), Some(0x007b)),
    ("ArrowRight", 106, Some(0xe04d), Some(0x007c)),
    ("ArrowDown", 108, Some(0xe050), Some(0x007d)),
    ("NumLock", 69, Some(0xe045), Some(0x0047)),
    ("NumpadDivide", 98, Some(0xe035), Some(0x004b)),
    ("NumpadMultiply", 55, Some(0x0037), Some(0x0043)),
    ("NumpadSubtract", 74, Some(0x004a), Some(0x004e)),
    ("NumpadAdd", 78, Some(0x004e), Some(0x0045)),
    ("NumpadDecimal", 83, Some(0x0053), Some(0x0041)),
    ("NumpadComma", 121, Some(0x007e), Some(0x005f)),
    ("NumpadEqual", 117, Some(0x0059), Some(0x0051)),
    ("Numpad0", 82, Some(0x0052), Some(0x0052)),
    ("Numpad1", 79, Some(0x004f), Some(0x0053)),
    ("Numpad2", 80, Some(0x0050), Some(0x0054)),
    ("Numpad3", 81, Some(0x0051), Some(0x0055)),
    ("Numpad4", 75, Some(0x004b), Some(0x0056)),
    ("Numpad5", 76, Some(0x004c), Some(0x0057)),
    ("Numpad6", 77, Some(0x004d), Some(0x0058)),
    ("Numpad7", 71, Some(0x0047), Some(0x0059)),
    ("Numpad8", 72, Some(0x0048), Some(0x005b)),
    ("Numpad9", 73, Some(0x0049), Some(0x005c)),
    ("Lang1", 122, Some(0x0072), Some(0x0068)),
    ("Lang2", 123, Some(0x0071), Some(0x0066)),
    ("Lang3", 90, None, None),
    ("Lang4", 91, None, None),
    ("Lang5", 85, None, None),
    ("KanaMode", 93, Some(0x0070), None),
    ("Convert", 92, Some(0x0079), None),
    ("NonConvert", 94, Some(0x007b), None),
    ("AudioVolumeMute", 113, Some(0xe020), Some(0x004a)),
    ("AudioVolumeDown", 114, Some(0xe02e), Some(0x0049)),
    ("AudioVolumeUp", 115, Some(0xe030), Some(0x0048)),
];

#[test]
fn every_key_has_its_numbers() {
    for (code, evdev, windows, macos) in KEYS {
        let key = PhysicalKey::from_code(code).unwrap_or_else(|| panic!("{code}"));
        assert_eq!(key.code(), code);
        assert_eq!(PhysicalKey::from_evdev(evdev), Some(key), "{code} evdev");
        assert_eq!(PhysicalKey::from_xkb(evdev + 8), Some(key), "{code} xkb");
        if let Some(scan) = windows {
            let extended = scan > 0xff;
            assert_eq!(PhysicalKey::from_windows_scan(scan, false), Some(key), "{code} windows");
            assert_eq!(PhysicalKey::from_windows_scan(scan & 0xff, extended), Some(key), "{code} windows");
        }
        if let Some(mac) = macos {
            assert_eq!(PhysicalKey::from_macos(mac), Some(key), "{code} macos");
        }
    }
}

#[test]
fn no_other_number_is_a_key() {
    let listed = |of: fn(&Row) -> Option<u32>| KEYS.iter().filter_map(of).count();
    let found = |find: &dyn Fn(u32) -> Option<PhysicalKey>, up_to: u32| (0..=up_to).filter_map(find).count();
    assert_eq!(found(&PhysicalKey::from_evdev, 0x300), listed(|r| Some(r.1)));
    let scans = |scan: u32| {
        let scan = u16::try_from(scan).ok()?;
        PhysicalKey::from_windows_scan(scan, false).filter(|_| scan <= 0xff || scan >= 0xe000)
    };
    assert_eq!(found(&scans, 0xe0ff), listed(|r| r.2.map(u32::from)));
    let mac = |code: u32| PhysicalKey::from_macos(u16::try_from(code).ok()?);
    assert_eq!(found(&mac, 0x200), listed(|r| r.3.map(u32::from)));
}

#[test]
fn a_key_an_input_method_took_is_read_from_its_position() {
    let taken = |code| KeyEvent { code: Some(code), ..KeyEvent::new("Process") };
    let read = |code| taken(code).for_test(false).map(|e| e.key);
    assert_eq!(read(PhysicalKey::Space).as_deref(), Some(" "));
    assert_eq!(read(PhysicalKey::Enter).as_deref(), Some("Enter"));
    assert_eq!(read(PhysicalKey::NumpadEnter).as_deref(), Some("Enter"));
    assert_eq!(read(PhysicalKey::Backspace).as_deref(), Some("Backspace"));
    assert_eq!(read(PhysicalKey::KeyA), None);
}
