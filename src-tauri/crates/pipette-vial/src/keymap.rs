// SPDX-License-Identifier: GPL-2.0-or-later
//! Reading the whole keymap, for the load and probe sequences.

use pipette_protocol::BUFFER_FETCH_CHUNK;

use crate::error::ProtocolError;
use crate::protocol::{MAX_BUFFER_BYTES, Protocol};
use crate::transport::Transport;

/// Size of the keymap buffer in bytes, two per key, or `None` past
/// [`MAX_BUFFER_BYTES`]: a request's offset is 16 bits, so a larger keymap
/// would wrap and read its start again. The TypeScript sequences read on.
/// Only a broken definition declares one.
pub(crate) fn keymap_bytes(layers: u8, rows: u32, cols: u32) -> Option<usize> {
    u64::from(layers)
        .checked_mul(u64::from(rows))
        .and_then(|n| n.checked_mul(u64::from(cols)))
        .and_then(|n| n.checked_mul(2))
        .and_then(|n| usize::try_from(n).ok())
        .filter(|&n| n <= MAX_BUFFER_BYTES)
}

/// The first `total` bytes of the keymap buffer as big-endian keycodes,
/// layer-major then row-major.
pub(crate) fn read_keymap<T: Transport>(
    protocol: &Protocol<T>,
    total: usize,
) -> Result<Vec<u16>, ProtocolError> {
    let mut buffer = Vec::with_capacity(total);
    for offset in (0..total).step_by(BUFFER_FETCH_CHUNK) {
        let size = BUFFER_FETCH_CHUNK.min(total - offset);
        buffer.extend(protocol.get_keymap_buffer(offset as u16, size as u8)?);
    }
    Ok(buffer.chunks_exact(2).map(|pair| u16::from_be_bytes([pair[0], pair[1]])).collect())
}
