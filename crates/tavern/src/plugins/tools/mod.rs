//! The tool plugins register `tools.NAME/1` services for the agent driver.
//! Each plugin requires its own grant.

#[cfg(feature = "mcp")]
pub(crate) mod mcp;
pub(crate) mod skills;
pub(crate) mod web;

use crate::provider::ToolDefinition;
use serde_json::Value;

const MAX_DESCRIPTION_BYTES: usize = 16_384;

fn definition(name: &str, description: &str, parameters: Value) -> ToolDefinition {
    let mut description = description.to_owned();
    if description.len() > MAX_DESCRIPTION_BYTES {
        let mut end = MAX_DESCRIPTION_BYTES;
        while !description.is_char_boundary(end) {
            end -= 1;
        }
        description.truncate(end);
    }
    ToolDefinition {
        name: name.into(),
        description,
        parameters,
    }
}

use crate::{
    Error, Result,
    agent::{AgentTool, ToolSet},
    config::Application,
    media::{MediaInput, MediaKind},
    plugin::PluginContext,
};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

pub(super) fn media(context: &mut PluginContext, app: Arc<Application>) -> Result<()> {
    let mut tools = ToolSet::new();
    for kind in [MediaKind::Image, MediaKind::Video] {
        if app.media_config()?.default_profile(kind).is_some() {
            tools.push(Arc::new(Generate(app.clone(), kind)));
        }
    }
    context.register("tools.media/1", Arc::new(tools))
}
struct Generate(Arc<Application>, MediaKind);
#[async_trait::async_trait]
impl AgentTool for Generate {
    fn definition(&self) -> ToolDefinition {
        definition(
            match self.1 {
                MediaKind::Image => "generate_image",
                MediaKind::Video => "generate_video",
            },
            "Queue one illustration or clip of the current scene only when the user requests it. Describe the requested visual changes.",
            serde_json::json!({"type":"object","properties":{"prompt":{"type":"string"}},"required":["prompt"],"additionalProperties":false}),
        )
    }
    async fn call(&self, _: Value, _: CancellationToken) -> Result<String> {
        Err(Error::new(
            "capability_denied",
            "Media tools require a chat turn.",
        ))
    }
    async fn call_for(
        &self,
        generation: &str,
        args: Value,
        cancel: CancellationToken,
    ) -> Result<String> {
        let g = self.0.store.generation(generation)?;
        let prompt = args["prompt"]
            .as_str()
            .ok_or_else(|| Error::new("invalid_input", "The tool needs a prompt."))?;
        let mut job = self.0.prepare_media(
            &g.session_id,
            self.1,
            MediaInput {
                message: Some(g.user_node),
                prompt: Some(prompt.into()),
                ..Default::default()
            },
        )?;
        if cancel.is_cancelled() {
            return Err(Error::new("cancelled", "The user cancelled the request."));
        }
        job.origin = "tool".into();
        self.0.store.save_media(&job, None)?;
        Ok(format!("The media job {} is in the queue.", job.id))
    }
}
