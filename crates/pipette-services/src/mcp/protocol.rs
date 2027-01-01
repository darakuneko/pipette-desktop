// SPDX-License-Identifier: GPL-2.0-or-later
//! The bridge's side of the wire format (crates/pipette-mcp-wire), shared
//! with the MCP sidecar.

pub use pipette_mcp_wire::{
    BridgeError, ClientCancel, ClientRequest, ErrorCode, Outcome, ToolKind, reply_line,
};

pub fn tool_kind(tool: &str) -> Option<ToolKind> {
    // A write tool only the bridge's tests use.
    #[cfg(test)]
    if tool == "test_write" {
        return Some(ToolKind::Write);
    }
    pipette_mcp_wire::tool_kind(tool)
}

/// Compares the tokens without stopping at the first difference.
pub fn token_matches(given: &str, expected: &str) -> bool {
    given.len() == expected.len()
        && given.bytes().zip(expected.bytes()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}
