//! Vector retrieval reads only the visible branch. Inspection and replay make no network calls.
use super::*;
use crate::provider::{CredentialResolver, HttpProvider, ProviderAdapter, ProviderKind};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use tokio_util::sync::CancellationToken;

struct Chunk<'a> {
    message: &'a Message,
    text: &'a str,
    key: String,
}

fn chunks<'a>(
    session: &Session,
    history: &'a [Message],
    settings: &MemorySettings,
) -> Vec<Chunk<'a>> {
    let mut parts = Vec::new();
    for message in history {
        let mut text = message.text.as_str();
        while !text.is_empty() {
            let end = text
                .char_indices()
                .nth(settings.chunk_size)
                .map_or(text.len(), |(i, _)| i);
            let part = &text[..end];
            if !part.trim().is_empty() {
                let key = if settings.embedding_model.is_empty() {
                    String::new()
                } else {
                    digest(
                        format!("{}\n{}\n{part}", session.provider, settings.embedding_model)
                            .as_bytes(),
                    )
                };
                parts.push(Chunk {
                    message,
                    text: part,
                    key,
                });
            }
            text = &text[end..];
        }
    }
    parts
}

fn namespace(session: &Session) -> String {
    format!("rustytavern.vectors:{}", session.id)
}

pub fn stats(
    store: &dyn StoreBackend,
    session: &Session,
    history: &[Message],
) -> Result<(usize, usize)> {
    let settings = session.options.memory_settings();
    if !settings.vectors {
        return Ok((0, 0));
    }
    let all = chunks(session, history, &settings);
    if settings.embedding_model.is_empty() {
        return Ok((all.len(), all.len()));
    }
    let ns = namespace(session);
    let mut indexed = 0;
    for chunk in &all {
        indexed += usize::from(store.state_read(&ns, &chunk.key)?.is_some());
    }
    Ok((indexed, all.len()))
}

fn invalid() -> Error {
    Error::new(
        "embedding_error",
        "The provider did not return valid chat embeddings.",
    )
}

/// The caller explicitly selects an embedding model on the chat provider.
pub async fn index(
    store: &dyn StoreBackend,
    session: &Session,
    credentials: &dyn CredentialResolver,
    cancel: CancellationToken,
) -> Result<usize> {
    let settings = session.options.memory_settings();
    let model = &settings.embedding_model;
    if !settings.vectors || model.is_empty() {
        return Ok(0);
    }
    let config = session.configuration()?.provider_config;
    if !matches!(
        config.kind,
        ProviderKind::Custom | ProviderKind::OpenAi | ProviderKind::OpenRouter
    ) {
        return Err(Error::new(
            "configuration",
            "Use local vectors or an OpenAI-compatible chat provider.",
        ));
    }
    let request = HttpProvider.prepare(&PromptPlan::default(), model, &config)?;
    let base = crate::provider::base_url(&request);
    let endpoint = format!("{}/embeddings", base.strip_suffix("/chat").unwrap_or(&base));
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(config.timeout_seconds))
        .build()
        .map_err(|_| invalid())?;
    let ns = namespace(session);
    let history = visible(store, session)?;
    let mut seen = BTreeSet::new();
    let mut missing = Vec::new();
    for part in chunks(session, &history, &settings) {
        if seen.insert(part.key.clone()) && store.state_read(&ns, &part.key)?.is_none() {
            missing.push(part);
        }
    }
    for (batch, group) in missing.chunks(16).enumerate() {
        let input = group.iter().map(|p| p.text).collect::<Vec<_>>();
        let mut req = client
            .post(&endpoint)
            .json(&json!({"model":model,"input":input}));
        if let Some(reference) = &request.credential_reference {
            req = req.bearer_auth(credentials.resolve(reference)?);
        }
        let fetch = async {
            let mut response = req
                .send()
                .await
                .map_err(|_| invalid())?
                .error_for_status()
                .map_err(|_| invalid())?;
            let mut bytes = Vec::new();
            while let Some(part) = response.chunk().await.map_err(|_| invalid())? {
                if bytes.len() + part.len() > 8 * 1024 * 1024 {
                    return Err(invalid());
                }
                bytes.extend_from_slice(&part);
            }
            serde_json::from_slice::<Value>(&bytes).map_err(|_| invalid())
        };
        let result = tokio::select! {
            biased;
            _=cancel.cancelled()=>return Err(Error::new("cancelled","The caller cancelled indexing.")),
            result=fetch=>result?,
        };
        let rows = result["data"]
            .as_array()
            .filter(|r| r.len() == group.len())
            .ok_or_else(invalid)?;
        let current = store.session(&session.id)?;
        if current.version != session.version
            && (current.composition != session.composition
                || !visible(store, &current)?.starts_with(&history))
        {
            return Ok(batch * 16);
        }
        for (i, part) in group.iter().enumerate() {
            let row = rows.iter().find(|v| v["index"] == i).ok_or_else(invalid)?;
            let vector: Vec<f32> =
                serde_json::from_value(row["embedding"].clone()).map_err(|_| invalid())?;
            if vector.is_empty() || vector.len() > 16384 || vector.iter().any(|n| !n.is_finite()) {
                return Err(invalid());
            }
            if let Err(error) = store.state_write_if(&ns, &part.key, Some(0), &json!(vector))
                && error.code != "configuration_conflict"
            {
                return Err(error);
            }
        }
    }
    Ok(missing.len())
}

fn terms(text: &str) -> BTreeMap<String, f64> {
    let mut result = BTreeMap::new();
    for token in text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
    {
        if token
            .chars()
            .any(|c| matches!(c,'\u{3040}'..='\u{30ff}'|'\u{3400}'..='\u{9fff}'))
        {
            for c in token.chars() {
                *result.entry(c.to_string()).or_default() += 1.0;
            }
        } else {
            *result.entry(token.to_lowercase()).or_default() += 1.0;
        }
    }
    result
}

fn local_scores(parts: &[Chunk<'_>], query: &str) -> Vec<f64> {
    let mut frequency = BTreeMap::new();
    for part in parts {
        for key in terms(part.text).into_keys() {
            *frequency.entry(key).or_insert(0) += 1;
        }
    }
    let vector = |text: &str| {
        let mut values = terms(text);
        for (key, x) in &mut values {
            *x *= 1.0
                + ((parts.len() + 1) as f64
                    / (1 + frequency.get(key).copied().unwrap_or(0)) as f64)
                    .ln();
        }
        let norm = values
            .values()
            .map(|x| x * x)
            .sum::<f64>()
            .sqrt()
            .max(f64::EPSILON);
        for x in values.values_mut() {
            *x /= norm;
        }
        values
    };
    let q = vector(query);
    parts
        .iter()
        .map(|part| {
            vector(part.text)
                .iter()
                .map(|(k, x)| x * q.get(k).copied().unwrap_or_default())
                .sum()
        })
        .collect()
}

fn semantic_scores(
    store: &dyn StoreBackend,
    session: &Session,
    parts: &[Chunk<'_>],
    query: &[Chunk<'_>],
) -> Result<Vec<f64>> {
    let ns = namespace(session);
    let read = |part: &Chunk<'_>| -> Result<Vec<f32>> {
        Ok(store
            .state_read(&ns, &part.key)?
            .map(serde_json::from_value)
            .transpose()?
            .unwrap_or_default())
    };
    let mut sum = Vec::new();
    for part in query {
        let v = read(part)?;
        if sum.is_empty() {
            sum = vec![0.0; v.len()];
        }
        if sum.len() == v.len() {
            for (a, b) in sum.iter_mut().zip(v) {
                *a += f64::from(b);
            }
        }
    }
    let norm = sum.iter().map(|x| x * x).sum::<f64>().sqrt();
    if norm == 0.0 {
        return Ok(vec![0.0; parts.len()]);
    }
    parts
        .iter()
        .map(|part| {
            let v = read(part)?;
            if v.len() != sum.len() {
                return Ok(0.0);
            }
            let dot = sum
                .iter()
                .zip(&v)
                .map(|(a, b)| a * f64::from(*b))
                .sum::<f64>();
            let length = v.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>().sqrt();
            Ok(dot / (length * norm).max(f64::EPSILON))
        })
        .collect()
}

pub fn recall(
    store: &dyn StoreBackend,
    session: &Session,
    history: &[Message],
    message: &str,
) -> Result<Value> {
    let s = session.options.memory_settings();
    if !s.vectors {
        return Ok(Value::Null);
    }
    let local = s.embedding_model.is_empty();
    let count = s
        .query_messages
        .saturating_sub(usize::from(local && !message.is_empty()));
    let recent = &history[history.len().saturating_sub(count)..];
    let old = &history[..history.len().saturating_sub(s.retain.max(count))];
    if old.is_empty() {
        return Ok(Value::Null);
    }
    let parts = chunks(session, old, &s);
    let scores = if local {
        let mut text = recent
            .iter()
            .map(|m| m.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        text.push('\n');
        text.push_str(message);
        local_scores(&parts, &text)
    } else {
        semantic_scores(store, session, &parts, &chunks(session, recent, &s))?
    };
    let mut ranked = parts
        .iter()
        .zip(scores)
        .rev()
        .filter(|(_, v)| *v > 0.0 && *v >= s.threshold)
        .collect::<Vec<_>>();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut ids = BTreeSet::new();
    let mut selected = ranked
        .into_iter()
        .filter(|(p, _)| ids.insert(&p.message.id))
        .take(s.matches)
        .map(|(p, _)| json!({"id":p.message.id,"text":p.text}))
        .collect::<Vec<_>>();
    selected.reverse();
    Ok(if selected.is_empty() {
        Value::Null
    } else {
        Value::Array(selected)
    })
}

pub fn inject(
    plan: &mut PromptPlan,
    matches: &Value,
    history: &[Message],
    names: [&str; 2],
    s: &MemorySettings,
) -> Result<()> {
    let mut lines = Vec::new();
    for hit in matches.as_array().into_iter().flatten() {
        let Some(m) = history.iter().find(|m| hit["id"] == m.id) else {
            continue;
        };
        let speaker = match m.role {
            Role::User => names[1],
            Role::Assistant => names[0],
            Role::System => "System",
        };
        if let Some(text) = hit["text"].as_str().filter(|t| m.text.contains(t)) {
            lines.push(format!("{speaker}: {text}"));
            if text == m.text {
                plan.sections
                    .retain(|s| s.id != format!("history:{}", m.id));
            }
        }
    }
    if lines.is_empty() {
        return Ok(());
    }
    let content = s.vector_template.replace("{{messages}}", &lines.join("\n"));
    insert(
        plan,
        vec![section("recall", content, Role::System)],
        s.vector_position,
        s.vector_depth,
    )
}
