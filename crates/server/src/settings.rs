use super::*;
use protocol::*;
use rustytavern::{card::Card, plugins, runtime::policy::AgentPolicy};

pub fn redacted(app: &Application, local: bool) -> rustytavern::Result<Value> {
    if local {
        return app.config.redacted();
    }
    let mut config = app.config.clone();
    config.plugins.entries.retain(|id, _| id == "agent");
    for profile in config.providers.values_mut() {
        profile.api_key = None;
    }
    config.redacted()
}
pub fn check(req: &protocol::Request, local: bool) -> Result<()> {
    if local {
        return Ok(());
    }
    match &req.command {
        Command::Plugin {
            command: PluginCommand::Install { .. },
        }
        | Command::PluginAlias(_) => return Err(forbidden().into()),
        Command::Session {
            command: SessionCommand::Set { key, .. } | SessionCommand::Unset { key, .. },
        } if !(key == "plugins.enabled"
            || key == "plugins.agent"
            || key.starts_with("media.")
            || key.starts_with("plugins.agent.")) =>
        {
            return Err(forbidden().into());
        }
        Command::Session {
            command:
                SessionCommand::New { .. }
                | SessionCommand::List { .. }
                | SessionCommand::Show { .. }
                | SessionCommand::Settings { .. }
                | SessionCommand::Export { .. }
                | SessionCommand::Recover { .. },
        } => {}
        Command::Chat {
            idempotency_key: None,
            ..
        } => {
            return Err(Error::new(
                "invalid_input",
                "The chat request requires a submission ID.",
            )
            .into());
        }
        Command::Chat { .. }
        | Command::Session { .. }
        | Command::Worldbook {
            command: WorldbookCommand::Bind { .. },
        } if req.expected_version.is_none() => {
            return Err(Error::new(
                "invalid_input",
                "Reload the chat to get its current version.",
            )
            .into());
        }
        Command::Media {
            command: MediaCommand::Setup { .. },
        }
        | Command::Plugin {
            command:
                PluginCommand::Enable { .. }
                | PluginCommand::Disable { .. }
                | PluginCommand::Bind { .. }
                | PluginCommand::Uninstall { .. },
        }
        | Command::Config {
            command: ConfigCommand::Provider { .. } | ConfigCommand::Preset { .. },
        }
        | Command::Model {
            command: ModelCommand::Select { .. },
        } if req.settings_tag.is_none() => return Err(stale().into()),
        _ => {}
    }
    Ok(())
}
#[derive(Deserialize, Default)]
pub struct Filter {
    #[serde(default)]
    offset: usize,
}
pub async fn bootstrap(State(s): State<Shared>, Query(f): Query<Filter>) -> Result<Json<Value>> {
    tokio::task::spawn_blocking(move || {
        let app = s.app(&s.store)?;
        let mut config = redacted(&app,false)?;
        let prompt = app.config.prompt.clone().unwrap_or_default();
        config["prompt"] = json!(prompt);
        config["memory_defaults"] = json!(prompt.memory_settings());
        for (name, profile) in &app.config.providers {
            let entry = &mut config["providers"][name];
            entry["configured"] = json!(profile.api_key.is_some());
            entry.as_object_mut().ok_or_else(invalid)?.remove("model");
        }
        if let Some(name) = &app.config.default_provider
            && let Some(p) = app.config.providers.get(name)
            && !p.settings.model.is_empty() {
            config["chat_model"] = json!({"provider":name,"model":p.settings.model});
        }
        let enabled = app.config.plugins.enabled();
        let installed = app.config.plugins.installed()?.into_iter().map(|(id,p)|{
            json!({"id":id, "grants":p.grants, "enabled":enabled.contains(&id)})
        }).collect::<Vec<_>>();
        let mut cards = app.store.list("card")?;
        let mut books = app.store.list("worldbook")?;
        for card in &mut cards {
            let d = &card["document"]["data"];
            let portrait = card["format"] == "png" || matches!(card["format"].as_str(), Some("charx" | "jpeg_charx"))
                && d["assets"].as_array().is_some_and(|assets| assets.iter().any(|asset|
                    asset["type"] == "icon" && asset["uri"].as_str().is_some_and(|uri| uri.starts_with("embeded://"))
                ));
            *card = json!({
                "id": card["id"], "name": d["name"], "description": d["description"],
                "tags": d["tags"], "creator":d["creator"], "favorite":d["extensions"]["fav"]==true,
                "embedded_book": books.iter().find(|b| b["document"] == d["character_book"]).map(|b| &b["id"]),
                "first_mes": d["first_mes"], "alternates": d["alternate_greetings"],
                "portrait": portrait,
                "format": card["format"], "diagnostics": card["diagnostics"]
            });
        }
        for book in &mut books {
            let doc = &book["document"];
            let data = doc.get("data").filter(|_| doc.get("spec").is_some()).unwrap_or(doc);
            let count = data["entries"].as_array().map(Vec::len)
                .or_else(|| data["entries"].as_object().map(|entries| entries.len()));
            let name = data["name"].as_str().filter(|name| !name.trim().is_empty())
                .or_else(|| cards.iter().find(|c| c["embedded_book"] == book["id"])?.get("name")?.as_str());
            *book = json!({"id":book["id"], "name":name, "count":count});
        }
        Ok(Json(json!({
            "config": config, "tag":s.tag(&app.config)?, "installed":installed,
            "sessions": s.store.recent(f.offset)?, "cards":cards, "removed_cards":s.store.removed_cards()?,
            "personas": app.store.list("persona")?, "books":books
        })))
    }).await.map_err(|_|invalid())?
}
fn text<'a>(data: &'a Value, key: &str) -> rustytavern::Result<&'a str> {
    data[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| Error::new("invalid_input", format!("Enter a value for {key}.")))
}
pub(super) fn select_model(
    app: &mut Application,
    provider: &str,
    model: String,
) -> rustytavern::Result<rustytavern::provider::ProviderConfig> {
    use rustytavern::provider::ProviderAdapter;
    use rustytavern::provider::ProviderKind;
    let mut config = app.config.provider(provider)?;
    let model = if config.kind == ProviderKind::Gemini {
        model.strip_prefix("models/").unwrap_or(&model).to_owned()
    } else {
        model
    };
    rustytavern::provider::HttpProvider.validate_config(&model, &config)?;
    config.model = model;
    app.config.set_provider(provider, config.clone(), None);
    Ok(config)
}
pub async fn update(
    State(s): State<Shared>,
    Extension(Local(local)): Extension<Local>,
    Json(data): Json<Value>,
) -> Result<Json<Value>> {
    let mut app = s.app(&s.store)?;
    let tag = s.tag(&app.config)?;
    if data["tag"] != tag {
        return Err(stale().into());
    }
    if let Some(m) = data.get("media_catalog") {
        let catalog = app
            .media_catalog(
                serde_json::from_value(m["kind"].clone())?,
                m["provider"].as_str(),
                m["provider_ref"].as_str(),
            )
            .await?;
        return Ok(Json(catalog));
    }
    if let Some(p) = data.get("prompt") {
        let prompt: rustytavern::prompt::PromptOptions = serde_json::from_value(p.clone())?;
        if prompt.output_limit == 0 || prompt.context_limit <= prompt.output_limit {
            return Err(Error::new(
                "invalid_input",
                "The output limit must be positive and below the context limit.",
            )
            .into());
        }
        prompt.memory_settings().validate()?;
        app.config.prompt = Some(prompt);
    }
    if let Some(a) = data.get("agent") {
        let policy: AgentPolicy = serde_json::from_value(a.clone())?;
        if !(1..=64).contains(&policy.max_steps) {
            return Err(
                Error::new("invalid_input", "The step limit must be between 1 and 64.").into(),
            );
        }
        app.config
            .plugins
            .entries
            .insert("agent".into(), json!(policy));
    }
    if let Some(m) = data.get("media_model") {
        app.set_media_model(
            serde_json::from_value(m["kind"].clone())?,
            text(m, "profile")?,
            m["model"].as_str().ok_or_else(invalid)?,
            m["provider"].as_str(),
            m["provider_ref"].as_str(),
        )?;
    }
    if let Some(m) = data.get("chat_model") {
        let provider = text(m, "provider")?;
        select_model(&mut app, provider, text(m, "model")?.trim().into())?;
        app.config.default_provider = Some(provider.into());
    } else if let Some(p) = data.get("default_provider") {
        let name = p.as_str();
        if !local && name.is_some_and(|n| !app.config.providers.contains_key(n)) {
            return Err(Error::new("invalid_input", "Select an existing provider.").into());
        }
        app.config.default_provider = name.map(String::from);
    }
    if let Some(server) = data.get("server") {
        let name = text(server, "name")?;
        let table = app
            .config
            .plugins
            .entries
            .get_mut("mcp")
            .and_then(|v| v["servers"].get_mut(name))
            .ok_or_else(invalid)?;
        table["disabled"] = json!(server["disabled"].as_bool().ok_or_else(invalid)?);
    }
    if let Some(request) = data.get("authorize") {
        if !matches!(
            text(request, "kind")?,
            "plugin" | "skills" | "mcp" | "override"
        ) {
            return Err(Error::new(
                "invalid_input",
                "The server does not recognize this approval type.",
            )
            .into());
        }
        let id = secret();
        let mut queue = s.pending.lock().unwrap();
        queue.retain(|_, (t, _)| t.elapsed() < Duration::from_secs(300));
        if queue.len() >= 8 {
            return Err(Error::new(
                "invalid_input",
                "The approval queue is full. Review pending requests or try again later.",
            )
            .into());
        }
        queue.insert(id.clone(), (Instant::now(), request.clone()));
        return Ok(Json(json!({"approval":id})));
    }
    s.save(&app, &tag)?;
    Ok(Json(json!({"tag":s.tag(&app.config)?})))
}
pub async fn review(s: Shared, action: &str, data: &Value) -> Result<Value> {
    let id = text(data, "id")?;
    let item = {
        let mut q = s.pending.lock().unwrap();
        q.retain(|_, (t, _)| t.elapsed() < Duration::from_secs(300));
        if action == "review" {
            return Ok(q.get(id).ok_or_else(invalid)?.1.clone());
        }
        q.remove(id).ok_or_else(invalid)?.1
    };
    let mut app = s.app(&s.store)?;
    let tag = s.tag(&app.config)?;
    match text(&item, "kind")? {
        "override" => {
            let session = text(&item, "session")?.to_string();
            let key = text(&item, "key")?.to_string();
            let command = if let Some(value) = item["value"].as_str() {
                SessionCommand::Set {
                    session,
                    key,
                    value: value.into(),
                }
            } else {
                SessionCommand::Unset { session, key }
            };
            operations::execute(
                &s,
                protocol::Request {
                    command: Command::Session { command },
                    upload: None,
                    expected_version: Some(item["version"].as_i64().ok_or_else(invalid)?),
                    previous_title: item["title"].as_str().map(String::from),
                    settings_tag: Some(tag),
                },
                true,
                s.shutdown.child_token(),
            )
            .await?;
            return Ok(json!({"saved":true}));
        }
        "plugin" => {
            let command = PluginCommand::Install {
                path: text(&item, "path")?.into(),
                grant: serde_json::from_value(item["grants"].clone())?,
                trust_processes: item["trust"] == true,
            };
            operations::execute(
                &s,
                protocol::Request {
                    command: Command::Plugin { command },
                    upload: None,
                    settings_tag: Some(tag),
                    previous_title: None,
                    expected_version: None,
                },
                true,
                s.shutdown.child_token(),
            )
            .await?;
            return Ok(json!({"installed":true}));
        }
        "skills" => {
            let path = std::path::Path::new(text(&item, "path")?)
                .canonicalize()
                .map_err(Error::from)?;
            if !path.is_dir() {
                return Err(Error::new("invalid_input", "Select a folder for skills.").into());
            }
            let mut settings =
                app.config.plugins.essential_configuration(&app.home)["skills"].clone();
            let paths = settings["paths"].as_array_mut().ok_or_else(invalid)?;
            if item["remove"] == true {
                paths.retain(|p| p != &json!(path))
            } else {
                paths.push(json!(path))
            }
            app.config.plugins.entries.insert("skills".into(), settings);
        }
        "mcp" => {
            let name = text(&item, "name")?;
            let mut entry = if let Some(url) = item["url"].as_str() {
                json!({"url":url})
            } else {
                let args: Vec<String> = serde_json::from_value(item["args"].clone())?;
                json!({"command":text(&item,"command")?,"args":args})
            };
            entry["disabled"] = json!(true);
            app.config.plugins.entries.entry("mcp".into()).or_default()["servers"][name] = entry;
        }
        _ => return Err(invalid().into()),
    }
    s.save(&app, &tag)?;
    Ok(json!({"saved":true}))
}
pub async fn tools(State(s): State<Shared>, Json(data): Json<Value>) -> Result<Json<Value>> {
    let app = s.app(&s.store)?;
    let config = app.configuration_for(data["session"].as_str())?;
    let entries = config.plugins.essential_configuration(&app.home);
    let skills = &entries["skills"];
    let servers = entries.get("mcp").and_then(|v| v["servers"].as_object());
    Ok(Json(match text(&data, "op")? {
        "test" => {
            let name = text(&data, "name")?;
            let cfg = servers.and_then(|v| v.get(name)).ok_or_else(invalid)?;
            plugins::test_server(name, cfg.clone()).await?
        }
        "skill" => plugins::skill_catalog(skills, Some(text(&data, "name")?))?,
        "preview" => {
            use base64::Engine;
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(text(&data, "upload")?)
                .map_err(|_| invalid())?;
            let card = Card::import(&bytes)?;
            json!({"name":card.name(),"description":card.text("description"),"diagnostics":card.diagnostics,"reduced":card.ensure_compatible(false).is_err()})
        }
        "list" => {
            let agent: AgentPolicy =
                serde_json::from_value(entries.get("agent").cloned().unwrap_or_else(|| json!({})))?;
            let list=servers.into_iter().flatten().map(|(name,v)|json!({"name":name,"disabled":v["disabled"]==true,"transport":if v.get("url").is_some(){"HTTP"}else{"Local process"}})).collect::<Vec<_>>();
            let folders = skills["paths"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|p| std::path::Path::new(p.as_str()?).file_name()?.to_str())
                .collect::<Vec<_>>();
            json!({"skills":plugins::skill_catalog(skills,None)?,"folders":folders,"servers":list,"agent":agent,"enabled":config.plugins.enabled()})
        }
        _ => return Err(invalid().into()),
    }))
}
