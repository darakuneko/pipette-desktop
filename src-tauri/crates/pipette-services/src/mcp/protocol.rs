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

#[cfg(test)]
mod tests {
    use pipette_mcp_wire::TOOLS;

    /// `TOOLS` names the same tools as `MCP_TOOLS`
    /// (src/renderer/mcp/mcp-tool-registry.ts), one `  name: …` line each.
    #[test]
    fn the_tools_are_the_ones_the_page_registers() {
        let registry = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../src/renderer/mcp/mcp-tool-registry.ts"),
        )
        .unwrap();
        let mut page: Vec<&str> = registry
            .lines()
            .skip_while(|l| !l.starts_with("export const MCP_TOOLS"))
            .skip(1)
            .take_while(|l| *l != "}")
            .filter_map(|l| l.strip_prefix("  ")?.split_once(':').map(|(name, _)| name))
            .collect();
        let mut ours: Vec<&str> = TOOLS.iter().map(|(name, _)| *name).collect();
        page.sort_unstable();
        ours.sort_unstable();
        assert!(!page.is_empty(), "no tools found in mcp-tool-registry.ts");
        assert_eq!(ours, page);
    }
}
