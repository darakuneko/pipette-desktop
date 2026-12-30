// SPDX-License-Identifier: GPL-2.0-or-later
// Where the crate stops and the TypeScript reads or writes on: sizes that do
// not fit the wire's offsets and indices, and an oversized definition.

#![allow(clippy::unwrap_used)]

use std::cell::RefCell;

use pipette_vial::{
    Definition, DefinitionError, Geometry, HidError, LoadCause, LoadError, LoadFailure, LoadPhase,
    LoadedKeyboard, MAX_COMPRESSED_SIZE, MSG_LEN, ProbeError, ProbeGeometry, ProbeResult, Protocol,
    ProtocolError, Report, Transport, load_keyboard, run_probe_sequence,
};

const KEYMAP_REQUEST: u8 = 0x12;
const MACRO_WRITE: u8 = 0x0f;

/// A Vial protocol 3 keyboard with an empty keymap, keeping what it is sent.
struct Keyboard {
    definition: Vec<u8>,
    /// The size it reports for the definition.
    definition_size: u32,
    layers: u8,
    requests: RefCell<Vec<Report>>,
}

impl Keyboard {
    fn new(layers: u8) -> Self {
        let mut definition = Vec::new();
        lzma_rs::lzma_compress(&mut &b"{}"[..], &mut definition).unwrap();
        let definition_size = definition.len() as u32;
        Self { definition, definition_size, layers, requests: RefCell::default() }
    }

    fn sent(&self, command: u8) -> usize {
        self.requests.borrow().iter().filter(|r| r[0] == command).count()
    }

    fn definition_blocks_sent(&self) -> usize {
        self.requests.borrow().iter().filter(|r| r[..2] == [0xfe, 0x02]).count()
    }
}

impl Transport for Keyboard {
    fn send_receive(&self, data: &[u8]) -> Result<Report, HidError> {
        let mut request = [0; MSG_LEN];
        request[..data.len()].copy_from_slice(data);
        self.requests.borrow_mut().push(request);
        let mut response = [0; MSG_LEN];
        match (request[0], request[1]) {
            (0x11, _) => response[1] = self.layers,
            (0xfe, 0x00) => response[0] = 3,
            (0xfe, 0x01) => response[..4].copy_from_slice(&self.definition_size.to_le_bytes()),
            (0xfe, 0x02) => {
                let block = u32::from_le_bytes([request[2], request[3], request[4], request[5]]);
                let rest = self.definition.iter().skip(block as usize * MSG_LEN);
                for (to, from) in response.iter_mut().zip(rest) {
                    *to = *from;
                }
            }
            _ => {}
        }
        Ok(response)
    }
}

fn load(keyboard: &Keyboard, rows: u32, cols: u32, encoder_count: u32) -> Result<LoadedKeyboard, LoadError> {
    let geometry = |_: &Definition| Ok(Geometry { rows, cols, encoder_count });
    load_keyboard(&Protocol::new(keyboard), &geometry, &mut |_| {})
}

fn probe(keyboard: &Keyboard, rows: u32, cols: u32) -> Result<ProbeResult, ProbeError> {
    let geometry = |_: &Definition| Ok(ProbeGeometry { rows, cols, encoder_indices: Vec::new() });
    run_probe_sequence(keyboard, &geometry)
}

fn assert_too_large(result: Result<LoadedKeyboard, LoadError>) {
    let error = result.unwrap_err();
    assert!(matches!(error.cause, LoadCause::TooLarge), "{error}");
    assert_eq!((error.reason, error.phase), (LoadFailure::LoadFailed, LoadPhase::Keymap));
}

/// The offset of the last keymap request.
fn last_keymap_offset(keyboard: &Keyboard) -> u16 {
    let requests = keyboard.requests.borrow();
    let last = requests.iter().rfind(|r| r[0] == KEYMAP_REQUEST).unwrap();
    u16::from_be_bytes([last[1], last[2]])
}

// 4 layers of 64 x 64 keys are 32 KiB, and of 64 x 128 exactly 64 KiB.

#[test]
fn load_reads_a_keymap_up_to_the_last_offset_and_refuses_a_larger_one() {
    let keyboard = Keyboard::new(4);
    assert_eq!(load(&keyboard, 64, 128, 0).unwrap().keymap.len(), 1 << 15);
    assert_eq!(last_keymap_offset(&keyboard), 65520);

    let keyboard = Keyboard::new(4);
    assert_too_large(load(&keyboard, 64, 129, 0));
    assert_eq!(keyboard.sent(KEYMAP_REQUEST), 0);
}

#[test]
fn load_reads_as_many_encoders_as_one_byte_can_index() {
    let keyboard = Keyboard::new(1);
    assert_eq!(load(&keyboard, 1, 1, 256).unwrap().encoders.len(), 256);
    assert_too_large(load(&Keyboard::new(1), 1, 1, 257));
}

#[test]
fn probe_reads_a_keymap_up_to_the_last_offset_and_refuses_a_larger_one() {
    let keyboard = Keyboard::new(4);
    assert_eq!(probe(&keyboard, 64, 128).unwrap().keymap.len(), 1 << 15);
    assert_eq!(last_keymap_offset(&keyboard), 65520);

    let keyboard = Keyboard::new(4);
    assert!(matches!(probe(&keyboard, 64, 129), Err(ProbeError::TooLarge)));
    assert_eq!(keyboard.sent(KEYMAP_REQUEST), 0);
}

#[test]
fn an_oversized_definition_is_refused_before_any_block_is_read() {
    let mut keyboard = Keyboard::new(1);
    keyboard.definition_size = MAX_COMPRESSED_SIZE as u32 + 1;
    let error = probe(&keyboard, 1, 1).unwrap_err();
    assert!(matches!(error, ProbeError::Definition(DefinitionError::Decompress)), "{error}");
    assert_eq!(keyboard.definition_blocks_sent(), 0);

    let error = load(&keyboard, 1, 1, 0).unwrap_err();
    assert_eq!((error.reason, error.phase), (LoadFailure::NotVial, LoadPhase::Definition));
    assert_eq!(keyboard.definition_blocks_sent(), 0);
}

#[test]
fn macro_data_past_the_last_offset_is_not_sent() {
    let keyboard = Keyboard::new(1);
    let error = Protocol::new(&keyboard).set_macro_buffer(&vec![1; (1 << 16) + 1]).unwrap_err();
    assert!(matches!(error, ProtocolError::MacroBufferTooLarge(65537)), "{error}");
    assert_eq!(keyboard.requests.borrow().len(), 0);

    Protocol::new(&keyboard).set_macro_buffer(&vec![1; 1 << 16]).unwrap();
    assert_eq!(keyboard.sent(MACRO_WRITE), 2341);
}
