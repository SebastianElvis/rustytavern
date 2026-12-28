//! The tests update the chat memory with a scripted model and read it in the next prompt.

use rustytavern::{
    card::Card,
    prompt::PromptOptions,
    provider::ProviderConfig,
    runtime::{Runtime, memory},
    session::{GenerationStatus, Persona, Session},
    store::{SqliteStore, StoreBackend},
};
use serde_json::json;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

mod common;
use common::{Script, text};

#[tokio::test]
async fn the_memory_updates_after_the_interval_and_enters_the_next_prompt() {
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
    let store = Arc::new(SqliteStore::memory().unwrap());
    let card = Card::import(include_bytes!("fixtures/synthetic/card-v3.json")).unwrap();
    let persona = Persona::new("Alex".into(), "Visitor.".into()).unwrap();
    store.save_card(&card).unwrap();
    store.save_persona(&persona).unwrap();
    let session = store
        .create_session(
            &Session {
                id: String::new(),
                character_id: card.id,
                persona_id: persona.id,
                worldbook_ids: Vec::new(),
                provider: "mock".into(),
                model: "mock".into(),
                head: None,
                version: 0,
                accept_reduced: false,
                options: PromptOptions {
                    memory_interval: Some(2),
                    ..Default::default()
                },
                composition: json!({}),
                title: None,
                hidden: Vec::new(),
            },
            None,
        )
        .unwrap();
    let runtime = Runtime::new(store.clone()).with_provider(script.clone());
    runtime
        .configure_session(&session, ProviderConfig::default())
        .await
        .unwrap();
    let id = session.id.as_str();
    let config = ProviderConfig::default();
    assert!(!memory::due(store.as_ref(), id).unwrap());
    let mut handle = runtime.start(id, "Hello.", None, config).await.unwrap();
    while handle.events.recv().await.is_some() {}
    assert_eq!(
        handle.wait().await.unwrap().status,
        GenerationStatus::Completed
    );
    assert!(memory::due(store.as_ref(), id).unwrap());

    let token = CancellationToken::new();
    let result = runtime
        .update_memory(id, false, token.clone())
        .await
        .unwrap();
    assert_eq!(result["updated"], true);
    assert_eq!(result["pending"], 0);
    assert_eq!(result["memory"]["facts"], json!(["Alex likes tea."]));
    let sent = script.sent.lock().unwrap()[1].clone();
    assert!(sent.contains("Alex: Hello.") && sent.contains("Welcome to the lighthouse."));
    assert!(!memory::due(store.as_ref(), id).unwrap());
    let again = runtime.update_memory(id, true, token).await.unwrap();
    assert_eq!(again["updated"], false);

    let plan = runtime.inspect(id, "Next.").await.unwrap();
    let position = |id: &str| plan.sections.iter().position(|s| s.id == id);
    let summary = position("plugin:memory:summary").unwrap();
    let facts = position("plugin:memory:facts").unwrap();
    let history = plan
        .sections
        .iter()
        .position(|s| s.source == "history")
        .unwrap();
    assert!(summary < facts && facts < history);
    assert!(plan.sections[summary].text.contains("Alex arrived"));
    assert!(plan.sections[facts].text.contains("- Alex likes tea."));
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
fn old_memory_stays_in_its_chat_and_restores_on_its_branch() {
    let store = SqliteStore::memory().unwrap();
    let first = chat(&store, Default::default());
    let second = chat(&store, Default::default());
    let key = format!("session:{}", first.id);
    let shared = format!("facts:{}:{}", first.character_id, first.persona_id);
    store
        .state_write(
            memory::NAMESPACE,
            &key,
            &json!({"through":first.head,"summary":"Earlier."}),
        )
        .unwrap();
    store
        .state_write(memory::NAMESPACE, &shared, &json!({"facts":["Tea"]}))
        .unwrap();
    assert!(Memory::load(&store, &second).unwrap().is_empty());
    let mut memory = Memory::load(&store, &first).unwrap();
    assert_eq!(memory.facts, ["Tea"]);
    let history = store.history(&first.id).unwrap();
    let stale = Checkpoint::read(&store, &first, &history, false).unwrap();
    memory.summary = "Later.".into();
    memory.facts = vec!["Coffee".into()];
    memory.save(&store, &first).unwrap();
    assert!(stale.save(&store, &first, &history, false).is_err());
    let earlier = Checkpoint::read(&store, &first, &history, true).unwrap();
    assert_eq!(earlier.memory.summary, "Earlier.");
    assert_eq!(earlier.memory.facts, ["Tea"]);
    earlier.save(&store, &first, &history, true).unwrap();
    assert_eq!(Memory::load(&store, &first).unwrap(), earlier.memory);
    let head = first.head.as_ref().unwrap();
    store
        .edit(&first.id, head, "A different greeting.")
        .unwrap();
    assert!(Memory::load(&store, &first).unwrap().is_empty());
    let original = store.select_head(&first.id, head).unwrap();
    assert_eq!(Memory::load(&store, &original).unwrap(), earlier.memory);
    store.delete_session(&first.id).unwrap();
    assert!(store.state_read(memory::NAMESPACE, &key).unwrap().is_none());
}

#[tokio::test]
async fn rig_compacts_the_prompt_and_replay_keeps_the_same_messages() {
    let store = Arc::new(SqliteStore::memory().unwrap());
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
        .await
        .unwrap();
    let id = &session.id;
    runtime
        .start(id, &"Hello.".repeat(400), None, Default::default())
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert!(memory::due(store.as_ref(), id).unwrap());
    runtime
        .update_memory(id, false, CancellationToken::new())
        .await
        .unwrap();
    assert!(script.sent.lock().unwrap()[1].contains("Tell Alex in 56 words."));
    assert_eq!(script.requests.lock().unwrap()[1]["max_tokens"], 91);
    let full = runtime.inspect(id, "Where?").await.unwrap();
    assert_eq!(full.history_ids.len(), 3);
    let mut tight = store.session(id).unwrap();
    tight.options.context_limit =
        full.input_units + full.output_reserve + full.protocol_margin - 512;
    runtime
        .configure_session(&tight, Default::default())
        .await
        .unwrap();
    let plan = runtime.inspect(id, "Where?").await.unwrap();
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
    let turn = runtime
        .start(id, "Where?", None, Default::default())
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    let target = store.session(id).unwrap();
    Memory::default().save(store.as_ref(), &target).unwrap();
    assert_eq!(runtime.replay(&turn.id).await.unwrap().plan.hash, plan.hash);
}

#[tokio::test]
async fn a_paused_chat_accepts_manual_updates_and_a_word_trigger_obeys_the_batch_limit() {
    let store = Arc::new(SqliteStore::memory().unwrap());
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
        .await
        .unwrap();
    let id = &session.id;
    runtime
        .start(id, "My light.", None, Default::default())
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert!(!memory::due(store.as_ref(), id).unwrap());
    let result = runtime
        .update_memory(id, true, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(result["pending"], 2);
    let mut session = store.session(id).unwrap();
    session.options.memory.as_mut().unwrap().paused = false;
    runtime
        .configure_session(&session, Default::default())
        .await
        .unwrap();
    assert!(memory::due(store.as_ref(), id).unwrap());
    let result = runtime
        .update_memory(id, false, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(result["pending"], 1);
    assert!(script.sent.lock().unwrap()[2].contains("They met."));
}

#[tokio::test]
async fn local_recall_finds_old_visible_messages_beyond_the_history_limit() {
    let store = Arc::new(SqliteStore::memory().unwrap());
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
        .await
        .unwrap();
    let id = &session.id;
    runtime
        .start(id, "Water.", None, Default::default())
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    let plan = runtime.inspect(id, "sapphire").await.unwrap();
    assert_eq!(plan.sections[0].id, "plugin:memory:recall");
    assert!(plan.sections[0].text.contains("lighthouse"));
    let turn = runtime
        .start(id, "sapphire", None, Default::default())
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    store
        .hide_message(id, session.head.as_ref().unwrap(), true)
        .unwrap();
    assert!(
        !runtime
            .inspect(id, "sapphire")
            .await
            .unwrap()
            .sections
            .iter()
            .any(|s| s.text.contains("hides a sapphire"))
    );
    assert_eq!(runtime.replay(&turn.id).await.unwrap().plan.hash, plan.hash);
}

#[tokio::test]
async fn retry_resumes_at_the_last_matching_summary_and_uses_only_new_messages() {
    let store = Arc::new(SqliteStore::memory().unwrap());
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
        .await
        .unwrap();
    let id = &session.id;
    let legacy = |summary: &str, fact: &str| {
        let through = store.session(id).unwrap().head;
        store
            .state_write(
                memory::NAMESPACE,
                &format!("session:{id}"),
                &json!({"summary":summary,"through":through}),
            )
            .unwrap();
        store
            .state_write(
                memory::NAMESPACE,
                &format!("facts:{}:{}", session.character_id, session.persona_id),
                &json!({"facts":[fact]}),
            )
            .unwrap();
    };
    legacy("Valid summary.", "Valid fact.");
    runtime
        .start(id, "Recent question.", None, Default::default())
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    let old = store.session(id).unwrap().head.unwrap();
    legacy("Discarded summary.", "Discarded fact.");
    runtime
        .regenerate(id, Default::default())
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    runtime
        .update_memory(id, true, CancellationToken::new())
        .await
        .unwrap();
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
    let original = store.select_head(id, &old).unwrap();
    let memory = Memory::load(store.as_ref(), &original).unwrap();
    assert_eq!(memory.summary, "Discarded summary.");
    assert_eq!(memory.facts, ["Discarded fact."]);
    let hidden = store
        .hide_message(id, session.head.as_ref().unwrap(), true)
        .unwrap();
    assert!(Memory::load(store.as_ref(), &hidden).unwrap().is_empty());
}
