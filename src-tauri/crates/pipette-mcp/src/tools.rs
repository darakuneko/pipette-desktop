// SPDX-License-Identifier: GPL-2.0-or-later
//! The tools this server declares. Each is answered by the app (its kinds
//! are pipette_mcp_wire::TOOLS); a tool is added with one entry here and
//! one there.

use std::sync::Arc;

use rmcp::model::{JsonObject, Tool, ToolAnnotations};

pub struct ToolDef {
    pub name: &'static str,
    pub description: &'static str,
    /// The JSON Schema of the arguments, an object schema.
    pub input_schema: &'static str,
}

const NO_ARGUMENTS: &str = r#"{"type":"object","properties":{},"additionalProperties":false}"#;

pub const TOOLS: &[ToolDef] = &[ToolDef {
    name: "ping",
    description: "Checks that Pipette is running with its MCP integration on and answering. Returns { pong: true }.",
    input_schema: NO_ARGUMENTS,
}];

pub fn find(name: &str) -> Option<&'static ToolDef> {
    TOOLS.iter().find(|tool| tool.name == name)
}

/// The declarations as the MCP client lists them.
pub fn list() -> Vec<Tool> {
    TOOLS
        .iter()
        .map(|def| {
            let schema: JsonObject = serde_json::from_str(def.input_schema).unwrap_or_default();
            let read_only = pipette_mcp_wire::tool_kind(def.name) == Some(pipette_mcp_wire::ToolKind::Read);
            Tool::new(def.name, def.description, Arc::new(schema))
                .with_annotations(ToolAnnotations::new().read_only(read_only).open_world(false))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tools_are_the_ones_the_bridge_forwards() {
        let mut ours: Vec<&str> = TOOLS.iter().map(|tool| tool.name).collect();
        let mut bridge: Vec<&str> = pipette_mcp_wire::TOOLS.iter().map(|(name, _)| *name).collect();
        ours.sort_unstable();
        bridge.sort_unstable();
        assert_eq!(ours, bridge);
    }

    #[test]
    fn every_schema_is_an_object_schema() {
        for tool in TOOLS {
            let schema: serde_json::Value = serde_json::from_str(tool.input_schema).expect(tool.name);
            assert_eq!(schema["type"], "object", "{}", tool.name);
        }
    }
}
