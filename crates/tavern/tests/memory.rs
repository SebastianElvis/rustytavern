//! The tests update the chat memory with a scripted model and read it in the next prompt.

use rustytavern::{
    Result,
    card::Card,
    prompt::PromptOptions,
    runtime::{Runtime, memory},
    session::{Generation, GenerationStatus, Persona, Session},
    store::{SqliteStore, StoreBackend},
};
use serde_json::json;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

mod common;
use common::{Script, text};

async fn reply(runtime: &Runtime, id: &str, message: &str) -> Result<Generation> {
    let mut turn = runtime.start(id, message, None, Default::default()).await?;
    while turn.events.recv().await.is_some() {}
    turn.wait().await
}

#[tokio::test]
async fn the_memory_updates_after_the_interval_and_enters_the_next_prompt() -> Result<()> {
    let script = Script {
        turns: vec![
            vec![text("Welcome to the lighthouse.")],
            vec![text(
                "<summary>Alex arrived at the lighthouse.</summary>\n<facts>\n- Alex likes tea.\n</facts>",
            )],
        ],
        ..Default::default()
    }
    .arc();
    let store = Arc::new(SqliteStore::memory()?);
    let mut session = chat(&store, Default::default());
    session.options.memory_interval = Some(2);
    let runtime = Runtime::new(store.clone()).with_provider(script.clone());
    runtime
        .configure_session(&session, Default::default())
        .await?;
    let id = session.id.as_str();
    assert!(!memory::due(store.as_ref(), id)?);
    assert_eq!(
        reply(&runtime, id, "Hello.").await?.status,
        GenerationStatus::Completed
    );
    assert!(memory::due(store.as_ref(), id)?);

    let token = CancellationToken::new();
    let result = runtime.update_memory(id, false, token.clone()).await?;
    assert_eq!(result["updated"], true);
    assert_eq!(result["pending"], 0);
    assert_eq!(result["memory"]["facts"], json!(["Alex likes tea."]));
    let sent = script.sent.lock().unwrap()[1].clone();
    assert!(sent.contains("Alex: Hello.") && sent.contains("Welcome to the lighthouse."));
    assert!(!memory::due(store.as_ref(), id)?);
    let again = runtime.update_memory(id, true, token).await?;
    assert_eq!(again["updated"], false);

    let plan = runtime.inspect(id, "Next.").await?;
    let position = |id: &str| plan.sections.iter().position(|s| s.id == id);
    let summary = position("plugin:memory:summary").unwrap();
    let facts = position("plugin:memory:facts").unwrap();
    let history = position(&format!("history:{}", plan.history_ids[0])).unwrap();
    assert!(summary < facts && facts < history);
    assert!(plan.sections[summary].text.contains("Alex arrived"));
    assert!(plan.sections[facts].text.contains("- Alex likes tea."));
    Ok(())
}

use memory::{Checkpoint, Memory};
use rustytavern::prompt::{MemoryPosition, MemorySettings};
use rustytavern::session::Role;

fn chat(store: &SqliteStore, settings: MemorySettings) -> Session {
    let card = Card::import(include_bytes!("fixtures/synthetic/card-v3.json")).unwrap();
    let persona = Persona::new("Alex".into(), "Visitor.".into()).unwrap();
    store.save_card(&card).unwrap();
    store.save_persona(&persona).unwrap();
    store
        .create_session(
            &Session {
                id: String::new(),
                character_id: card.id,
                persona_id: persona.id,
                worldbook_ids: vec![],
                provider: "mock".into(),
                model: "mock".into(),
                head: None,
                version: 0,
                accept_reduced: false,
                composition: json!({}),
                title: None,
                hidden: vec![],
                options: PromptOptions {
                    memory: Some(settings),
                    memory_interval: Some(0),
                    ..Default::default()
                },
            },
            Some("The lighthouse hides a sapphire."),
        )
        .unwrap()
}

#[test]
fn old_memory_stays_in_its_chat_and_restores_on_its_branch() -> Result<()> {
    let store = SqliteStore::memory()?;
    let first = chat(&store, Default::default());
    let second = chat(&store, Default::default());
    let key = format!("session:{}", first.id);
    let shared = format!("facts:{}:{}", first.character_id, first.persona_id);
    store.state_write(
        memory::NAMESPACE,
        &key,
        &json!({"through":first.head,"summary":"Earlier."}),
    )?;
    store.state_write(memory::NAMESPACE, &shared, &json!({"facts":["Tea"]}))?;
    assert!(Memory::load(&store, &second)?.is_empty());
    let mut memory = Memory::load(&store, &first)?;
    assert_eq!(memory.facts, ["Tea"]);
    let history = store.history(&first.id)?;
    let stale = Checkpoint::read(&store, &first, &history, false)?;
    memory.summary = "Later.".into();
    memory.facts = vec!["Coffee".into()];
    memory.save(&store, &first)?;
    assert!(stale.save(&store, &first, &history, false).is_err());
    let earlier = Checkpoint::read(&store, &first, &history, true)?;
    assert_eq!(earlier.memory.summary, "Earlier.");
    assert_eq!(earlier.memory.facts, ["Tea"]);
    earlier.save(&store, &first, &history, true)?;
    assert_eq!(Memory::load(&store, &first)?, earlier.memory);
    let head = first.head.as_ref().unwrap();
    store.edit(&first.id, head, "A different greeting.")?;
    assert!(Memory::load(&store, &first)?.is_empty());
    let original = store.select_head(&first.id, head)?;
    assert_eq!(Memory::load(&store, &original)?, earlier.memory);
    store.delete_session(&first.id)?;
    assert!(store.state_read(memory::NAMESPACE, &key)?.is_none());
    Ok(())
}

#[tokio::test]
async fn rig_compacts_the_prompt_and_replay_keeps_the_same_messages() -> Result<()> {
    let store = Arc::new(SqliteStore::memory()?);
    let settings = MemorySettings {
        token_interval: 1,
        keep_recent_tokens: 0,
        position: MemoryPosition::Depth,
        depth: 1,
        role: Role::User,
        template: "Earlier: {{summary}}".into(),
        target_words: 56,
        response_tokens: 91,
        prompt: "Tell {{user}} in {{words}} words.".into(),
        facts: false,
        ..Default::default()
    };
    let session = chat(&store, settings);
    let script = Script {
        turns: vec![
            vec![text("Welcome.")],
            vec![text("<summary>They met.</summary>")],
            vec![text("Next.")],
        ],
        ..Default::default()
    }
    .arc();
    let runtime = Runtime::new(store.clone()).with_provider(script.clone());
    runtime
        .configure_session(&session, Default::default())
        .await?;
    let id = &session.id;
    reply(&runtime, id, &"Hello.".repeat(400)).await?;
    assert!(memory::due(store.as_ref(), id)?);
    runtime.update_memory(id, false, Default::default()).await?;
    assert!(script.sent.lock().unwrap()[1].contains("Tell Alex in 56 words."));
    assert_eq!(script.requests.lock().unwrap()[1]["max_tokens"], 91);
    let full = runtime.inspect(id, "Where?").await?;
    assert_eq!(full.history_ids.len(), 3);
    let mut tight = store.session(id)?;
    tight.options.context_limit =
        full.input_units + full.output_reserve + full.protocol_margin - 512;
    runtime
        .configure_session(&tight, Default::default())
        .await?;
    let plan = runtime.inspect(id, "Where?").await?;
    assert_eq!(plan.history_ids.len(), 1);
    let i = plan
        .sections
        .iter()
        .position(|s| s.id == "current_user")
        .unwrap();
    assert_eq!(plan.sections[i - 1].text, "Earlier: They met.");
    assert_eq!(plan.sections[i - 1].role, Role::User);
    assert_eq!(
        plan.omissions
            .iter()
            .filter(|o| o.reason == "memory_summary")
            .count(),
        2
    );
    assert_eq!(store.history(id).unwrap().len(), 3);
    let turn = reply(&runtime, id, "Where?").await?;
    let target = store.session(id)?;
    Memory::default().save(store.as_ref(), &target).unwrap();
    assert_eq!(runtime.replay(&turn.id).await?.plan.hash, plan.hash);
    Ok(())
}

#[tokio::test]
async fn a_paused_chat_accepts_manual_updates_and_a_word_trigger_obeys_the_batch_limit()
-> Result<()> {
    let store = Arc::new(SqliteStore::memory()?);
    let settings = MemorySettings {
        word_interval: 2,
        max_messages: 1,
        paused: true,
        ..Default::default()
    };
    let session = chat(&store, settings);
    let script = Script {
        turns: vec![
            vec![text("A lantern.")],
            vec![text("<summary>They met.</summary>")],
            vec![text("<summary>They talked.</summary>")],
        ],
        ..Default::default()
    }
    .arc();
    let runtime = Runtime::new(store.clone()).with_provider(script.clone());
    runtime
        .configure_session(&session, Default::default())
        .await?;
    let id = &session.id;
    reply(&runtime, id, "My light.").await?;
    assert!(!memory::due(store.as_ref(), id)?);
    let result = runtime.update_memory(id, true, Default::default()).await?;
    assert_eq!(result["pending"], 2);
    let mut session = store.session(id)?;
    session.options.memory.as_mut().unwrap().paused = false;
    runtime
        .configure_session(&session, Default::default())
        .await?;
    assert!(memory::due(store.as_ref(), id)?);
    let result = runtime.update_memory(id, false, Default::default()).await?;
    assert_eq!(result["pending"], 1);
    assert!(script.sent.lock().unwrap()[2].contains("They met."));
    Ok(())
}

#[tokio::test]
async fn local_recall_finds_old_visible_messages_beyond_the_history_limit() -> Result<()> {
    let store = Arc::new(SqliteStore::memory()?);
    let settings = MemorySettings {
        vectors: true,
        query_messages: 1,
        retain: 1,
        threshold: 0.1,
        vector_position: MemoryPosition::BeforeMain,
        ..Default::default()
    };
    let mut session = chat(&store, settings);
    session.options.history_limit = 1;
    let runtime =
        Runtime::new(store.clone()).with_provider(Script::new(vec![text("The sea.")]).arc());
    runtime
        .configure_session(&session, Default::default())
        .await?;
    let id = &session.id;
    reply(&runtime, id, "Water.").await?;
    let plan = runtime.inspect(id, "sapphire").await?;
    assert_eq!(plan.sections[0].id, "plugin:memory:recall");
    assert!(plan.sections[0].text.contains("lighthouse"));
    let turn = reply(&runtime, id, "sapphire").await?;
    store.hide_message(id, session.head.as_ref().unwrap(), true)?;
    assert!(
        !runtime
            .inspect(id, "sapphire")
            .await?
            .sections
            .iter()
            .any(|s| s.text.contains("hides a sapphire"))
    );
    assert_eq!(runtime.replay(&turn.id).await?.plan.hash, plan.hash);
    Ok(())
}

#[tokio::test]
async fn retry_resumes_at_the_last_matching_summary_and_uses_only_new_messages() -> Result<()> {
    let store = Arc::new(SqliteStore::memory()?);
    let session = chat(&store, Default::default());
    let script = Script {
        turns: vec![
            vec![text("Discarded reply.")],
            vec![text("Replacement reply.")],
            vec![text(
                "<summary>New summary.</summary><facts>Updated fact.</facts>",
            )],
        ],
        ..Default::default()
    }
    .arc();
    let runtime = Runtime::new(store.clone()).with_provider(script.clone());
    runtime
        .configure_session(&session, Default::default())
        .await?;
    let id = &session.id;
    let legacy = |summary: &str, fact: &str| -> Result<()> {
        let through = store.session(id)?.head;
        store.state_write(
            memory::NAMESPACE,
            &format!("session:{id}"),
            &json!({"summary":summary,"through":through}),
        )?;
        store.state_write(
            memory::NAMESPACE,
            &format!("facts:{}:{}", session.character_id, session.persona_id),
            &json!({"facts":[fact]}),
        )?;
        Ok(())
    };
    legacy("Valid summary.", "Valid fact.")?;
    reply(&runtime, id, "Recent question.").await?;
    let old = store.session(id)?.head.unwrap();
    legacy("Discarded summary.", "Discarded fact.")?;
    runtime
        .regenerate(id, Default::default())
        .await?
        .wait()
        .await?;
    runtime.update_memory(id, true, Default::default()).await?;
    {
        let requests = script.sent.lock().unwrap();
        for request in &requests[1..] {
            assert!(request.contains("Valid summary.") && request.contains("Valid fact."));
            assert!(!request.contains("Discarded"));
            assert!(request.contains("Recent question."));
        }
        assert!(requests[2].contains("Replacement reply."));
        assert!(!requests[2].contains("hides a sapphire"));
    }
    let original = store.select_head(id, &old)?;
    let memory = Memory::load(store.as_ref(), &original)?;
    assert_eq!(memory.summary, "Discarded summary.");
    assert_eq!(memory.facts, ["Discarded fact."]);
    let hidden = store.hide_message(id, session.head.as_ref().unwrap(), true)?;
    assert!(Memory::load(store.as_ref(), &hidden)?.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_late_summary_accepts_new_turns_but_rejects_a_replacement() -> Result<()> {
    let store = Arc::new(SqliteStore::memory()?);
    let mut session = chat(&store, Default::default());
    session.options.memory_interval = Some(1);
    let model = Script::new(vec![text("Welcome.")]).arc();
    let runtime = Runtime::new(store.clone()).with_provider(model);
    let original = runtime
        .configure_session(&session, Default::default())
        .await?;
    let id = &original.id;
    let checked = store.checked(Some(original.version), None);
    let source = checked.history(id)?;
    let mut job = Checkpoint::read(&checked, &original, &source, false)?;
    job.memory.summary = "The lighthouse.".into();
    job.memory.through = original.head.clone();
    reply(&runtime, id, "Hello.").await?;
    assert_eq!(job.save(&checked, &original, &source, false)?, 2);
    let now = store.session(id)?;
    let history = store.history(id)?;
    let job = Checkpoint::read(store.as_ref(), &now, &history, false)?;
    assert_eq!(job.memory.pending(&history), &history[1..]);
    store.edit(id, now.head.as_ref().unwrap(), "A different reply.")?;
    assert_eq!(
        job.save(store.as_ref(), &now, &history, false)
            .unwrap_err()
            .code,
        "session_conflict"
    );
    let model = Script::new(vec![text("<summary>Late.</summary>")]).arc();
    let stale = Runtime::new(Arc::new(checked)).with_provider(model);
    let result = stale.update_memory(id, false, Default::default()).await?;
    assert_eq!(result["superseded"], true);
    assert_eq!(
        Memory::load(store.as_ref(), &store.session(id)?)?,
        job.memory
    );
    Ok(())
}
