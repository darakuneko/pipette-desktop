// SPDX-License-Identifier: GPL-2.0-or-later
//! The MCP server: lists the tools, the guide's resources and the prompts,
//! and forwards each tool call to the app.

use std::path::PathBuf;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, GetPromptRequestParams,
    GetPromptResponse, Implementation, ListPromptsResult, ListResourcesResult, ListToolsResult,
    PaginatedRequestParams, ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult, Resource,
    ResourceContents, ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::Value;

use crate::client::BridgeClient;
use crate::{guide, prompts, tools};

const INSTRUCTIONS: &str = "Pipette configures Vial keyboards and records typing statistics. The tools \
reach the running Pipette app (its MCP integration must be on in Settings → Tools); every change to the \
keyboard waits for the user's approval there, unless the user turned auto-approve on in Pipette. The keyboard tools act on the keyboard whose keymap Pipette \
is showing; when none is shown, ask the user to select a keyboard from the device list in Pipette to show its \
keymap. The resources pipette://guide/en/index and \
pipette://guide/ja/index list the sections of the operation guide.";

pub struct PipetteServer {
    client: BridgeClient,
}

impl PipetteServer {
    pub fn new(user_data: PathBuf) -> Self {
        Self { client: BridgeClient::new(user_data) }
    }

    /// Runs `name` in the app. A tool this server does not declare is a
    /// protocol error; every failure after that is a tool error the client
    /// shows.
    pub async fn call(
        &self,
        name: &str,
        arguments: Option<rmcp::model::JsonObject>,
    ) -> Result<CallToolResult, ErrorData> {
        let def = tools::find(name)
            .ok_or_else(|| ErrorData::invalid_params(format!("unknown tool: {name}"), None))?;
        let Some(kind) = pipette_mcp_wire::tool_kind(def.name) else {
            return Err(ErrorData::internal_error(format!("the bridge does not forward {name}"), None));
        };
        let args = arguments.map_or_else(|| Value::Object(Default::default()), Value::Object);
        Ok(match self.client.call(def.name, kind, args).await {
            Ok(result) => CallToolResult::success(vec![ContentBlock::text(result.to_string())]),
            Err(error) => CallToolResult::error(vec![ContentBlock::text(error.message())]),
        })
    }
}

impl ServerHandler for PipetteServer {
    fn get_info(&self) -> ServerConfig {
        let capabilities =
            ServerCapabilities::builder().enable_tools().enable_resources().enable_prompts().build();
        ServerConfig::new(capabilities)
            .with_server_info(Implementation::new("pipette", env!("PIPETTE_APP_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(tools::list()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        // rmcp only cancels the token on the client's notifications/cancelled;
        // dropping the call is what tells the app to cancel the request.
        tokio::select! {
            result = self.call(&request.name, request.arguments) => result.map(Into::into),
            () = context.ct.cancelled() => Err(ErrorData::internal_error("the call was cancelled", None)),
        }
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        Ok(ListResourcesResult::with_all_items(resources()))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        let text = guide::read(&request.uri).ok_or_else(|| {
            ErrorData::resource_not_found(format!("no such resource: {}", request.uri), None)
        })?;
        let contents = ResourceContents::text(text, request.uri).with_mime_type("text/markdown");
        Ok(ReadResourceResult::new(vec![contents]).into())
    }

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, ErrorData> {
        Ok(ListPromptsResult::with_all_items(prompts::list()))
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, ErrorData> {
        prompts::get(&request.name, request.arguments.as_ref())
            .map(Into::into)
            .ok_or_else(|| ErrorData::invalid_params(format!("unknown prompt: {}", request.name), None))
    }
}

/// Each language's index, then its sections.
fn resources() -> Vec<Resource> {
    guide::LANGS
        .iter()
        .flat_map(|lang| {
            let index = Resource::new(guide::uri(lang, "index"), format!("guide-{lang}-index"))
                .with_title(format!("Operation guide ({lang}): sections"))
                .with_mime_type("text/markdown");
            let sections = guide::sections(lang).iter().map(move |section| {
                Resource::new(guide::uri(lang, &section.slug), format!("guide-{lang}-{}", section.slug))
                    .with_title(section.title.clone())
                    .with_mime_type("text/markdown")
            });
            std::iter::once(index).chain(sections)
        })
        .collect()
}

#[cfg(test)]
mod tests;
