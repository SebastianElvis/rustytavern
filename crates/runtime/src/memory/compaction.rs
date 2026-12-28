//! Rig plans the summary. The chat store owns message IDs and revisions.
use super::{MAX_FACTS, MAX_INPUT_BYTES, Memory, MemorySettings, Message, Role, Session};
use crate::provider::{ProviderKind, catalog::vendor};
use rig_core::{catalog::ModelSpec, completion::Message as RigMessage};
use rig_memory::{
    CompactReason, CompactionPolicy, HeuristicTokenCounter, SummaryState,
    recent::{TokenBudget, view},
};
use rustytavern_core::{Error, Result};
use std::sync::Arc;

fn message(m: &Message, names: Option<&[String; 2]>) -> Arc<RigMessage> {
    let text = |i: usize| {
        names.map_or_else(
            || m.text.clone(),
            |names| format!("{}: {}", names[i], m.text),
        )
    };
    Arc::new(match m.role {
        Role::User => RigMessage::user(text(1)),
        Role::Assistant => RigMessage::assistant(text(0)),
        Role::System => RigMessage::system(m.text.clone()),
    })
}

pub fn tokens(messages: &[Message]) -> u64 {
    rig_memory::estimate_tokens(
        &messages
            .iter()
            .map(|m| message(m, None))
            .collect::<Vec<_>>(),
    )
}

/// The summary can replace only the prefix that it covers.
pub fn compact_count(memory: &Memory, history: &[Message], settings: &MemorySettings) -> usize {
    if memory.summary.is_empty() {
        return 0;
    }
    let covered = history.len() - memory.pending(history).len();
    let messages = history.iter().map(|m| message(m, None)).collect::<Vec<_>>();
    let policy = CompactionPolicy {
        keep_recent: settings.keep_recent_tokens,
        ..Default::default()
    };
    policy
        .cut(&messages, 0, &CompactReason::Threshold, None)
        .unwrap_or(0)
        .min(covered)
}

/// Rig selects the oldest pending messages first because this view runs in reverse order.
pub fn batch(pending: &[Message]) -> &[Message] {
    let reversed = pending
        .iter()
        .rev()
        .map(|m| message(m, None))
        .collect::<Vec<_>>();
    let budget = TokenBudget {
        max_tokens: MAX_INPUT_BYTES,
        counter: HeuristicTokenCounter::new(1.0, 4, 0),
    };
    let count = view(&reversed, &budget).len();
    &pending[..count.max(1).min(pending.len())]
}

pub fn request(
    memory: &Memory,
    messages: &[Message],
    names: &[String; 2],
    session: &Session,
    output: usize,
    force: bool,
) -> Result<[String; 2]> {
    let settings = session.options.memory_settings();
    let kind = session.configuration()?.provider_config.kind;
    let vendor = vendor(kind)
        .or_else(|| vendor(ProviderKind::OpenAi))
        .ok_or_else(|| Error::new("configuration", "The provider has no Rig protocol."))?;
    // The provider adapter checks the exact serialized size before dispatch.
    let spec = ModelSpec::new(vendor, &session.model);
    let mut policy = CompactionPolicy::default();
    let limits = &mut policy.summarizer.limits;
    limits.summary_tokens = output as u64;
    limits.unknown_window_chars = usize::MAX;
    let prompts = &mut policy.summarizer.prompts;
    prompts.system = crate::prompt::expand(
        &settings
            .prompt
            .replace("{{words}}", &settings.target_words.to_string()),
        &names[0],
        &names[1],
        None,
    )
    .into();
    prompts.initial = "Summarize the conversation.".into();
    prompts.update = "Update the previous summary with the new messages.".into();
    let mut format = "\nReturn the complete summary inside <summary>...</summary>.".to_owned();
    let mut state = SummaryState {
        summary: memory.summary.clone(),
        ..Default::default()
    };
    if settings.facts {
        format.push_str(&format!("\nReturn up to {MAX_FACTS} lasting facts in <facts>...</facts>, one per line. Keep true facts. Remove obsolete facts."));
        if !memory.facts.is_empty() {
            state
                .summary
                .push_str(&format!("\nCurrent facts:\n{}", memory.facts.join("\n")));
        }
    }
    prompts.format = format.into();
    let reason = if force {
        CompactReason::Asked {
            focus: String::new(),
        }
    } else {
        CompactReason::Threshold
    };
    let history = messages
        .iter()
        .map(|m| message(m, Some(names)))
        .collect::<Vec<_>>();
    let invalid = || {
        Error::new(
            "invalid_summary_plan",
            "Rig could not build the summary request.",
        )
    };
    let (_, request) = policy
        .plan(&state, &history, 0, history.len(), &spec, &reason)
        .map_err(|_| invalid())?;
    let input = request
        .chat_history
        .last()
        .and_then(|m| m.rag_text())
        .ok_or_else(invalid)?;
    Ok([
        request.system_instructions().unwrap_or_default().to_owned(),
        input,
    ])
}
