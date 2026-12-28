use super::{PromptOptions, Role};
use rustytavern_core::{Error, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryPosition {
    BeforeMain,
    AfterMain,
    #[default]
    BeforeHistory,
    Depth,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MemorySettings {
    pub schema_version: u8,
    pub enabled: bool,
    pub paused: bool,
    pub word_interval: usize,
    pub token_interval: usize,
    pub keep_recent_tokens: usize,
    pub target_words: usize,
    pub response_tokens: usize,
    pub max_messages: usize,
    pub prompt: String,
    pub facts: bool,
    pub template: String,
    pub position: MemoryPosition,
    pub depth: usize,
    pub role: Role,
    pub vectors: bool,
    pub embedding_model: String,
    pub query_messages: usize,
    pub retain: usize,
    pub matches: usize,
    pub threshold: f64,
    pub chunk_size: usize,
    pub vector_template: String,
    pub vector_position: MemoryPosition,
    pub vector_depth: usize,
}

impl Default for MemorySettings {
    fn default() -> Self {
        Self {
            schema_version: 2,
            enabled: true,
            paused: false,
            word_interval: 0,
            token_interval: 0,
            keep_recent_tokens: 2048,
            target_words: 400,
            response_tokens: 0,
            max_messages: 0,
            prompt: "Summarize the story of {{char}} and {{user}} in at most {{words}} words. Keep names, places, relationships, promises, and open plot threads. Use the past tense.".into(),
            facts: true,
            template: "[Summary of the earlier conversation]\n{{summary}}".into(),
            position: MemoryPosition::BeforeHistory,
            depth: 2,
            role: Role::System,
            vectors: false,
            embedding_model: String::new(),
            query_messages: 2,
            retain: 5,
            matches: 3,
            threshold: 0.25,
            chunk_size: 400,
            vector_template: "[Past events]\n{{messages}}".into(),
            vector_position: MemoryPosition::BeforeHistory,
            vector_depth: 2,
        }
    }
}

impl MemorySettings {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != 2 {
            return Err(Error::new(
                "unsupported_memory_version",
                "The memory settings require another version.",
            ));
        }
        if self.prompt.trim().is_empty()
            || !self.template.contains("{{summary}}")
            || !self.vector_template.contains("{{messages}}")
        {
            return Err(Error::new(
                "invalid_memory_template",
                "Enter a summary prompt. Keep {{summary}} and {{messages}} in their templates.",
            ));
        }
        if self.prompt.len() > 16384
            || self.template.len() > 4096
            || self.vector_template.len() > 4096
            || self.embedding_model.len() > 256
            || !(1..=10000).contains(&self.target_words)
            || !(1..=100).contains(&self.query_messages)
            || !(1..=50).contains(&self.matches)
            || !(32..=16384).contains(&self.chunk_size)
            || !(0.0..=1.0).contains(&self.threshold)
            || self.template.matches("{{summary}}").count() != 1
            || self.vector_template.matches("{{messages}}").count() != 1
        {
            return Err(Error::new(
                "invalid_memory_settings",
                "Use 1–10000 words, 1–100 query messages, 1–50 matches, 32–16384 characters per chunk and a threshold from 0 to 1. Use each placeholder once.",
            ));
        }
        Ok(())
    }
}

impl PromptOptions {
    /// Version 1 used a zero interval to disable memory.
    pub fn memory_settings(&self) -> MemorySettings {
        self.memory.clone().unwrap_or_else(|| MemorySettings {
            enabled: self.memory_interval() != 0,
            ..Default::default()
        })
    }
}
