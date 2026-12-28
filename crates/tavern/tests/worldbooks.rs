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
async fn native_books_run_and_unsupported_rules_require_explicit_acceptance() {
    let store = Arc::new(SqliteStore::memory().unwrap());
    let unsupported =
        WorldBook::import(br#"{"entries":[{"content":"test","extensions":{"position":99}}]}"#)
            .unwrap();
    let native = WorldBook::import(br#"{"name":"Native","entries":{"0":{"uid":0,"content":"KEEP","constant":true,"future":42}}}"#).unwrap();
    for book in [&unsupported, &native] {
        store.save_worldbook(book).unwrap();
    }
    let runtime = Runtime::new(store.clone());
    let mut session = runtime
        .create_session(
            &target(store.as_ref(), vec![unsupported.id().into()]),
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
            .any(|warning| warning.contains("unsupported_lore_position"))
    );
    let mut configuration = session.configuration().unwrap();
    configuration.worldbook_ids = vec![native.id().into()];
    store
        .configure_session(&session.id, session.version, configuration)
        .unwrap();
    let plan = runtime.inspect(&session.id, "Next.").await.unwrap();
    assert!(plan.sections.iter().any(|s| s.text == "KEEP"));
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

fn matches(book: Value, messages: &[&str]) -> Vec<String> {
    rustytavern::prompt::matching_lore(
        &book,
        &messages.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        "Lumen",
        "Alex",
    )
    .into_iter()
    .map(|e| e.content)
    .collect()
}

#[test]
fn regex_and_literal_keys_respect_case_filters_and_empty_lists() {
    let book = json!({"entries":[
        {"keys":["^harbo(u)?r [0-9]+$"],"use_regex":true,"selective":true,"secondary_keys":[],"content":"raw"},
        {"keys":["/harbo(u)?r/i"],"selective":true,"secondary_keys":["/\\d+$/"],"content":"slash"},
        {"keys":["harbo.r"],"content":"literal"},
        {"keys":["harbo.r"],"extensions":{"use_regex":true},"case_sensitive":true,"content":"case"},
        {"keys":["harbour","["],"use_regex":true,"content":"invalid"},
        {"keys":["/HARBOUR(?= 7)/"],"content":"ahead"},
        {"keys":["/HARBOUR/"],"enabled":false,"content":"disabled"},
        {"keys":["our"],"extensions":{"match_whole_words":true},"content":"word"}
    ]});
    assert_eq!(
        matches(book.clone(), &["HARBOUR 7"]),
        ["raw", "slash", "ahead"]
    );
    assert_eq!(matches(book, &["harbour 8"]), ["raw", "slash", "case"]);
}

#[test]
fn native_world_info_supports_all_four_filter_modes() {
    for (scan, expected) in [
        ("fog", vec!["1", "2"]),
        ("fog red", vec!["0", "2"]),
        ("fog red blue", vec!["0", "3"]),
    ] {
        let mut book = json!({"entries":{}});
        for mode in 0..=3 {
            book["entries"][mode.to_string()] = json!({"key":["fog"],"selective":true,"keysecondary":["red","/bl.e/i"],"selectiveLogic":mode,"content":mode.to_string()});
        }
        assert_eq!(matches(book, &[scan]), expected);
    }
}

#[test]
fn recursion_respects_groups_depth_timing_and_limits() {
    let mut book = json!({"recursive_scanning":true,"entries":[
        {"keys":["tide"],"content":"harbor","extensions":{"scan_depth":1}},
        {"keys":["harbor"],"content":"tower","extensions":{"prevent_recursion":true}},
        {"keys":["tower"],"content":"hidden"},
        {"keys":["harbor"],"content":"excluded","extensions":{"exclude_recursion":true}},
        {"constant":true,"content":"never","extensions":{"probability":0}},
        {"constant":true,"content":"low","extensions":{"group":"one"}},
        {"constant":true,"content":"high","extensions":{"group":"one","group_override":true}},
        {"keys":["/f.g/i"],"content":"late","extensions":{"delay_until_recursion":2}}
    ]});
    assert_eq!(
        matches(book.clone(), &["FOG tide"]),
        ["harbor", "tower", "high", "late"]
    );
    assert_eq!(matches(book.clone(), &["tide", "calm"]), ["high"]);
    book["max_recursion_steps"] = json!(1);
    assert_eq!(matches(book, &["tide"]), ["harbor", "high"]);
}

#[test]
fn priority_and_budget_apply_before_insertion() {
    let book = json!({"token_budget":3,"entries":[
        {"keys":["fog"],"content":"low","priority":0},
        {"keys":["fog"],"content":"top","priority":1},
        {"constant":true,"content":"always","extensions":{"ignore_budget":true}}
    ]});
    assert_eq!(matches(book, &["fog"]), ["top", "always"]);
}

#[tokio::test]
async fn native_filters_outlets_and_card_macros_reach_the_provider() {
    let store = Arc::new(SqliteStore::memory().unwrap());
    let native=WorldBook::import(br#"{"entries":{
        "0":{"uid":10,"key":["/Alex/i"],"matchPersonaDescription":true,"content":"Persona"},
        "1":{"uid":11,"key":["keeper"],"matchCharacterDescription":true,"content":"Card"},
        "2":{"uid":12,"constant":true,"content":"Other","characterFilter":{"names":["Other"]}},
        "3":{"uid":13,"constant":true,"content":"Light","position":7,"outletName":"weather"},
        "4":{"uid":14,"constant":true,"content":"Only on continue","triggers":["continue"]},
        "5":{"uid":15,"constant":true,"content":"{{CHAR}} sees {{user}}","position":4,"role":1,"depth":0}
    }}"#).unwrap();
    store.save_worldbook(&native).unwrap();
    let mut input = target(store.as_ref(), vec![native.id().into()]);
    input.options.main_instruction = "Rules".into();
    let mut doc = store.card(&input.character_id).unwrap().document;
    doc["data"]["nickname"] = json!("Mira");
    doc["data"]["system_prompt"] = json!("{{original}} {{outlet::{{pick::weather}}}}.");
    doc["data"]["mes_example"] = json!("Lumen: My name is {{char}}.");
    doc["data"]["description"] = json!("{{char}} is the keeper.");
    doc["data"]["extensions"]["depth_prompt"] =
        json!({"role":"assistant","depth":1,"prompt":"Remember {{USER}}."});
    let card = Card::import(&serde_json::to_vec(&doc).unwrap()).unwrap();
    store.save_card(&card).unwrap();
    input.character_id = card.id;
    let capture = Arc::new(Mutex::new(Vec::new()));
    let runtime = Runtime::new(store.clone()).with_provider(recorder(&capture));
    let session = runtime
        .create_session(
            &input,
            Some("Hi {{user}} from {{CHAR}}."),
            ProviderConfig::default(),
        )
        .await
        .unwrap();
    assert_eq!(
        store.history(&session.id).unwrap()[0].text,
        "Hi Alex from Mira."
    );
    let plan = runtime.inspect(&session.id, "Fog").await.unwrap();
    let texts = plan
        .sections
        .iter()
        .map(|s| s.text.as_str())
        .collect::<Vec<_>>();
    for expected in [
        "Rules Light.",
        "Mira is the keeper.",
        "My name is Mira.",
        "Card",
        "Remember Alex.",
        "Mira sees Alex",
    ] {
        assert!(texts.contains(&expected), "{texts:?}");
    }
    for excluded in ["Only on continue", "Other", "Light"] {
        assert!(!texts.contains(&excluded));
    }
    let generation = runtime
        .start(&session.id, "Fog", None, ProviderConfig::default())
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    assert_eq!(
        runtime.replay(&generation.id).await.unwrap().prepared.body,
        capture.lock().unwrap()[0]
    );
}

#[test]
fn a_saved_card_with_old_regex_diagnostics_runs_without_reimport() {
    let mut document = Card::import(include_bytes!("fixtures/synthetic/card-v3.json"))
        .unwrap()
        .document;
    document["data"]["character_book"] = json!({"entries":[
        {"keys":["lantern","[[Event:light]]"],"selective":true,"secondary_keys":[],"use_regex":true,"content":"Light","extensions":{"position":4,"depth":1,"sticky":5,"probability":100,"selectiveLogic":0}}
    ]});
    let current = Card::import(&serde_json::to_vec(&document).unwrap()).unwrap();
    let mut old = serde_json::to_value(&current).unwrap();
    old["diagnostics"].as_array_mut().unwrap().push(json!({"code":"unsupported_lore_rule","field":"data.character_book.entries.0.use_regex","severity":"unsupported"}));
    let store = SqliteStore::memory().unwrap();
    let legacy: Card = serde_json::from_value(old).unwrap();
    store.save_card(&legacy).unwrap();
    let refreshed = store.card(&current.id).unwrap();
    assert_eq!(refreshed.diagnostics, current.diagnostics);
    assert_eq!(refreshed.export_original(), current.export_original());
    assert_eq!(
        store.list("card").unwrap()[0]["diagnostics"],
        json!(current.diagnostics)
    );
    refreshed.ensure_compatible(false).unwrap();
    let book = &refreshed.data()["character_book"];
    assert!(matches(book.clone(), &["Hello."]).is_empty());
    assert_eq!(matches(book.clone(), &["lantern", "Calm."]), ["Light"]);
    assert_eq!(matches(book.clone(), &["[[Event:light]]"]), ["Light"]);
}

#[test]
fn decorators_change_conditions_and_hide_recursive_keys() {
    let book = json!({"recursive_scanning":true,"entries":[
        {"keys":["storm"],"content":"@@additional_keys sea,shore\n@@exclude_keys sunny\nClouds{{hidden_key:wind}}"},
        {"keys":["wind"],"content":"@@depth 1\n@@role user\nGale"},
        {"constant":true,"content":"@@dont_activate\nHidden"}
    ]});
    assert_eq!(matches(book.clone(), &["storm at sea"]), ["Clouds", "Gale"]);
    assert!(matches(book.clone(), &["storm"]).is_empty());
    assert!(matches(book, &["sunny storm at sea"]).is_empty());
}

#[test]
fn minimum_activations_and_group_scores_respect_scan_settings() {
    let book = json!({"scan_depth":1,"min_activations":1,"entries":[
        {"keys":["wind"],"content":"One","extensions":{"group":"weather","group_override":true,"use_group_scoring":true}},
        {"keys":["wind","rain"],"content":"Two","extensions":{"group":"weather","use_group_scoring":true}}
    ]});
    assert_eq!(matches(book, &["wind and rain", "fog"]), ["Two"]);
    let named = json!({"entries":{"1":{"key":["/\\x01{{user}}: fog/i"],"content":"Named"}}});
    assert_eq!(matches(named, &["Fog"]), ["Named"]);
}

#[test]
fn macros_preserve_escaped_text_and_replay_choices() {
    use rustytavern::prompt::expand;
    let text = r"\{{user}} {{CHAR}} {{roll 2d1+3}} {{reverse:abc}} {{// comment}}{{comment:note}}{{pick::a::b}}";
    let result = expand(text, "Lumen", "Alex", None);
    assert!(result == "{{user}} Lumen 5 cba a" || result == "{{user}} Lumen 5 cba b");
    assert_eq!(result, expand(text, "Lumen", "Alex", None));
    assert_eq!(
        expand(
            "{{reverse:{{char}}}}{{space::2}}{{pick::{{user}}}}",
            "Lumen",
            "Alex",
            None
        ),
        "nemuL  Alex"
    );
    assert_eq!(
        expand("{{pick::{{user}}}}", "Lumen", "{{char}}", None),
        "{{char}}"
    );
}

#[test]
fn vector_entries_can_match_without_keywords_and_still_obey_filters() {
    let book = json!({"scan_depth":0,"entries":{
        "a":{"content":"The lighthouse beacon","vectorized":true},
        "b":{"content":"The lighthouse beacon","vectorized":true,"probability":0},
        "c":{"content":"The lighthouse beacon","vectorized":true,"triggers":["continue"]}
    }});
    assert_eq!(
        matches(book.clone(), &["lighthouse beacon"]),
        ["The lighthouse beacon"]
    );
    assert!(matches(book, &["clear weather"]).is_empty());
}
