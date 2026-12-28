use std::io::{Cursor, Write};
use std::sync::{Arc, Mutex};

use rustytavern::{
    card::{Card, WorldBook},
    prompt::PromptOptions,
    provider::ProviderConfig,
    runtime::Runtime,
    session::{GenerationStatus, Persona, Session, SessionExport},
    store::{SqliteStore, StoreBackend},
};
use serde_json::{Value, json};
mod common;

/// The provider records each dispatched body and returns an empty reply.
fn recorder(bodies: &Arc<Mutex<Vec<Value>>>) -> Arc<common::Script> {
    common::Script {
        requests: bodies.clone(),
        ..Default::default()
    }
    .arc()
}

fn book(content: &str) -> WorldBook {
    WorldBook::import(
        &serde_json::to_vec_pretty(&json!({
            "spec":"lorebook_v3", "data":{"name":"Harbor", "entries":[{
                "id":"place", "keys":["harbor"], "content":content, "enabled":true,
                "position":"after_char", "insertion_order":1
            }], "extensions":{"org.example.keep":{"value":42}}}
        }))
        .unwrap(),
    )
    .unwrap()
}
fn target(store: &dyn StoreBackend, ids: Vec<String>) -> Session {
    let card = Card::import(include_bytes!("fixtures/synthetic/card-v3.json")).unwrap();
    let persona = Persona::new("Alex".into(), "A visitor.".into()).unwrap();
    store.save_card(&card).unwrap();
    store.save_persona(&persona).unwrap();
    Session {
        id: String::new(),
        character_id: card.id,
        persona_id: persona.id,
        worldbook_ids: ids,
        provider: "fixture".into(),
        model: "fixture".into(),
        head: None,
        version: 0,
        accept_reduced: false,
        options: PromptOptions::default(),
        composition: json!({}),
        title: None,
        hidden: Vec::new(),
    }
}
#[test]
fn archives_retain_original_bytes_and_reject_forged_records() {
    let original = book("{{char}} knows the harbor.");
    let bytes = serde_json::to_vec(&original).unwrap();
    let decoded: WorldBook = serde_json::from_slice(&bytes).unwrap();
    decoded.validate().unwrap();
    assert_eq!(original.export_original(), decoded.export_original());
    assert_eq!(original.document(), decoded.document());
    for field in ["id", "document"] {
        let mut forged = serde_json::to_value(&original).unwrap();
        forged[field] = json!("changed");
        let forged: WorldBook = serde_json::from_value(forged).unwrap();
        assert_eq!(
            forged.validate().unwrap_err().code,
            "invalid_worldbook_archive"
        );
    }
    assert!(WorldBook::import(br#"{"entries":[{"keys":[],"content":false}]}"#).is_err());
}
#[tokio::test]
async fn card_import_saves_all_books_and_uses_embedded_lore_once() {
    let store = Arc::new(SqliteStore::memory().unwrap());
    let mut session = target(store.as_ref(), vec![]);
    let mut document = store.card(&session.character_id).unwrap().document;
    let mut embedded = book("The tide rises.").document()["data"].clone();
    embedded["token_budget"] = json!(500);
    document["data"]["character_book"] = embedded.clone();
    embedded.sort_all_objects();
    let embedded = WorldBook::import(&serde_json::to_vec_pretty(&embedded).unwrap()).unwrap();
    store.save_worldbook(&embedded).unwrap();
    let extra = book("The harbor closes.");
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in [
        ("card.json", serde_json::to_vec(&document).unwrap()),
        ("lorebooks/harbor.json", extra.export_original().to_vec()),
        ("worldbooks/other.json", br#"{"entries":[]}"#.to_vec()),
        ("settings.json", br#"{"theme":"dark"}"#.to_vec()),
    ] {
        archive
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        archive.write_all(&bytes).unwrap();
    }
    let card = Card::import(&archive.finish().unwrap().into_inner()).unwrap();
    store.save_card(&card).unwrap();
    store.save_card(&card).unwrap();
    assert_eq!(store.list("worldbook").unwrap().len(), 3);
    let saved = store.worldbook(extra.id()).unwrap();
    assert_eq!(saved.export_original(), extra.export_original());
    session.character_id = card.id;
    session.worldbook_ids = vec![embedded.id().into(), extra.id().into()];
    let runtime = Runtime::new(store);
    let created = runtime
        .create_session(&session, None, ProviderConfig::default())
        .await
        .unwrap();
    let plan = runtime.inspect(&created.id, "The harbor.").await.unwrap();
    for text in ["The tide rises.", "The harbor closes."] {
        assert_eq!(plan.sections.iter().filter(|s| s.text == text).count(), 1);
    }
}

#[tokio::test]
async fn revisions_pin_books_in_requests_replay_and_exports_after_restart() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("sessions.sqlite3");
    let store = Arc::new(SqliteStore::open(&path).unwrap());
    let old = book("OLD_WORLD_SENTINEL {{char}} meets {{user}}.");
    let new = book("NEW_WORLD_SENTINEL");
    store.save_worldbook(&old).unwrap();
    store.save_worldbook(&old).unwrap();
    assert_eq!(store.list("worldbook").unwrap().len(), 1);
    let mut initial_ids = vec![old.id().into()];
    for index in 0..15 {
        let archive = book(&format!("Archive {index}"));
        store.save_worldbook(&archive).unwrap();
        initial_ids.push(archive.id().into());
    }

    let mut target = target(store.as_ref(), initial_ids);
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    archive
        .start_file("card.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    archive
        .write_all(include_bytes!("fixtures/synthetic/card-v3.json"))
        .unwrap();
    let card = Card::import(&archive.finish().unwrap().into_inner()).unwrap();
    assert_eq!(card.format, "charx");
    store.save_card(&card).unwrap();
    target.character_id = card.id;

    let capture = Arc::new(Mutex::new(Vec::new()));
    let runtime = Runtime::new(store.clone()).with_provider(recorder(&capture));
    let session = runtime
        .create_session(&target, None, ProviderConfig::default())
        .await
        .unwrap();
    let inspected = runtime
        .inspect_request(&session.id, "The harbor.", ProviderConfig::default())
        .await
        .unwrap();
    assert!(
        inspected
            .plan
            .sections
            .iter()
            .any(|s| s.text == "OLD_WORLD_SENTINEL Lumen meets Alex.")
    );
    let first = runtime
        .start(&session.id, "The harbor.", None, ProviderConfig::default())
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert_eq!(first.status, GenerationStatus::Completed);
    assert_eq!(capture.lock().unwrap()[0], inspected.prepared.body);
    let replay = runtime.replay(&first.id).await.unwrap();
    assert_eq!(replay.prepared.body, capture.lock().unwrap()[0]);
    store.save_worldbook(&new).unwrap();
    let current = store.session(&session.id).unwrap();
    let mut configuration = current.configuration().unwrap();
    configuration.worldbook_ids = vec![new.id().into()];
    store
        .configure_session(&session.id, current.version, configuration)
        .unwrap();
    let next = runtime.inspect(&session.id, "The harbor.").await.unwrap();
    assert!(next.sections.iter().any(|s| s.text == "NEW_WORLD_SENTINEL"));
    assert!(
        !next
            .sections
            .iter()
            .any(|s| s.text.contains("OLD_WORLD_SENTINEL"))
    );
    assert_eq!(
        runtime.replay(&first.id).await.unwrap().prepared.body,
        capture.lock().unwrap()[0]
    );
    let export = store.export_session(&session.id, true).unwrap();
    assert_eq!(export.schema_version, 4);
    assert_eq!(export.worldbooks.len(), 17);
    let bytes = export.encode().unwrap();
    SessionExport::decode(&bytes).unwrap();
    let document: Value = serde_json::from_slice(&bytes).unwrap();
    let v3_schema: Value =
        serde_json::from_str(include_str!("../../../docs/schemas/session-v3.schema.json")).unwrap();
    let v4_schema: Value =
        serde_json::from_str(include_str!("../../../docs/schemas/session-v4.schema.json")).unwrap();
    let v3 = jsonschema::validator_for(&v3_schema).unwrap();
    assert!(
        !v3.is_valid(&document),
        "the version 3 schema must reject a version 4 export"
    );
    let v4 = jsonschema::validator_for(&v4_schema).unwrap();
    assert!(document["characters"][0]["decoder"].is_null());
    v4.validate(&document).unwrap();

    let mut legacy = document;
    let original = export.worldbooks[0].export_original();
    legacy["worldbooks"][0]["original"] = json!(original);
    v4.validate(&legacy).unwrap();
    SessionExport::decode(&serde_json::to_vec(&legacy).unwrap()).unwrap();
    for corruption in ["missing", "document", "snapshot", "schema"] {
        let mut invalid: Value = serde_json::from_slice(&bytes).unwrap();
        match corruption {
            "missing" => invalid["worldbooks"] = json!([]),
            "document" => invalid["worldbooks"][0]["document"] = json!({"entries":[]}),
            "snapshot" => {
                invalid["generations"][0]["snapshot"]["worldbooks"][0]["document"] =
                    json!({"entries":[]})
            }
            _ => invalid["schema_version"] = json!(3),
        }
        assert_eq!(
            SessionExport::decode(&serde_json::to_vec(&invalid).unwrap())
                .unwrap_err()
                .code,
            "invalid_session_export"
        );
    }
    drop(runtime);
    drop(store);
    let reopened = Arc::new(SqliteStore::open(&path).unwrap());
    assert_eq!(
        reopened.worldbook(old.id()).unwrap().export_original(),
        old.export_original()
    );
    let runtime = Runtime::new(reopened.clone()).with_provider(recorder(&capture));
    assert_eq!(
        runtime.replay(&first.id).await.unwrap().prepared.body,
        capture.lock().unwrap()[0]
    );
    assert_eq!(
        reopened.session(&session.id).unwrap().worldbook_ids,
        vec![new.id()]
    );
}
#[tokio::test]
async fn invalid_selections_leave_the_session_and_generation_list_unchanged() {
    let store = Arc::new(SqliteStore::memory().unwrap());
    let selected = book("The harbor.");
    store.save_worldbook(&selected).unwrap();
    let runtime = Runtime::new(store.clone());
    let session = runtime
        .create_session(
            &target(store.as_ref(), vec![]),
            None,
            ProviderConfig::default(),
        )
        .await
        .unwrap();
    let original = serde_json::to_value(&session).unwrap();
    for ids in [
        vec![selected.id().into(); 2],
        vec![selected.id().into(); 17],
        vec![format!("worldbook-{}", "0".repeat(64))],
    ] {
        let mut configuration = session.configuration().unwrap();
        configuration.worldbook_ids = ids;
        assert!(
            store
                .configure_session(&session.id, session.version, configuration)
                .is_err()
        );
        assert_eq!(
            serde_json::to_value(store.session(&session.id).unwrap()).unwrap(),
            original
        );
    }
    let mut configuration = session.configuration().unwrap();
    configuration.worldbook_ids = vec![selected.id().into()];
    assert_eq!(
        store
            .configure_session(&session.id, session.version + 1, configuration)
            .unwrap_err()
            .code,
        "session_conflict"
    );
    assert!(store.generations(&session.id).unwrap().is_empty());
    let mut ids = Vec::new();
    for index in 0..17 {
        let archive = book(&format!("Book {index}"));
        store.save_worldbook(&archive).unwrap();
        ids.push(archive.id().to_owned());
    }
    assert_eq!(store.worldbooks(&ids[..16]).unwrap().len(), 16);
    assert_eq!(
        store.worldbooks(&ids).unwrap_err().code,
        "invalid_worldbook_selection"
    );
    let current = store.session(&session.id).unwrap();
    store
        .prepare(rustytavern::store::Submit {
            session_id: &session.id,
            expected_version: current.version,
            text: "The harbor.",
            idempotency_key: None,
            retry_user: None,
            mode: Default::default(),
            snapshot: json!({}),
            now: rustytavern::store::now_ms(),
            lease_ms: 30_000,
        })
        .unwrap();
    assert_eq!(
        store
            .configure_session(
                &session.id,
                current.version,
                current.configuration().unwrap()
            )
            .unwrap_err()
            .code,
        "session_conflict"
    );
}
#[tokio::test]
async fn unsupported_rules_require_explicit_acceptance_and_native_books_remain_archived() {
    let store = Arc::new(SqliteStore::memory().unwrap());
    let recursive = WorldBook::import(br#"{"entries":[],"recursive_scanning":true}"#).unwrap();
    let native = WorldBook::import(br#"{"name":"Native","entries":{"0":{"uid":0,"content":"KEEP","constant":true,"future":42}}}"#).unwrap();
    for book in [&recursive, &native] {
        store.save_worldbook(book).unwrap();
    }
    let runtime = Runtime::new(store.clone());
    let mut session = runtime
        .create_session(
            &target(store.as_ref(), vec![recursive.id().into()]),
            None,
            ProviderConfig::default(),
        )
        .await
        .unwrap();
    assert_eq!(
        runtime
            .inspect(&session.id, "Next.")
            .await
            .unwrap_err()
            .code,
        "unsupported_behavior"
    );
    session.accept_reduced = true;
    let session = runtime
        .configure_session(&session, ProviderConfig::default())
        .await
        .unwrap();
    assert!(
        runtime
            .inspect(&session.id, "Next.")
            .await
            .unwrap()
            .warnings
            .iter()
            .any(|warning| warning.contains("recursive_scanning"))
    );
    let mut configuration = session.configuration().unwrap();
    configuration.worldbook_ids = vec![native.id().into()];
    store
        .configure_session(&session.id, session.version, configuration)
        .unwrap();
    assert_eq!(
        runtime
            .inspect(&session.id, "Next.")
            .await
            .unwrap_err()
            .code,
        "unsupported_worldbook_profile"
    );
    assert_eq!(
        store.worldbook(native.id()).unwrap().export_original(),
        native.export_original()
    );
    assert!(store.generations(&session.id).unwrap().is_empty());
}
#[test]
fn database_migrations_retain_cards_and_add_worldbooks() {
    for setup in [
        "DROP TABLE removed_cards; DROP TABLE worldbooks; PRAGMA user_version=4;",
        "DROP TABLE removed_cards; DELETE FROM worldbooks; PRAGMA user_version=6;",
    ] {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("sessions.sqlite3");
        let store = SqliteStore::open(&path).unwrap();
        let session = target(&store, vec![]);
        let mut document = store.card(&session.character_id).unwrap().document;
        document["data"]["character_book"] =
            json!({"entries":[{"content":"The tide rises.", "constant":true}]});
        store
            .save_card(&Card::import(&serde_json::to_vec(&document).unwrap()).unwrap())
            .unwrap();
        drop(store);
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection.execute_batch(setup).unwrap();
        drop(connection);
        let store = SqliteStore::open(&path).unwrap();
        store.card(&session.character_id).unwrap();
        assert!(store.removed_cards().unwrap().is_empty());
        assert_eq!(store.list("worldbook").unwrap().len(), 1);
        let book = book("The harbor.");
        store.save_worldbook(&book).unwrap();
        assert_eq!(store.worldbook(book.id()).unwrap().id(), book.id());
        drop(store);
        let connection = rusqlite::Connection::open(path).unwrap();
        assert_eq!(
            connection
                .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            7
        );
    }
}

#[tokio::test]
async fn selected_archives_have_a_total_byte_limit() {
    let store = Arc::new(SqliteStore::memory().unwrap());
    let mut ids = Vec::new();
    for index in 0..9 {
        let book = book(&format!("{index}{}", "x".repeat(950_000)));
        store.save_worldbook(&book).unwrap();
        ids.push(book.id().into());
    }
    assert_eq!(
        store.worldbooks(&ids).unwrap_err().code,
        "worldbook_selection_limit"
    );
    let runtime = Runtime::new(store.clone());
    assert_eq!(
        runtime
            .create_session(
                &target(store.as_ref(), ids),
                None,
                ProviderConfig::default()
            )
            .await
            .unwrap_err()
            .code,
        "worldbook_selection_limit"
    );
    assert!(store.list("session").unwrap().is_empty());
}
