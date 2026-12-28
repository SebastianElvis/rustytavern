use super::{MediaJob, PluginStateSnapshot, Preparation, Status, StoreBackend, Submit, new_id};

use crate::{
    Generation, GenerationMode, GenerationStatus, Message, Persona, PluginStateRevision, Role,
    Session, SessionConfiguration, SessionExport,
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use rustytavern_core::card::{Card, WorldBook};
use rustytavern_core::{Error, Result, digest, now_ms};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::{Mutex, MutexGuard},
};

#[derive(Clone)]
pub struct SqliteStore {
    connection: std::sync::Arc<Mutex<Connection>>,
    expected: Option<(i64, Option<String>)>,
    pending: Option<(String, String, i64, Value)>,
}

impl SqliteStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let connection = Connection::open(path)?;
        Self::initialize(connection)
    }
    pub fn memory() -> Result<Self> {
        Self::initialize(Connection::open_in_memory()?)
    }
    fn initialize(mut connection: Connection) -> Result<Self> {
        connection.busy_timeout(std::time::Duration::from_millis(1500))?;
        connection.pragma_update(None, "foreign_keys", "ON")?;
        let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version > 7 {
            return Err(Error::new(
                "future_schema",
                "The database requires a newer RustyTavern version.",
            ));
        }
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(include_str!("schema.sql"))?;
        if version < 7 {
            let mut query = transaction.prepare("SELECT payload FROM cards")?;
            for row in query.query_map([], |row| row.get::<_, String>(0))? {
                let card: Card = decode(row?)?;
                let diagnostics = rustytavern_core::card::compatibility(&card.document);
                transaction.execute("UPDATE cards SET payload=json_set(payload,'$.diagnostics',json(?2)) WHERE id=?1",
                    params![card.id, encode(&diagnostics)?])?;
                insert_card_books(&transaction, &card)?;
            }
        }
        transaction.commit()?;
        Ok(Self {
            connection: Mutex::new(connection).into(),
            expected: None,
            pending: None,
        })
    }
    /// The view checks the caller's version inside each write transaction.
    pub fn checked(&self, version: Option<i64>, title: Option<String>) -> Self {
        Self {
            expected: version.map(|v| (v, title)),
            ..self.clone()
        }
    }
    /// The same transaction saves the setting and its configuration revision.
    pub fn with_setting(mut self, namespace: &str, id: &str, revision: i64, value: Value) -> Self {
        self.pending = Some((namespace.into(), id.into(), revision, value));
        self
    }
    fn check(&self, connection: &Connection, id: &str, title: bool) -> Result<()> {
        if let Some((version, previous)) = &self.expected {
            let current = read_session(connection, id)?;
            if current.version != *version || (title && &current.title != previous) {
                return Err(conflict());
            }
        }
        Ok(())
    }
    pub fn has_vectors(&self, id: &str) -> Result<bool> {
        Ok(self.lock()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM plugin_state WHERE namespace='rustytavern.vectors:'||?1)",
            [id],
            |r| r.get(0),
        )?)
    }
    pub fn purge_vectors(&self, id: &str) -> Result<()> {
        let mut connection = self.lock()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.check(&tx, id, false)?;
        tx.execute(
            "DELETE FROM plugin_state WHERE namespace='rustytavern.vectors:'||?1",
            [id],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn submission(&self, id: &str, key: &str) -> Result<Option<Generation>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT payload FROM generations WHERE session_id=?1 AND idempotency_key=?2",
            params![id, key],
            |row| row.get(0),
        )
        .optional()?
        .map(decode)
        .transpose()
    }
    /// Chats and saved revisions keep their original card.
    pub fn replace_card(&self, id: &str, replacement: Option<&Card>) -> Result<()> {
        if let Some(card) = replacement {
            card.validate()?;
        }
        let mut connection = self.lock()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.execute(
            "INSERT OR IGNORE INTO removed_cards SELECT id FROM cards WHERE id=?1",
            [id],
        )? == 0
        {
            return Err(absent());
        }
        tx.execute(
            "DELETE FROM cards WHERE id=?1
            AND NOT EXISTS(SELECT 1 FROM sessions WHERE json_extract(payload,'$.character_id')=?1
                OR EXISTS(SELECT 1 FROM json_each(payload,'$.composition.session_configurations')
                          WHERE json_extract(value,'$.character_id')=?1))
            AND NOT EXISTS(SELECT 1 FROM generations WHERE json_extract(payload,'$.snapshot.character_id')=?1)",
            [id],
        )?;
        if let Some(card) = replacement {
            insert_card(&tx, card)?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn removed_cards(&self) -> Result<Vec<Value>> {
        let connection = self.lock()?;
        let mut query = connection.prepare(
            "SELECT id,json_extract(payload,'$.document.data.name'),json_extract(payload,'$.format')
             FROM cards JOIN removed_cards USING(id)",
        )?;
        let rows = query.query_map([], |row| {
            Ok(json!({
                "id":row.get::<_,String>(0)?,
                "name":row.get::<_,String>(1)?,
                "format":row.get::<_,String>(2)?
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn recent(&self, offset: usize) -> Result<Vec<Value>> {
        let c = self.lock()?;
        let mut query=c.prepare("SELECT id, json_extract(payload,'$.title'),json_extract(payload,'$.character_id'),json_extract(payload,'$.model'),version FROM sessions ORDER BY rowid DESC LIMIT 50 OFFSET ?")?;
        let rows=query.query_map([offset as i64],|r| Ok(json!({"id":r.get::<_,String>(0)?,"title":r.get::<_,Option<String>>(1)?,"character_id":r.get::<_,String>(2)?,"model":r.get::<_,String>(3)?,"version":r.get::<_,i64>(4)?})))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub fn page(&self, id: &str, before: Option<&str>, version: Option<i64>) -> Result<Value> {
        let mut c = self.lock()?;
        let tx = c.transaction()?;
        let session = read_session(&tx, id)?;
        if version.is_some_and(|v| v != session.version) {
            return Err(conflict());
        }
        let mut cursor = before.map(String::from).or(session.head.clone());
        let mut page = Vec::new();
        let mut query = tx.prepare_cached(
            "SELECT parent_id,role,text,generation_id FROM messages WHERE id=? AND session_id=?",
        )?;
        let mut siblings = tx.prepare_cached(
            "SELECT id FROM messages WHERE session_id=? AND parent_id IS ? ORDER BY seq",
        )?;
        while let Some(node) = cursor.take() {
            let (parent, role, text, generation): (Option<String>, String, String, Option<String>) =
                query.query_row(params![node, id], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
                })?;
            let alternatives = siblings
                .query_map(params![id, parent], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let media=tx.prepare_cached("SELECT payload FROM media_jobs WHERE session_id=?1 AND message_id=?2 ORDER BY rowid")?
                .query_map(params![id,node],|row|row.get(0))?.map(|r|decode(r?)).collect::<Result<Vec<MediaJob>>>()?;
            page.push(json!({"media":media,"id":node,"parent_id":parent,"role":decode::<Role>(role)?,"text":text,"generation_id":generation,"alternatives":alternatives}));
            cursor = parent;
            if page.len() == 50 {
                break;
            }
        }
        page.reverse();
        let last: Option<Generation> = tx
            .query_row(
                "SELECT payload FROM generations WHERE session_id=? ORDER BY rowid DESC LIMIT 1",
                [id],
                |r| r.get(0),
            )
            .optional()?
            .map(decode)
            .transpose()?;
        let last=last.map(|g|json!({"id":g.id,"status":g.status,"draft":g.draft,"accepted_message":g.accepted_message,"mode":g.mode,"error":g.error,"usage":g.usage}));
        Ok(
            json!({"session":{"id":id,"title":session.title,"head":session.head,"character_id":session.character_id,"persona_id":session.persona_id,"model":session.model,"version":session.version,"provider":session.provider,"hidden":session.hidden,"worldbook_ids":session.worldbook_ids,"options":session.options,"revision":session.configuration().ok().map(|r|r.revision)},"messages":page,"before":cursor,"last":last}),
        )
    }
    fn lock(&self) -> Result<MutexGuard<'_, Connection>> {
        self.connection
            .lock()
            .map_err(|_| Error::new("storage", "The store lock is unavailable."))
    }
}

fn decode<T: DeserializeOwned>(text: String) -> Result<T> {
    Ok(serde_json::from_str(&text)?)
}
fn encode<T: Serialize>(value: &T) -> Result<String> {
    Ok(serde_json::to_string(value)?)
}
fn absent() -> Error {
    Error::new("not_found", "The requested record does not exist.")
}
fn conflict() -> Error {
    Error::new(
        "session_conflict",
        "The session changed or another writer owns it.",
    )
}

fn insert_book(connection: &Connection, book: &WorldBook) -> Result<()> {
    connection.execute(
        "INSERT OR IGNORE INTO worldbooks(id,payload) VALUES(?1,?2)",
        params![book.id(), encode(book)?],
    )?;
    Ok(())
}

fn insert_card_books(connection: &Connection, card: &Card) -> Result<()> {
    'books: for book in card.worldbooks()? {
        if book.document() == &card.data()["character_book"]
            && let Some(entries) = book.document()["entries"].as_array()
        {
            let mut query = connection.prepare_cached("SELECT json_extract(payload,'$.document') FROM worldbooks WHERE json_array_length(payload,'$.document.entries')=?1")?;
            for row in query.query_map([entries.len() as i64], |row| row.get(0))? {
                if decode::<Value>(row?)? == *book.document() {
                    continue 'books;
                }
            }
        }
        insert_book(connection, &book)?;
    }
    Ok(())
}

fn insert_card(connection: &Connection, card: &Card) -> Result<()> {
    connection.execute(
        "INSERT OR IGNORE INTO cards(id,payload) VALUES(?1,?2)",
        params![card.id, encode(card)?],
    )?;
    connection.execute("DELETE FROM removed_cards WHERE id=?1", [&card.id])?;
    insert_card_books(connection, card)
}

fn read_payload<T: DeserializeOwned>(connection: &Connection, table: &str, id: &str) -> Result<T> {
    decode(
        connection
            .query_row(
                &format!("SELECT payload FROM {table} WHERE id=?1"),
                [id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(absent)?,
    )
}

fn read_session(connection: &Connection, id: &str) -> Result<Session> {
    let (payload, version, head): (String, i64, Option<String>) = connection
        .query_row(
            "SELECT payload,version,head FROM sessions WHERE id=?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?
        .ok_or_else(absent)?;
    let mut session: Session = decode(payload)?;
    session.version = version;
    session.head = head;
    Ok(session)
}
fn read_generations(connection: &Connection, session: &str) -> Result<Vec<Generation>> {
    let mut query =
        connection.prepare("SELECT payload FROM generations WHERE session_id=?1 ORDER BY rowid")?;
    let rows = query.query_map([session], |row| row.get::<_, String>(0))?;
    rows.map(|row| decode(row?)).collect()
}

fn save_generation(connection: &Connection, generation: &Generation) -> Result<()> {
    connection.execute(
        "UPDATE generations SET payload=?1 WHERE id=?2",
        params![encode(generation)?, generation.id],
    )?;
    Ok(())
}
fn read_messages(connection: &Connection, session: &str) -> Result<Vec<Message>> {
    let mut statement = connection.prepare("SELECT id,parent_id,role,text,generation_id FROM messages WHERE session_id=?1 ORDER BY seq")?;
    let rows = statement.query_map([session], |row| {
        let role: String = row.get(2)?;
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1)?,
            role,
            row.get::<_, String>(3)?,
            row.get::<_, Option<String>>(4)?,
        ))
    })?;
    let mut messages = Vec::new();
    for row in rows {
        let (id, parent_id, role, text, generation_id) = row?;
        messages.push(Message {
            id,
            parent_id,
            role: serde_json::from_str(&role)?,
            text,
            generation_id,
        });
    }
    Ok(messages)
}
fn read_history(connection: &Connection, session: &Session) -> Result<Vec<Message>> {
    let mut messages = read_messages(connection, &session.id)?
        .into_iter()
        .map(|m| (m.id.clone(), m))
        .collect::<std::collections::HashMap<_, _>>();
    let mut branch = Vec::new();
    let mut head = session.head.clone();
    while let Some(id) = head {
        let message = messages.remove(&id).ok_or_else(|| {
            Error::new(
                "storage",
                "The branch contains a cycle or a missing parent.",
            )
        })?;
        head = message.parent_id.clone();
        branch.push(message);
    }
    branch.reverse();
    Ok(branch)
}

fn insert_message(connection: &Connection, session: &str, message: &Message) -> Result<()> {
    connection.execute("INSERT INTO messages(id,session_id,parent_id,role,text,generation_id) VALUES(?1,?2,?3,?4,?5,?6)", params![message.id, session, message.parent_id, encode(&message.role)?, message.text, message.generation_id])?;
    Ok(())
}
fn active_owner(connection: &Connection, session: &str, now: i64) -> Result<bool> {
    connection
        .query_row(
            "SELECT owner IS NOT NULL AND lease_until>?2 FROM sessions WHERE id=?1",
            params![session, now],
            |row| row.get(0),
        )
        .optional()?
        .ok_or_else(absent)
}
fn check_writer(
    connection: &Connection,
    generation: &Generation,
    token: i64,
    now: i64,
) -> Result<()> {
    if generation.status.terminal() || token != generation.fencing_token {
        return Err(Error::new(
            "lease_lost",
            "The generation no longer owns this write.",
        ));
    }
    let valid: bool = connection.query_row(
        "SELECT owner=?2 AND fence=?3 AND lease_until>?4 AND version=?5 FROM sessions WHERE id=?1",
        params![
            generation.session_id,
            generation.id,
            token,
            now,
            generation.session_version
        ],
        |row| row.get(0),
    )?;
    if !valid {
        return Err(Error::new(
            "lease_lost",
            "The generation writer lease is no longer valid.",
        ));
    }
    Ok(())
}
fn recover_expired(connection: &Connection, session: &str, now: i64) -> Result<usize> {
    let (owner, until): (Option<String>, i64) = connection
        .query_row(
            "SELECT owner,lease_until FROM sessions WHERE id=?1",
            [session],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .ok_or_else(absent)?;
    let Some(owner) = owner else {
        return Ok(0);
    };
    if until > now {
        return Ok(0);
    }
    let mut generation = read_payload::<Generation>(connection, "generations", &owner)?;
    if !generation.status.terminal() {
        generation.status = GenerationStatus::Interrupted;
        generation.error = Some(Error::new(
            "interrupted",
            "The writer lease expired before completion.",
        ));
        save_generation(connection, &generation)?;
    }
    connection.execute(
        "UPDATE sessions SET owner=NULL,lease_until=0,fence=fence+1,version=version+1 WHERE id=?1",
        [session],
    )?;
    Ok(1)
}

impl StoreBackend for SqliteStore {
    fn save_media(&self, job: &MediaJob, previous: Option<Status>) -> Result<()> {
        let c = self.lock()?;
        let n = if let Some(status) = previous {
            c.execute(
                "UPDATE media_jobs SET payload=?2 WHERE id=?1 AND session_id=?4 AND message_id=?5
                 AND json_extract(payload,'$.status')=json_extract(?3,'$')",
                params![
                    job.id,
                    encode(job)?,
                    encode(&status)?,
                    job.session_id,
                    job.message_id
                ],
            )?
        } else {
            if job.origin != "tool" {
                self.check(&c, &job.session_id, false)?;
            }
            c.execute("INSERT INTO media_jobs SELECT ?1,session_id,id,?4 FROM messages WHERE session_id=?2 AND id=?3",params![job.id,job.session_id,job.message_id,encode(job)?])?
        };
        if n != 1 {
            return Err(conflict());
        }
        Ok(())
    }
    fn media_job(&self, id: &str) -> Result<MediaJob> {
        read_payload(&*self.lock()?, "media_jobs", id)
    }
    fn media_jobs(&self, session: Option<&str>) -> Result<Vec<MediaJob>> {
        let c = self.lock()?;
        let mut q=c.prepare(if session.is_some() {
            "SELECT payload FROM media_jobs WHERE session_id=?1 ORDER BY rowid"
        }else{
            "SELECT payload FROM media_jobs WHERE ?1 IS NULL AND json_extract(payload,'$.status') IN ('queued','running') ORDER BY rowid"
        })?;
        q.query_map([session], |r| r.get(0))?
            .map(|r| decode(r?))
            .collect()
    }

    fn save_worldbook(&self, book: &WorldBook) -> Result<()> {
        book.validate()?;
        insert_book(&*self.lock()?, book)
    }
    fn worldbook(&self, id: &str) -> Result<WorldBook> {
        let book: WorldBook = read_payload(&*self.lock()?, "worldbooks", id)?;
        book.validate()?;
        Ok(book)
    }
    fn save_card(&self, card: &Card) -> Result<()> {
        card.validate()?;
        let mut connection = self.lock()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        insert_card(&tx, card)?;
        tx.commit()?;
        Ok(())
    }
    fn card(&self, id: &str) -> Result<Card> {
        let mut card: Card = read_payload(&*self.lock()?, "cards", id)?;
        card.refresh_diagnostics()?;
        Ok(card)
    }
    fn save_persona(&self, persona: &Persona) -> Result<()> {
        self.lock()?.execute(
            "INSERT OR IGNORE INTO personas(id,payload) VALUES(?1,?2)",
            params![persona.id, encode(persona)?],
        )?;
        Ok(())
    }
    fn persona(&self, id: &str) -> Result<Persona> {
        read_payload(&*self.lock()?, "personas", id)
    }
    fn create_session(&self, session: &Session, greeting: Option<&str>) -> Result<Session> {
        self.worldbooks(&session.worldbook_ids)?;
        if session.composition.get("session_configurations").is_some() {
            session.configuration()?;
            if session.configurations()?.len() != 1 {
                return Err(Error::new(
                    "invalid_session_configuration",
                    "A new session requires one initial configuration.",
                ));
            }
        }
        let persona = self.persona(&session.persona_id)?;
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let card = read_payload::<Card>(&transaction, "cards", &session.character_id)?;
        card.ensure_compatible(session.accept_reduced)?;
        let mut session = session.clone();
        session.id = if session.id.is_empty() {
            new_id("session")
        } else {
            session.id
        };
        session.version = 0;
        let greeting = greeting.map(|text| crate::prompt::greeting(text, &card, &persona));
        transaction.execute(
            "INSERT INTO sessions(id,payload,version,head) VALUES(?1,?2,0,NULL)",
            params![session.id, encode(&session)?],
        )?;
        if let Some(text) = greeting.filter(|s| !s.is_empty()) {
            let node = Message {
                id: new_id("message"),
                parent_id: None,
                role: Role::Assistant,
                text,
                generation_id: None,
            };
            insert_message(&transaction, &session.id, &node)?;
            transaction.execute(
                "UPDATE sessions SET head=?2 WHERE id=?1",
                params![session.id, node.id],
            )?;
            session.head = Some(node.id);
        }
        transaction.commit()?;
        Ok(session)
    }
    fn session(&self, id: &str) -> Result<Session> {
        read_session(&*self.lock()?, id)
    }
    fn configure_session(
        &self,
        id: &str,
        expected_version: i64,
        configuration: SessionConfiguration,
    ) -> Result<Session> {
        self.worldbooks(&configuration.worldbook_ids)?;
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.check(&transaction, id, false)?;

        let mut session = read_session(&transaction, id)?;
        if session.version != expected_version || active_owner(&transaction, id, now_ms())? {
            return Err(conflict());
        }
        if session.composition.get("session_configurations").is_some() {
            session.configuration()?;
        }
        read_payload::<Card>(&transaction, "cards", &configuration.character_id)?
            .ensure_compatible(configuration.accept_reduced)?;
        read_payload::<Persona>(&transaction, "personas", &configuration.persona_id)?;
        if let Some((namespace, key, revision, settings)) = &self.pending {
            if key != id {
                return Err(conflict());
            }
            append_state(&transaction, namespace, key, Some(*revision), settings)?;
        }
        session.append_configuration(configuration)?;
        transaction.execute(
            "UPDATE sessions SET payload=?2,version=version+1 WHERE id=?1",
            params![id, encode(&session)?],
        )?;
        session.version += 1;
        transaction.commit()?;
        Ok(session)
    }
    fn messages(&self, session: &str) -> Result<Vec<Message>> {
        read_messages(&*self.lock()?, session)
    }
    fn history(&self, session: &str) -> Result<Vec<Message>> {
        let connection = self.lock()?;
        read_history(&connection, &read_session(&connection, session)?)
    }
    fn prepare(&self, input: Submit<'_>) -> Result<Preparation> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        recover_expired(&transaction, input.session_id, input.now)?;
        if let Some(key) = input.idempotency_key {
            let existing: Option<String> = transaction
                .query_row(
                    "SELECT id FROM generations WHERE session_id=?1 AND idempotency_key=?2",
                    params![input.session_id, key],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(id) = existing {
                let generation = read_payload::<Generation>(&transaction, "generations", &id)?;
                if generation.snapshot["submitted_text"].as_str() != Some(input.text) {
                    return Err(Error::new(
                        "invalid_idempotency_key",
                        "The submission key already identifies different input.",
                    ));
                }
                transaction.commit()?;
                return Ok(Preparation {
                    generation,
                    created: false,
                });
            }
        }

        self.check(&transaction, input.session_id, false)?;
        let session = read_session(&transaction, input.session_id)?;
        if session.version != input.expected_version
            || active_owner(&transaction, &session.id, input.now)?
        {
            return Err(conflict());
        }
        let role = |id: &str| -> Result<Option<String>> {
            Ok(transaction
                .query_row(
                    "SELECT role FROM messages WHERE id=?1 AND session_id=?2",
                    params![id, session.id],
                    |row| row.get(0),
                )
                .optional()?)
        };
        let user_node = if !input.mode.is_reply() {
            let head = session
                .head
                .clone()
                .ok_or_else(|| Error::new("invalid_generation_mode", "The chat has no message."))?;
            if input.mode == GenerationMode::Continue
                && role(&head)?.as_deref() != Some("\"assistant\"")
            {
                return Err(Error::new(
                    "invalid_continue",
                    "A continuation requires a reply at the end of the chat.",
                ));
            }
            head
        } else if let Some(id) = input.retry_user {
            if role(id)?.as_deref() != Some("\"user\"") {
                return Err(Error::new(
                    "invalid_retry",
                    "A retry requires a user node in this session.",
                ));
            }
            id.to_owned()
        } else {
            let message = Message {
                id: new_id("message"),
                parent_id: session.head,
                role: Role::User,
                text: input.text.to_owned(),
                generation_id: None,
            };
            insert_message(&transaction, input.session_id, &message)?;
            message.id
        };
        let token: i64 = transaction.query_row(
            "SELECT max(fence,COALESCE((SELECT json_extract(payload,'$.fencing_token')+1 FROM generations WHERE session_id=?1 ORDER BY rowid DESC LIMIT 1),1)) FROM sessions WHERE id=?1",
            [input.session_id],
            |row| row.get(0),
        )?;
        let mut snapshot = input.snapshot;
        let fields = snapshot.as_object_mut().ok_or(Error::new(
            "invalid_snapshot",
            "The snapshot must be an object.",
        ))?;
        fields.insert("submitted_text".into(), json!(input.text));
        let generation = Generation {
            id: new_id("generation"),
            session_id: input.session_id.to_owned(),
            user_node: user_node.clone(),
            mode: input.mode,
            status: GenerationStatus::Prepared,
            draft: String::new(),
            accepted_message: None,
            snapshot,
            request: None,
            enrichment: None,
            usage: None,
            error: None,
            fencing_token: token,
            session_version: session.version + 1,
        };
        transaction.execute(
            "INSERT INTO generations(id,session_id,idempotency_key,payload) VALUES(?1,?2,?3,?4)",
            params![
                generation.id,
                input.session_id,
                input.idempotency_key,
                encode(&generation)?
            ],
        )?;
        transaction.execute("UPDATE sessions SET head=?2,version=version+1,owner=?3,lease_until=?4,fence=?5 WHERE id=?1", params![input.session_id, user_node, generation.id, input.now.saturating_add(input.lease_ms), token])?;
        transaction.commit()?;
        Ok(Preparation {
            generation,
            created: true,
        })
    }
    fn generation(&self, id: &str) -> Result<Generation> {
        read_payload::<Generation>(&*self.lock()?, "generations", id)
    }
    fn generations(&self, session: &str) -> Result<Vec<Generation>> {
        let connection = self.lock()?;
        read_session(&connection, session)?;
        read_generations(&connection, session)
    }
    fn record_enrichment(
        &self,
        id: &str,
        token: i64,
        enrichment: &crate::prompt::phases::SavedEnrichment,
        now: i64,
    ) -> Result<()> {
        if serde_json::to_vec(enrichment)?.len() > 8 * 1024 * 1024 {
            return Err(Error::new(
                "invalid_enrichment_size",
                "The saved enrichment exceeds its byte limit.",
            ));
        }
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut generation = read_payload::<Generation>(&transaction, "generations", id)?;
        check_writer(&transaction, &generation, token, now)?;
        let previous = generation.enrichment.as_ref();
        let count = previous.map_or(0, |p| p.records.len());
        if generation.request.is_some()
            || enrichment.schema_version != 1
            || enrichment.input_hash != digest(&serde_json::to_vec(&generation.snapshot)?)
            || enrichment.records.len() < count
            || enrichment.records.len() > count + 1
            || previous.is_some_and(|p| {
                p.complete
                    || p.input_hash != enrichment.input_hash
                    || p.composition_id != enrichment.composition_id
            })
            || previous
                .map(|p| serde_json::to_value(&p.records))
                .transpose()?
                != previous
                    .map(|_| serde_json::to_value(&enrichment.records[..count]))
                    .transpose()?
        {
            return Err(Error::new(
                "invalid_enrichment_snapshot",
                "The enrichment record changes committed input or repeats a completed phase.",
            ));
        }
        generation.enrichment = Some(enrichment.clone());
        save_generation(&transaction, &generation)?;
        transaction.commit()?;
        Ok(())
    }
    fn save_request(&self, id: &str, token: i64, request: &Value, now: i64) -> Result<()> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut generation = read_payload::<Generation>(&transaction, "generations", id)?;
        check_writer(&transaction, &generation, token, now)?;
        if generation.request.is_some() {
            return Err(Error::new(
                "invalid_request_snapshot",
                "The request snapshot already exists.",
            ));
        }
        generation.request = Some(request.clone());
        save_generation(&transaction, &generation)?;
        transaction.commit()?;
        Ok(())
    }
    fn append_draft(&self, id: &str, token: i64, text: &str, now: i64) -> Result<Generation> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut generation = read_payload::<Generation>(&transaction, "generations", id)?;
        check_writer(&transaction, &generation, token, now)?;
        if generation.request.is_none() {
            return Err(Error::new(
                "invalid_generation_state",
                "The generation has no prepared request.",
            ));
        }
        if generation.draft.len().saturating_add(text.len()) > 8 * 1024 * 1024 {
            return Err(Error::new(
                "output_limit",
                "The draft exceeds the byte limit.",
            ));
        }
        generation.status = GenerationStatus::Streaming;
        generation.draft.push_str(text);
        save_generation(&transaction, &generation)?;
        transaction.commit()?;
        Ok(generation)
    }
    fn truncate_draft(&self, id: &str, token: i64, length: usize, now: i64) -> Result<Generation> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut generation = read_payload::<Generation>(&transaction, "generations", id)?;
        check_writer(&transaction, &generation, token, now)?;
        if !generation.draft.is_char_boundary(length) {
            return Err(Error::new(
                "invalid_generation_state",
                "The draft length is not a character boundary.",
            ));
        }
        generation.draft.truncate(length);
        save_generation(&transaction, &generation)?;
        transaction.commit()?;
        Ok(generation)
    }
    fn record_usage(&self, id: &str, token: i64, usage: Option<Value>, now: i64) -> Result<()> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut generation = read_payload::<Generation>(&transaction, "generations", id)?;
        check_writer(&transaction, &generation, token, now)?;
        generation.usage = usage;
        save_generation(&transaction, &generation)?;
        transaction.commit()?;
        Ok(())
    }
    fn renew(&self, id: &str, token: i64, now: i64, lease_ms: i64) -> Result<()> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let generation = read_payload::<Generation>(&transaction, "generations", id)?;
        check_writer(&transaction, &generation, token, now)?;
        transaction.execute(
            "UPDATE sessions SET lease_until=?2 WHERE id=?1",
            params![generation.session_id, now.saturating_add(lease_ms)],
        )?;
        transaction.commit()?;
        Ok(())
    }
    fn settle(
        &self,
        id: &str,
        token: i64,
        status: GenerationStatus,
        usage: Option<Value>,
        error: Option<Error>,
        now: i64,
    ) -> Result<Generation> {
        if !status.terminal() {
            return Err(Error::new(
                "invalid_generation_state",
                "A terminal operation requires a terminal status.",
            ));
        }
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut generation = read_payload::<Generation>(&transaction, "generations", id)?;
        check_writer(&transaction, &generation, token, now)?;
        if status == GenerationStatus::Completed {
            if generation.request.is_none() {
                return Err(Error::new(
                    "invalid_generation_state",
                    "The completed generation has no request snapshot.",
                ));
            }
            let (parent_id, text) = match generation.mode {
                GenerationMode::Reply => {
                    (Some(generation.user_node.clone()), generation.draft.clone())
                }
                GenerationMode::Continue => {
                    let original = read_messages(&transaction, &generation.session_id)?
                        .into_iter()
                        .find(|m| m.id == generation.user_node)
                        .ok_or_else(absent)?;
                    let space = !original.text.ends_with(char::is_whitespace)
                        && generation.draft.starts_with(char::is_alphanumeric);
                    let space = if space { " " } else { "" };
                    let text = format!("{}{space}{}", original.text, generation.draft);
                    (original.parent_id, text)
                }
                GenerationMode::Impersonate => (None, String::new()),
            };
            if generation.mode != GenerationMode::Impersonate {
                let node = Message {
                    id: new_id("message"),
                    parent_id,
                    role: Role::Assistant,
                    text,
                    generation_id: Some(generation.id.clone()),
                };
                insert_message(&transaction, &generation.session_id, &node)?;
                transaction.execute(
                    "UPDATE sessions SET head=?2 WHERE id=?1",
                    params![generation.session_id, node.id],
                )?;
            }
        }
        generation.status = status;
        generation.usage = usage.or(generation.usage);
        generation.error = error;
        save_generation(&transaction, &generation)?;
        transaction.execute(
            "UPDATE sessions SET owner=NULL,lease_until=0,version=version+1 WHERE id=?1",
            [&generation.session_id],
        )?;
        transaction.commit()?;
        Ok(generation)
    }
    fn recover(&self, session: &str, now: i64) -> Result<usize> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let count = recover_expired(&transaction, session, now)?;
        transaction.commit()?;
        Ok(count)
    }
    fn select_head(&self, session: &str, node: &str) -> Result<Session> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.check(&transaction, session, false)?;

        if active_owner(&transaction, session, now_ms())? {
            return Err(conflict());
        }
        let exists: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM messages WHERE id=?1 AND session_id=?2)",
            params![node, session],
            |row| row.get(0),
        )?;
        if !exists {
            return Err(absent());
        }
        transaction.execute(
            "UPDATE sessions SET head=?2,version=version+1 WHERE id=?1",
            params![session, node],
        )?;
        let session = read_session(&transaction, session)?;
        transaction.commit()?;
        Ok(session)
    }
    fn edit(&self, session: &str, node: &str, text: &str) -> Result<Message> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.check(&transaction, session, false)?;

        if active_owner(&transaction, session, now_ms())? {
            return Err(conflict());
        }
        let messages = read_messages(&transaction, session)?;
        let original = messages
            .into_iter()
            .find(|m| m.id == node)
            .ok_or_else(absent)?;
        let new = Message {
            id: new_id("message"),
            parent_id: original.parent_id,
            role: original.role,
            text: text.to_owned(),
            generation_id: None,
        };
        insert_message(&transaction, session, &new)?;
        transaction.execute(
            "UPDATE sessions SET head=?2,version=version+1 WHERE id=?1",
            params![session, new.id],
        )?;
        transaction.commit()?;
        Ok(new)
    }
    fn fork_session(&self, id: &str, node: &str) -> Result<Session> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.check(&transaction, id, false)?;

        let mut session = read_session(&transaction, id)?;
        let messages = read_messages(&transaction, id)?;
        let mut path = Vec::new();
        let mut cursor = Some(node);
        while let Some(current) = cursor {
            let message = messages
                .iter()
                .find(|m| m.id == current)
                .ok_or_else(absent)?;
            path.push(message);
            cursor = message.parent_id.as_deref();
            if path.len() > messages.len() {
                return Err(Error::new("storage", "The branch contains a cycle."));
            }
        }
        let hidden = std::mem::take(&mut session.hidden);
        session.id = new_id("session");
        transaction.execute(
            "INSERT INTO sessions(id,payload,version,head) VALUES(?1,?2,0,NULL)",
            params![session.id, encode(&session)?],
        )?;
        let mut parent: Option<String> = None;
        for message in path.into_iter().rev() {
            let copy = Message {
                id: new_id("message"),
                parent_id: parent.take(),
                role: message.role.clone(),
                text: message.text.clone(),
                generation_id: None,
            };
            insert_message(&transaction, &session.id, &copy)?;
            transaction.execute(
                "INSERT INTO media_jobs SELECT ?1||id,?2,?3,json_set(payload,'$.id',?1||id,'$.session_id',?2,'$.message_id',?3,'$.send_to_model',json('false'))
                 FROM media_jobs WHERE message_id=?4 AND json_extract(payload,'$.status')='completed'",
                params![new_id("fork"),session.id,copy.id,message.id],
            )?;
            if hidden.contains(&message.id) {
                session.hidden.push(copy.id.clone());
            }
            parent = Some(copy.id);
        }
        transaction.execute(
            "UPDATE sessions SET payload=?2,head=?3 WHERE id=?1",
            params![session.id, encode(&session)?, parent],
        )?;
        let session = read_session(&transaction, &session.id)?;
        transaction.commit()?;
        Ok(session)
    }
    fn rename_session(&self, id: &str, title: &str) -> Result<Session> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.check(&transaction, id, true)?;

        let mut session = read_session(&transaction, id)?;
        let title = title.trim();
        session.title = (!title.is_empty()).then(|| title.to_owned());
        // The title is not prompt input, so the version stays. An active generation keeps its lease.
        transaction.execute(
            "UPDATE sessions SET payload=?2 WHERE id=?1",
            params![id, encode(&session)?],
        )?;
        transaction.commit()?;
        Ok(session)
    }
    fn delete_session(&self, id: &str) -> Result<()> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.check(&transaction, id, false)?;

        if active_owner(&transaction, id, now_ms())? {
            return Err(conflict());
        }
        transaction.execute("DELETE FROM generations WHERE session_id=?1", [id])?;
        transaction.execute("DELETE FROM messages WHERE session_id=?1", [id])?;
        transaction.execute("DELETE FROM plugin_state WHERE (namespace='rustytavern.memory' AND key='session:'||?1) OR namespace='rustytavern.vectors:'||?1", [id])?;
        transaction.execute("DELETE FROM sessions WHERE id=?1", [id])?;
        transaction.commit()?;
        Ok(())
    }
    fn hide_message(&self, id: &str, node: &str, hidden: bool) -> Result<Session> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.check(&transaction, id, false)?;

        if active_owner(&transaction, id, now_ms())? {
            return Err(conflict());
        }
        let mut session = read_session(&transaction, id)?;
        if !read_messages(&transaction, id)?
            .iter()
            .any(|m| m.id == node)
        {
            return Err(absent());
        }
        session.hidden.retain(|item| item != node);
        if hidden {
            session.hidden.push(node.to_owned());
        }
        transaction.execute(
            "UPDATE sessions SET payload=?2,version=version+1 WHERE id=?1",
            params![id, encode(&session)?],
        )?;
        session.version += 1;
        transaction.commit()?;
        Ok(session)
    }
    fn rebind(
        &self,
        id: &str,
        character: Option<&str>,
        persona: Option<&str>,
        accept_reduced: bool,
    ) -> Result<Session> {
        if let Some(persona) = persona {
            self.persona(persona)?;
        }
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.check(&transaction, id, false)?;

        if active_owner(&transaction, id, now_ms())? {
            return Err(conflict());
        }
        let mut session = read_session(&transaction, id)?;
        if let Some(character) = character {
            read_payload::<Card>(&transaction, "cards", character)?
                .ensure_compatible(accept_reduced)?;
            session.character_id = character.to_owned();
            session.accept_reduced = accept_reduced;
        }
        if let Some(persona) = persona {
            session.persona_id = persona.to_owned();
        }
        if let Some(mut configuration) = session.configurations()?.pop() {
            configuration.character_id = session.character_id.clone();
            configuration.persona_id = session.persona_id.clone();
            configuration.accept_reduced = session.accept_reduced;
            session.append_configuration(configuration)?;
        }
        transaction.execute(
            "UPDATE sessions SET payload=?2,version=version+1 WHERE id=?1",
            params![id, encode(&session)?],
        )?;
        session.version += 1;
        transaction.commit()?;
        Ok(session)
    }
    fn accept_draft(
        &self,
        id: &str,
        generation_id: &str,
        expected_version: i64,
    ) -> Result<Message> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.check(&transaction, id, false)?;

        let session = read_session(&transaction, id)?;
        if session.version != expected_version || active_owner(&transaction, id, now_ms())? {
            return Err(conflict());
        }
        let mut generation =
            read_payload::<Generation>(&transaction, "generations", generation_id)?;
        if generation.session_id != id {
            return Err(absent());
        }
        if let Some(accepted) = &generation.accepted_message {
            let node = read_messages(&transaction, id)?
                .into_iter()
                .find(|m| &m.id == accepted)
                .ok_or_else(absent)?;
            transaction.commit()?;
            return Ok(node);
        }
        if !generation.mode.is_reply()
            || !matches!(
                generation.status,
                GenerationStatus::Failed
                    | GenerationStatus::Cancelled
                    | GenerationStatus::Interrupted
            )
            || generation.draft.is_empty()
            || session.head.as_ref() != Some(&generation.user_node)
        {
            return Err(Error::new(
                "invalid_draft_acceptance",
                "The selected branch does not end at a failed generation with a draft.",
            ));
        }
        let node = Message {
            id: new_id("message"),
            parent_id: Some(generation.user_node.clone()),
            role: Role::Assistant,
            text: generation.draft.clone(),
            generation_id: Some(generation.id.clone()),
        };
        insert_message(&transaction, id, &node)?;
        generation.accepted_message = Some(node.id.clone());
        save_generation(&transaction, &generation)?;
        transaction.execute(
            "UPDATE sessions SET head=?2,version=version+1 WHERE id=?1",
            params![id, node.id],
        )?;
        transaction.commit()?;
        Ok(node)
    }
    fn export_session(&self, id: &str, include_traces: bool) -> Result<SessionExport> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Deferred)?;
        let session = read_session(&transaction, id)?;
        let messages = read_messages(&transaction, id)?;
        let mut generations = read_generations(&transaction, id)?;
        let mut character_ids = BTreeSet::from([session.character_id.clone()]);
        let mut persona_ids = BTreeSet::from([session.persona_id.clone()]);
        let mut worldbook_ids: BTreeSet<String> = session.worldbook_ids.iter().cloned().collect();
        let mut namespaces = BTreeSet::new();
        let configurations = session.configurations()?;
        for configuration in &configurations {
            character_ids.insert(configuration.character_id.clone());
            persona_ids.insert(configuration.persona_id.clone());
            worldbook_ids.extend(configuration.worldbook_ids.iter().cloned());
        }
        for composition in std::iter::once(&session.composition)
            .chain(configurations.iter().map(|c| &c.composition))
            .chain(
                generations
                    .iter()
                    .map(|g| &g.snapshot["plugin_composition"]),
            )
        {
            if let Some(plugins) = composition["plugins"].as_array() {
                for plugin in plugins {
                    if let Some(id) = plugin["manifest"]["id"].as_str() {
                        namespaces.insert(id.to_owned());
                    }
                }
            }
        }
        for generation in &mut generations {
            if let Some(books) = generation.snapshot["worldbooks"].as_array() {
                for book in books {
                    worldbook_ids.insert(
                        book["id"]
                            .as_str()
                            .ok_or_else(|| {
                                Error::new("invalid_snapshot", "The worldbook snapshot has no ID.")
                            })?
                            .to_owned(),
                    );
                }
            }
            if let Some(id) = generation.snapshot["character_id"].as_str() {
                character_ids.insert(id.to_owned());
            }
            if let Some(id) = generation.snapshot["persona"]["id"].as_str() {
                persona_ids.insert(id.to_owned());
            }
            if let Some(state) = generation.snapshot["plugin_state"].as_object() {
                namespaces.extend(state.keys().cloned());
            }
            if !include_traces {
                generation.request = None;
            }
        }
        let characters = character_ids
            .into_iter()
            .map(|id| read_payload(&transaction, "cards", &id))
            .collect::<Result<_>>()?;
        let personas = persona_ids
            .into_iter()
            .map(|id| read_payload(&transaction, "personas", &id))
            .collect::<Result<_>>()?;
        let worldbooks = worldbook_ids
            .into_iter()
            .map(|id| read_payload(&transaction, "worldbooks", &id))
            .collect::<Result<_>>()?;
        let schema_namespaces = namespaces
            .iter()
            .map(|id| state_schema_namespace(id))
            .collect::<Vec<_>>();
        namespaces.extend(schema_namespaces);
        let mut plugin_state = Vec::new();
        for namespace in namespaces {
            let mut query = transaction.prepare("SELECT key,revision,payload FROM plugin_state WHERE namespace=?1 ORDER BY key,revision")?;
            let rows = query.query_map([&namespace], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?;
            for row in rows {
                let (key, revision, payload) = row?;
                plugin_state.push(PluginStateRevision {
                    namespace: namespace.clone(),
                    key,
                    revision,
                    payload: decode(payload)?,
                });
            }
        }
        let media = transaction
            .prepare("SELECT payload FROM media_jobs WHERE session_id=?1 ORDER BY rowid")?
            .query_map([id], |row| row.get(0))?
            .map(|r| decode(r?))
            .collect::<Result<Vec<MediaJob>>>()?;
        transaction.commit()?;
        Ok(SessionExport {
            schema_version: if media.is_empty() { 4 } else { 5 },
            media,
            includes_prompt_traces: include_traces,
            session,
            characters,
            personas,
            worldbooks,
            plugin_state,
            messages,
            generations,
        })
    }
    fn list(&self, kind: &str) -> Result<Vec<Value>> {
        let table = match kind {
            "card" => "cards",
            "worldbook" => "worldbooks",
            "persona" => "personas",
            "session" => "sessions",
            _ => {
                return Err(Error::new(
                    "invalid_record_kind",
                    "The record kind is not supported.",
                ));
            }
        };
        let connection = self.lock()?;
        let filter = if table == "cards" {
            "WHERE id NOT IN removed_cards"
        } else {
            ""
        };
        let mut statement = connection.prepare(&format!(
            "SELECT payload FROM {table} {filter} ORDER BY rowid"
        ))?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        let mut result = Vec::new();
        for row in rows {
            let mut value: Value = decode(row?)?;
            if matches!(table, "cards" | "worldbooks") {
                value.as_object_mut().map(|o| o.remove("original"));
            }
            if table == "cards" {
                value["diagnostics"] =
                    json!(rustytavern_core::card::compatibility(&value["document"]));
            }
            result.push(value);
        }
        Ok(result)
    }
    fn state_snapshot(&self, namespace: &str) -> Result<Value> {
        let connection = self.lock()?;
        read_state_snapshot(&connection, namespace)
    }
    fn state_read(&self, namespace: &str, key: &str) -> Result<Option<Value>> {
        Ok(self.state_record(namespace, key)?.map(|(_, value)| value))
    }
    fn state_record(&self, namespace: &str, key: &str) -> Result<Option<(i64, Value)>> {
        self.state_before(namespace, key, i64::MAX)
    }
    fn state_before(
        &self,
        namespace: &str,
        key: &str,
        revision: i64,
    ) -> Result<Option<(i64, Value)>> {
        let row: Option<(i64, String)> = self.lock()?.query_row("SELECT revision,payload FROM plugin_state WHERE namespace=?1 AND key=?2 AND revision<?3 ORDER BY revision DESC LIMIT 1", params![namespace, key,revision], |row| Ok((row.get(0)?, row.get(1)?))).optional()?;
        row.map(|(revision, payload)| Ok((revision, decode(payload)?)))
            .transpose()
    }
    fn state_following(
        &self,
        namespace: &str,
        key: &str,
        revision: i64,
    ) -> Result<Option<(String, Value)>> {
        let row: Option<(String, String)> = self
            .lock()?
            .query_row(
                "SELECT key,payload FROM plugin_state WHERE namespace=?1 AND rowid>(
                SELECT rowid FROM plugin_state WHERE namespace=?1 AND key=?2 AND revision=?3
            ) ORDER BY rowid LIMIT 1",
                params![namespace, key, revision],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        row.map(|(key, payload)| Ok((key, decode(payload)?)))
            .transpose()
    }
    fn state_write(&self, namespace: &str, key: &str, value: &Value) -> Result<i64> {
        self.state_write_if(namespace, key, None, value)
    }
    fn save_memory(&self, session: &Session, revision: i64, value: &Value) -> Result<usize> {
        let mut connection = self.lock()?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = read_session(&tx, &session.id)?;
        if let Some((version, _)) = &self.expected
            && *version != session.version
        {
            return Err(conflict());
        }
        let mut appended = 0;
        if current.version != session.version {
            if session.composition != current.composition || session.hidden != current.hidden {
                return Err(conflict());
            }
            let branch = read_history(&tx, &current)?;
            let index = branch
                .iter()
                .rposition(|m| Some(&m.id) == session.head.as_ref())
                .ok_or_else(conflict)?;
            appended = branch.len() - index - 1;
        }
        let key = format!("session:{}", session.id);
        append_state(&tx, "rustytavern.memory", &key, Some(revision), value)?;
        tx.commit()?;
        Ok(appended)
    }
    fn state_write_if(
        &self,
        namespace: &str,
        key: &str,
        expected: Option<i64>,
        value: &Value,
    ) -> Result<i64> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if namespace == "rustytavern.memory"
            && let Some(id) = key.strip_prefix("session:")
        {
            self.check(&transaction, id, false)?;
        }
        let revision = append_state(&transaction, namespace, key, expected, value)?;
        transaction.commit()?;
        Ok(revision)
    }
    fn plugin_state_snapshot(&self, namespace: &str) -> Result<PluginStateSnapshot> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        let snapshot = read_plugin_state(&transaction, namespace)?;
        transaction.commit()?;
        Ok(snapshot)
    }
    fn plugin_state_write(
        &self,
        namespace: &str,
        schema: u32,
        key: &str,
        value: &Value,
    ) -> Result<i64> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if schema == 0 || read_state_schema(&transaction, namespace)? != schema {
            return Err(Error::new(
                "unsupported_plugin_state_schema",
                "The stored plugin state requires another schema.",
            ));
        }
        let revision = append_state(&transaction, namespace, key, None, value)?;
        transaction.commit()?;
        Ok(revision)
    }
    fn plugin_state_migrate(
        &self,
        namespace: &str,
        expected: &PluginStateSnapshot,
        schema: u32,
        updates: &BTreeMap<String, Value>,
    ) -> Result<PluginStateSnapshot> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = read_plugin_state(&transaction, namespace)?;
        if current != *expected {
            return Err(Error::new(
                "configuration_conflict",
                "Another process changed the plugin state.",
            ));
        }
        if schema <= current.schema {
            return Err(Error::new(
                "unsupported_plugin_state_schema",
                "The migration requires a newer schema.",
            ));
        }
        for (key, value) in updates {
            append_state(&transaction, namespace, key, None, value)?;
        }
        append_state(
            &transaction,
            &state_schema_namespace(namespace),
            "schema",
            None,
            &json!(schema),
        )?;
        let snapshot = read_plugin_state(&transaction, namespace)?;
        transaction.commit()?;
        Ok(snapshot)
    }
}

fn state_schema_namespace(namespace: &str) -> String {
    format!("@state-schema/{namespace}")
}

fn read_state_schema(connection: &Connection, namespace: &str) -> Result<u32> {
    let payload: Option<String> = connection.query_row("SELECT payload FROM plugin_state WHERE namespace=?1 AND key='schema' ORDER BY revision DESC LIMIT 1", [state_schema_namespace(namespace)], |row| row.get(0)).optional()?;
    match payload {
        None => Ok(1),
        Some(payload) => serde_json::from_str::<u32>(&payload)
            .ok()
            .filter(|schema| *schema > 0)
            .ok_or_else(|| {
                Error::new(
                    "unsupported_plugin_state_schema",
                    "The plugin state schema marker is unreadable.",
                )
            }),
    }
}

fn read_plugin_state(connection: &Connection, namespace: &str) -> Result<PluginStateSnapshot> {
    Ok(PluginStateSnapshot {
        schema: read_state_schema(connection, namespace)?,
        entries: read_state_snapshot(connection, namespace)?,
    })
}

fn read_state_snapshot(connection: &Connection, namespace: &str) -> Result<Value> {
    let mut query = connection.prepare("SELECT s.key,s.revision,s.payload FROM plugin_state s WHERE s.namespace=?1 AND s.revision=(SELECT MAX(revision) FROM plugin_state WHERE namespace=s.namespace AND key=s.key) ORDER BY s.key")?;
    let rows = query.query_map([namespace], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    let mut result = serde_json::Map::new();
    for row in rows {
        let (key, revision, payload) = row?;
        result.insert(
            key,
            json!({"revision":revision,"value":decode::<Value>(payload)?}),
        );
    }
    Ok(Value::Object(result))
}

fn append_state(
    connection: &Connection,
    namespace: &str,
    key: &str,
    expected: Option<i64>,
    value: &Value,
) -> Result<i64> {
    let previous: i64 = connection.query_row(
        "SELECT COALESCE(MAX(revision),0) FROM plugin_state WHERE namespace=?1 AND key=?2",
        params![namespace, key],
        |row| row.get(0),
    )?;
    if expected.is_some_and(|revision| revision != previous) {
        return Err(Error::new(
            "configuration_conflict",
            "Another process changed this configuration.",
        ));
    }
    let revision = previous
        .checked_add(1)
        .ok_or_else(|| Error::new("storage", "The revision range is exhausted."))?;
    connection.execute(
        "INSERT INTO plugin_state(namespace,key,revision,payload) VALUES(?1,?2,?3,?4)",
        params![namespace, key, revision, encode(value)?],
    )?;
    Ok(revision)
}
