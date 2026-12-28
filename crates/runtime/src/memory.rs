//! Each chat owns its summary, facts and revision history.
mod compaction;
pub use compaction::{batch, compact_count, request, tokens};
pub mod vectors;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::session::{
    Message, Role, Session,
    prompt::{MemoryPosition, MemorySettings, PromptPlan, Section},
    store::StoreBackend,
};
use rustytavern_core::{Error, Result, digest};

pub const NAMESPACE: &str = "rustytavern.memory";
const MAX_INPUT_BYTES: usize = 48 * 1024;
const MAX_SUMMARY_BYTES: usize = 16 * 1024;
const MAX_FACTS: usize = 40;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub through: Option<String>,
    pub facts: Vec<String>,
}

pub fn legacy_facts(store: &dyn StoreBackend, session: &Session) -> Result<Vec<String>> {
    let key = facts_key(session);
    match store.state_read(NAMESPACE, &key)? {
        Some(v) => Ok(serde_json::from_value(v["facts"].clone())?),
        None => Ok(Vec::new()),
    }
}

fn facts_key(session: &Session) -> String {
    format!("facts:{}:{}", session.character_id, session.persona_id)
}

fn prefix(history: &[Message], through: Option<&str>) -> Option<String> {
    let count = match through {
        None => 0,
        Some(id) => history.iter().position(|m| m.id == id)? + 1,
    };
    Some(digest(
        history[..count]
            .iter()
            .map(|m| m.id.as_str())
            .collect::<Vec<_>>()
            .join("\n")
            .as_bytes(),
    ))
}

/// The store keeps each checkpoint in a separate state revision.
pub struct Checkpoint {
    pub memory: Memory,
    pub revision: i64,
    pub previous: i64,
}

impl Checkpoint {
    pub fn read(
        store: &dyn StoreBackend,
        session: &Session,
        history: &[Message],
        restore: bool,
    ) -> Result<Self> {
        let key = format!("session:{}", session.id);
        let mut record = store.state_record(NAMESPACE, &key)?;
        let revision = record.as_ref().map_or(0, |r| r.0);
        let mut result: Option<Self> = None;
        let mut skip = restore;
        while let Some((index, value)) = record {
            let mut memory: Memory = serde_json::from_value(value.clone())?;
            let version = value.get("schema_version");
            if version.is_some_and(|v| v != 2) {
                return Err(Error::new(
                    "unsupported_memory_version",
                    "The memory requires another version.",
                ));
            }
            let mut previous = value["previous"]
                .as_i64()
                .unwrap_or(index - 1)
                .clamp(0, index - 1);
            let through = memory.through.as_deref();
            let valid = if version.is_some() {
                prefix(history, through).is_some_and(|hash| value["prefix"] == hash)
            } else {
                // A hidden ancestor breaks the parent chain of a legacy summary.
                through.is_none_or(|id| {
                    history
                        .iter()
                        .take_while(|m| {
                            m.parent_id
                                .as_ref()
                                .is_none_or(|p| !session.hidden.contains(p))
                        })
                        .any(|m| m.id == id)
                })
            };
            if valid {
                if skip {
                    skip = false;
                } else if let Some(mut found) = result {
                    found.previous = index;
                    return Ok(found);
                } else {
                    // Version 1 wrote the matching facts immediately after each summary.
                    if version.is_none()
                        && let Some((name, facts)) =
                            store.state_following(NAMESPACE, &key, index)?
                        && name == facts_key(session)
                    {
                        memory.facts = serde_json::from_value(facts["facts"].clone())?;
                    }
                    result = Some(Self {
                        memory,
                        revision,
                        previous: 0,
                    });
                }
            } else {
                // A restore on another branch must not skip this branch's revisions.
                previous = index - 1;
            }
            if previous == 0 {
                break;
            }
            record = store.state_before(NAMESPACE, &key, previous + 1)?;
        }
        if restore && result.is_none() {
            return Err(Error::new(
                "no_previous_memory",
                "This branch has no earlier memory.",
            ));
        }
        Ok(result.unwrap_or(Self {
            memory: Memory::default(),
            revision,
            previous: 0,
        }))
    }
    pub fn save(
        &self,
        store: &dyn StoreBackend,
        session: &Session,
        history: &[Message],
        restore: bool,
    ) -> Result<()> {
        let mut value = json!(self.memory);
        value["schema_version"] = json!(2);
        value["prefix"] = json!(prefix(history, self.memory.through.as_deref()).ok_or_else(stale)?);
        value["previous"] = json!(if restore {
            self.previous
        } else {
            self.revision
        });
        if store.session(&session.id)?.version != session.version {
            return Err(stale());
        }
        store.state_write_if(
            NAMESPACE,
            &format!("session:{}", session.id),
            Some(self.revision),
            &value,
        )?;
        Ok(())
    }
}

fn stale() -> Error {
    Error::new("session_conflict", "The chat changed. Reload the memory.")
}

impl Memory {
    pub fn load(store: &dyn StoreBackend, session: &Session) -> Result<Self> {
        Self::for_history(store, session, &visible(store, session)?)
    }
    pub fn for_history(
        store: &dyn StoreBackend,
        session: &Session,
        history: &[Message],
    ) -> Result<Self> {
        let settings = session.options.memory_settings();
        if !settings.enabled {
            return Ok(Self::default());
        }
        let mut memory = Checkpoint::read(store, session, history, false)?.memory;
        if !settings.facts {
            memory.facts.clear();
        }
        Ok(memory)
    }
    pub fn save(&self, store: &dyn StoreBackend, session: &Session) -> Result<()> {
        let history = visible(store, session)?;
        let mut checkpoint = Checkpoint::read(store, session, &history, false)?;
        checkpoint.memory = self.clone();
        checkpoint.save(store, session, &history, false)
    }
    pub fn pending<'a>(&self, history: &'a [Message]) -> &'a [Message] {
        let start = self
            .through
            .as_ref()
            .and_then(|id| history.iter().position(|m| &m.id == id))
            .map_or(0, |i| i + 1);
        &history[start..]
    }
    pub fn is_empty(&self) -> bool {
        self.summary.is_empty() && self.facts.is_empty()
    }
    pub fn inject(&self, plan: &mut PromptPlan, settings: &MemorySettings) -> Result<()> {
        let mut sections = Vec::new();
        if !self.summary.is_empty() {
            sections.push(section(
                "summary",
                settings.template.replace("{{summary}}", &self.summary),
                settings.role.clone(),
            ));
        }
        if settings.facts && !self.facts.is_empty() {
            sections.push(section(
                "facts",
                format!("[Facts to remember]\n- {}", self.facts.join("\n- ")),
                settings.role.clone(),
            ));
        }
        insert(plan, sections, settings.position, settings.depth)
    }
}

fn section(id: &str, text: String, role: Role) -> Section {
    Section {
        id: format!("plugin:memory:{id}"),
        role,
        source: "memory".into(),
        mandatory: false,
        units: text.len() + 4,
        text,
    }
}
fn insert(
    plan: &mut PromptPlan,
    sections: Vec<Section>,
    position: MemoryPosition,
    depth: usize,
) -> Result<()> {
    let chat = |s: &Section| s.source == "history" || s.id == "current_user";
    let first = || {
        plan.sections
            .iter()
            .position(chat)
            .unwrap_or(plan.sections.len())
    };
    let at = match position {
        MemoryPosition::BeforeMain => 0,
        MemoryPosition::AfterMain => plan
            .sections
            .iter()
            .position(|s| s.id == "main")
            .map_or(0, |i| i + 1),
        MemoryPosition::BeforeHistory => first(),
        MemoryPosition::Depth if depth == 0 => plan
            .sections
            .iter()
            .rposition(chat)
            .map_or_else(first, |i| i + 1),
        MemoryPosition::Depth => plan
            .sections
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, s)| chat(s))
            .nth(depth - 1)
            .map_or_else(first, |(i, _)| i),
    };
    plan.sections.splice(at..at, sections);
    plan.refresh()
}

pub fn words(messages: &[Message]) -> usize {
    messages
        .iter()
        .map(|m| m.text.split_whitespace().count())
        .sum()
}

pub fn ready(session: &Session, pending: &[Message]) -> bool {
    let options = session.options.memory_settings();
    let interval = session.options.memory_interval();
    options.enabled
        && !options.paused
        && (interval > 0 && pending.len() >= interval
            || options.word_interval > 0 && words(pending) >= options.word_interval
            || options.token_interval > 0 && tokens(pending) >= options.token_interval as u64)
}

fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let start = text.find(&format!("<{name}>"))? + name.len() + 2;
    let end = text[start..].find(&format!("</{name}>"))? + start;
    Some(text[start..end].trim())
}

/// The function reads the reply of an update. A reply without facts keeps the current facts.
pub fn parse(reply: &str, previous: &Memory, through: &str) -> Result<Memory> {
    let mut summary = tag(reply, "summary")
        .filter(|text| !text.is_empty())
        .ok_or_else(|| {
            Error::new(
                "invalid_memory_reply",
                "The model reply has no <summary> block.",
            )
        })?
        .to_owned();
    if summary.len() > MAX_SUMMARY_BYTES {
        let mut end = MAX_SUMMARY_BYTES;
        while !summary.is_char_boundary(end) {
            end -= 1;
        }
        summary.truncate(end);
    }
    let facts = match tag(reply, "facts") {
        Some(text) => text
            .lines()
            .map(|line| line.trim().trim_start_matches(['-', '*']).trim())
            .filter(|line| !line.is_empty())
            .take(MAX_FACTS)
            .map(str::to_owned)
            .collect(),
        None => previous.facts.clone(),
    };
    Ok(Memory {
        summary,
        through: Some(through.to_owned()),
        facts,
    })
}

/// The function reports whether the memory of a session needs an update.
pub fn due(store: &dyn StoreBackend, session: &str) -> Result<bool> {
    let session = store.session(session)?;
    let history = visible(store, &session)?;
    let memory = Memory::for_history(store, &session, &history)?;
    Ok(ready(&session, memory.pending(&history)))
}

/// The function returns the history of the selected branch without the hidden messages.
pub fn visible(store: &dyn StoreBackend, session: &Session) -> Result<Vec<Message>> {
    let mut history = store.history(&session.id)?;
    history.retain(|m| !session.hidden.contains(&m.id));
    Ok(history)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(id: &str, role: Role, text: &str) -> Message {
        Message {
            id: id.into(),
            parent_id: None,
            role,
            text: text.into(),
            generation_id: None,
        }
    }

    #[test]
    fn the_reply_sets_the_summary_and_the_facts() {
        let previous = Memory {
            facts: vec!["Kept.".into()],
            ..Default::default()
        };
        let memory = parse(
            "Note.\n<summary>\nThey met.\n</summary>\n<facts>\n- Alex likes tea.\n* Lumen keeps a lighthouse.\n\n</facts>",
            &previous,
            "m9",
        )
        .unwrap();
        assert_eq!(memory.summary, "They met.");
        assert_eq!(
            memory.facts,
            ["Alex likes tea.", "Lumen keeps a lighthouse."]
        );
        assert_eq!(memory.through.as_deref(), Some("m9"));
        let kept = parse("<summary>S</summary>", &previous, "m9").unwrap();
        assert_eq!(kept.facts, ["Kept."]);
        assert_eq!(
            parse("No memory.", &previous, "m9").unwrap_err().code,
            "invalid_memory_reply"
        );
    }

    #[test]
    fn one_update_reads_the_oldest_messages_up_to_the_limit() {
        let long = "x".repeat(MAX_INPUT_BYTES / 2 + 1);
        let pending = [
            message("a", Role::User, &long),
            message("b", Role::Assistant, &long),
        ];
        assert_eq!(batch(&pending).len(), 1);
        assert_eq!(batch(&pending[..0]).len(), 0);
    }
}
