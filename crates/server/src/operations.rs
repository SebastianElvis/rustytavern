use std::sync::Arc;

use rustytavern::{
    Error, Result,
    app::PluginManager,
    card::Card,
    prompt::PromptOptions,
    provider::{ProviderConfig, ProviderKind},
    runtime::{
        GenerationHandle,
        memory::{self, Checkpoint},
    },
    session::{Persona, Session},
    store::now_ms,
};
use serde::Serialize;
use serde_json::{Value, json};

use crate::{Server, protocol::*};
use base64::{Engine, engine::general_purpose::STANDARD};

#[derive(Default)]
pub(crate) struct Output {
    pub value: Value,
    pub handle: Option<GenerationHandle>,
}
impl Output {
    fn write(&mut self, value: &impl Serialize) -> Result<()> {
        self.value = serde_json::to_value(value)?;
        Ok(())
    }
    fn download(&mut self, bytes: &[u8]) -> Result<()> {
        self.write(&json!({"download":STANDARD.encode(bytes)}))
    }
}

impl MessageInput {
    fn read(self) -> Result<String> {
        self.message
            .ok_or_else(|| Error::new("invalid_message", "The command requires a message."))
    }
}

pub(crate) async fn execute(
    server: &Server,
    req: Request,
    local: bool,
    cancellation: tokio_util::sync::CancellationToken,
) -> Result<Output> {
    let Request {
        command,
        upload,
        expected_version,
        previous_title,
        settings_tag,
    } = req;
    let bytes = || {
        STANDARD
            .decode(upload.as_deref().unwrap_or_default())
            .map_err(Error::context("invalid_upload", "The upload is invalid."))
    };
    let mut output = Output::default();
    let mut store = server.store.checked(expected_version, previous_title);
    let mut app = server.app(&store)?;
    let tag = server.tag(&app.config)?;
    if settings_tag.is_some_and(|t| t != tag) {
        return Err(crate::stale());
    }
    if let Command::Media { command } = command {
        use rustytavern::media::*;
        match command {
            MediaCommand::Setup { provider, only } => {
                if app.config.media.is_some()
                    || app.config.provider(&provider)?.kind != ProviderKind::OpenRouter
                {
                    return Err(Error::new(
                        "configuration",
                        "Select an OpenRouter provider for a home without media settings.",
                    ));
                }
                let mut media = MediaConfig::openrouter(&provider)?;
                if let Some(kind) = only {
                    match serde_json::from_value(json!(kind))? {
                        MediaKind::Image => media.default_video_profile = None,
                        MediaKind::Video => media.default_image_profile = None,
                    }
                    media.profiles.retain(|name, _| name == &kind);
                }
                app.config.media = Some(media);
                server.save(&app, &tag)?;
                output.write(&app.config.redacted()?["media"])?;
            }
            MediaCommand::Models { profile } => output.write(&app.media_models(&profile).await?)?,
            MediaCommand::Regenerate { id } => output.write(&app.regenerate_media(&id)?)?,
            MediaCommand::Generate(input) => {
                let MediaGenerate {
                    session,
                    kind,
                    message,
                    prompt,
                    negative,
                    style,
                    profile,
                    seed,
                    source,
                    no_context,
                    describe,
                    reviewed_prompt,
                    reference_model,
                    preview,
                } = *input;
                let mut job = app.prepare_media(
                    &session,
                    serde_json::from_value(json!(kind))?,
                    MediaInput {
                        message,
                        prompt,
                        negative,
                        style,
                        profile,
                        seed,
                        source,
                        no_context,
                        reference_model,
                        describe,
                    },
                )?;
                if describe {
                    app.describe_media(&mut job, reviewed_prompt).await?;
                } else if reviewed_prompt.is_some() {
                    return Err(crate::invalid());
                }
                if !preview {
                    app.store.save_media(&job, None)?;
                }
                output.write(&job)?;
            }
            MediaCommand::Character {
                character,
                appearance,
                negative,
                style,
                reference,
            } => {
                app.store.card(&character)?;
                let settings = Character {
                    appearance_prompt: appearance.unwrap_or_default(),
                    negative_prompt: negative.unwrap_or_default(),
                    default_style: style,
                    reference_asset_uri: reference,
                };
                app.store
                    .state_write(CHARACTER, &character, &json!(settings))?;
                output.write(&settings)?;
            }
            MediaCommand::Import {
                session, message, ..
            } => {
                output.write(&app.import_image(session, message, bytes()?).await?)?;
            }
            MediaCommand::List { session } => {
                output.write(&app.store.media_jobs(Some(&session))?)?
            }
            MediaCommand::Status { id } => output.write(&app.store.media_job(&id)?)?,
            MediaCommand::Share { id, off } => {
                let mut job = app.store.media_job(&id)?;
                if job.asset.is_none() {
                    return Err(crate::invalid());
                }
                job.send_to_model = !off;
                app.store.save_media(&job, Some(Status::Completed))?;
                output.write(&job)?;
            }
            MediaCommand::Cancel { id } => output.write(&app.cancel_media(&id)?)?,
            MediaCommand::Export { id, .. } => {
                output.download(&app.media_bytes(&app.store.media_job(&id)?)?)?
            }
        }
        return Ok(output);
    }
    let mut candidate = None;
    if let Command::Session {
        command: SessionCommand::Set { session, key, .. } | SessionCommand::Unset { session, key },
    } = &command
    {
        use rustytavern::config::SESSION_SETTINGS;
        let revision = app
            .store
            .state_record(SESSION_SETTINGS, session)?
            .map_or(0, |r| r.0);
        let val = match &command {
            Command::Session {
                command: SessionCommand::Set { value, .. },
            } => Some(rustytavern::config::parse_value(value)?),
            _ => None,
        };
        let settings = app.proposed_setting(session, key, val)?;
        store = store.with_setting(SESSION_SETTINGS, session, revision, settings.clone());
        app.store = Arc::new(store);
        candidate = Some(settings);
    }
    let session = match &command {
        Command::Chat { session, .. }
        | Command::Prompt {
            command: PromptCommand::Inspect { session, .. },
        }
        | Command::Session {
            command:
                SessionCommand::Regenerate { session, .. }
                | SessionCommand::Retry { session, .. }
                | SessionCommand::Continue { session, .. }
                | SessionCommand::Impersonate { session, .. }
                | SessionCommand::Configure { session, .. },
        }
        | Command::Memory {
            command: MemoryCommand::Update { session, .. },
        } => Some(session.as_str()),
        _ => None,
    };

    let needs_runtime = matches!(
        &command,
        Command::Chat { .. }
            | Command::Prompt { .. }
            | Command::PluginAlias(_)
            | Command::Card {
                command: CardCommand::Fetch { .. } | CardCommand::Import { .. }
            }
            | Command::Plugin {
                command: PluginCommand::Install { .. }
                    | PluginCommand::Enable { .. }
                    | PluginCommand::Bind { .. }
                    | PluginCommand::Run { .. }
            }
            | Command::Session {
                command: SessionCommand::New { .. }
                    | SessionCommand::Regenerate { .. }
                    | SessionCommand::Retry { .. }
                    | SessionCommand::Continue { .. }
                    | SessionCommand::Impersonate { .. }
                    | SessionCommand::Configure { .. }
            }
            | Command::Memory {
                command: MemoryCommand::Update { .. }
            }
            | Command::Preset {
                command: PresetCommand::Inspect { resolved: true, .. }
            }
    );
    let effective = match &candidate {
        Some(v) => app.merged(v)?,
        None => app.configuration_for(session)?,
    };
    let registry = if needs_runtime || candidate.is_some() {
        app.registry_with(&effective).await?
    } else {
        app.registry_with(&Default::default()).await?
    };
    let mut manager = PluginManager::open(app.store.clone(), registry.clone(), &effective.plugins);
    if needs_runtime || candidate.is_some() {
        manager.restore().await?;
    }
    let runtime = rustytavern::app::runtime(&manager, Arc::new(app.credentials())).await?;
    match command {
        Command::Model { command } => match command {
            ModelCommand::Discover {
                provider,
                endpoint,
                input,
                output: modality,
                parameter,
            } => {
                use rustytavern::provider::catalog::{CatalogFilter, fetch};
                let config = app.config.provider(&provider)?;
                if !local
                    && config.api_key_env.is_some()
                    && let Some(url) = &endpoint
                {
                    let origin =
                        |value: &str| reqwest::Url::parse(value).ok().map(|url| url.origin());
                    if origin(url).is_none()
                        || config.endpoint.as_deref().and_then(origin) != origin(url)
                    {
                        return Err(Error::new(
                            "configuration",
                            "Use the provider address for a catalog that needs a key.",
                        ));
                    }
                }
                let credentials = app.credentials();
                let mut catalog =
                    fetch(&config, endpoint.as_deref(), &credentials, cancellation).await?;
                let filter = CatalogFilter {
                    input_modality: input,
                    output_modality: modality,
                    supported_parameter: parameter,
                };
                catalog.models.retain(|model| filter.matches(model));
                output.write(&catalog)?;
            }
            ModelCommand::Select { provider, model } => {
                let config = crate::settings::select_model(&mut app, &provider, model)?;
                server.save(&app, &tag)?;
                output.write(&json!({"provider":provider,"configuration":config}))?;
            }
        },
        Command::Worldbook { command } => match command {
            WorldbookCommand::Import { .. } => {
                let book = rustytavern::card::WorldBook::import(&bytes()?)?;
                app.store.save_worldbook(&book)?;
                output.write(&json!({"id":book.id(),"document":book.document()}))?;
            }
            WorldbookCommand::Inspect { worldbook } => {
                let book = app.store.worldbook(&worldbook)?;
                output.write(&json!({"id":book.id(),"document":book.document()}))?;
            }
            WorldbookCommand::List => output.write(&app.store.list("worldbook")?)?,
            WorldbookCommand::Export {
                worldbook,
                output: _,
            } => {
                output.download(app.store.worldbook(&worldbook)?.export_original())?;
            }
            WorldbookCommand::Bind {
                session,
                books,
                expected_version,
            } => {
                let target = app.store.session(&session)?;
                let mut configuration = target.configuration()?;
                configuration.worldbook_ids = books;
                output.write(&app.store.configure_session(
                    &session,
                    expected_version.unwrap_or(target.version),
                    configuration,
                )?)?;
            }
        },
        Command::Extension {
            command: ExtensionCommand::List,
        } => output.write(&app.config.extensions)?,
        Command::Plugin { command } => {
            match command {
                PluginCommand::Install {
                    path,
                    grant,
                    trust_processes,
                } => output.write(
                    &manager
                        .install(&path, grant.into_iter().collect(), trust_processes)
                        .await?,
                )?,
                PluginCommand::List { .. } | PluginCommand::Inspect { .. } => {
                    let mut records = registry
                        .lock()
                        .await
                        .inspect()
                        .iter()
                        .map(serde_json::to_value)
                        .collect::<std::result::Result<Vec<_>, _>>()?;
                    records.extend(manager.list()?);
                    if let PluginCommand::Inspect { plugin: id, .. } = command {
                        output.write(
                            &records
                                .into_iter()
                                .find(|p| p["manifest"]["id"] == id)
                                .ok_or_else(|| {
                                    Error::new("not_found", "The plugin does not exist.")
                                })?,
                        )?;
                    } else {
                        output.write(&records)?;
                    }
                }
                PluginCommand::Enable { plugin } => {
                    manager.enable(&plugin).await?;
                    output.write(&json!({"enabled":plugin}))?;
                }
                PluginCommand::Disable { plugin } => {
                    manager.disable(&plugin).await?;
                    output.write(&json!({"disabled":plugin}))?;
                }
                PluginCommand::Uninstall { plugin } => {
                    manager.uninstall(&plugin).await?;
                    output.write(&json!({"uninstalled":plugin}))?;
                }
                PluginCommand::Run { command, input } => {
                    let mut arguments: Value =
                        serde_json::from_str(input.args.as_deref().unwrap_or("{}"))?;
                    if let Some(url) = input.url {
                        if !arguments.is_object() {
                            return Err(Error::new(
                                "invalid_command_arguments",
                                "The command requires an argument object.",
                            ));
                        }
                        arguments["url"] = json!(url);
                    }
                    let cancellation = cancellation.clone();
                    let result = manager
                        .run_command(&command, arguments, cancellation)
                        .await?;
                    output.write(&result)?;
                }
                PluginCommand::Bind { service, plugin } => {
                    manager.bind(service.clone(), plugin.clone()).await?;
                    output.write(&json!({"service":service,"plugin":plugin}))?;
                }
            }
            if app.config.plugins.entries != manager.settings().entries
                || app.config.plugins.enabled != manager.settings().enabled
                || app.config.plugins.bindings != manager.settings().bindings
            {
                app.config.plugins = manager.settings().clone();
                server.save(&app, &tag)?;
            }
        }
        Command::Preset {
            command: PresetCommand::Inspect {
                preset, resolved, ..
            },
        } => {
            if preset != "tavern" {
                return Err(Error::new("invalid_preset", "The preset does not exist."));
            }
            if resolved {
                output.write(&manager.composition().await?)?;
            } else {
                output.write(
                    &json!({"preset":preset,"essential_plugins":registry.lock().await.inspect(),"installed_plugins":manager.list()?}),
                )?;
            }
        }
        Command::Media { .. }
        | Command::PluginAlias(_)
        | Command::Web
        | Command::Stop
        | Command::Authorize { .. } => {
            return Err(Error::new(
                "invalid_command",
                "The client owns this command.",
            ));
        }
        Command::Card { command } => match command {
            CardCommand::Remove { character } => {
                server.store.replace_card(&character, None)?;
                output.write(&json!({"removed":character}))?;
            }
            CardCommand::Update { character, .. } => {
                let card = app.store.card(&character)?;
                let edited = Card::import(&edited_bytes(&card, &bytes()?)?)?;
                server.store.replace_card(&character, Some(&edited))?;
                output.write(&inspect_card(&edited))?;
            }
            CardCommand::Import { .. } => {
                let card = runtime.import_card(bytes()?).await?;
                output.write(&inspect_card(&card))?;
            }
            CardCommand::Inspect { character, .. } => {
                output.write(&inspect_card(&app.store.card(&character)?))?
            }
            CardCommand::Asset {
                character,
                uri,
                output: _,
            } => {
                let bytes = app.store.card(&character)?.embedded_asset(&uri)?;
                output.download(&bytes)?;
            }
            CardCommand::List { .. } => output.write(&app.store.list("card")?)?,
            CardCommand::Fetch {
                url,
                source,
                preview,
                ..
            } => {
                let cancellation = cancellation.clone();
                let result = manager
                    .fetch_card(&url, &source, !preview, cancellation)
                    .await?;
                if preview && local {
                    output.write(&result)?;
                } else {
                    output.write(&inspect_card(&result))?;
                }
            }
            CardCommand::Export {
                character,
                output: _,
                normalized,
                patch: _,
            } => {
                let card = app.store.card(&character)?;
                let bytes = if upload.is_some() {
                    edited_bytes(&card, &bytes()?)?
                } else if normalized {
                    serde_json::to_vec_pretty(&card.document)?
                } else {
                    card.export_original().to_vec()
                };
                output.download(&bytes)?;
            }
        },
        Command::Persona { command } => match command {
            PersonaCommand::Export { persona, output: _ } => {
                let export = rustytavern::session::PersonaExport {
                    schema_version: 1,
                    persona: app.store.persona(&persona)?,
                };
                output.download(&export.encode()?)?;
            }
            PersonaCommand::Create {
                name, description, ..
            } => {
                let description = description.unwrap_or_default();
                let persona = Persona::new(name, description)?;
                app.store.save_persona(&persona)?;
                output.write(&persona)?;
            }
            PersonaCommand::Show { persona, .. } => output.write(&app.store.persona(&persona)?)?,
            PersonaCommand::List { .. } => output.write(&app.store.list("persona")?)?,
        },
        Command::Session { command } => match command {
            SessionCommand::Set { session, .. } | SessionCommand::Unset { session, .. } => {
                let target = app.store.session(&session)?;
                let adopted = runtime
                    .configure_session(&target, runtime.provider_config(&session).await?)
                    .await?;
                output.write(&json!({"settings":rustytavern::config::safe_overrides(candidate.unwrap_or_default()),"version":adopted.version}))?;
            }
            SessionCommand::Settings { session } => {
                app.store.session(&session)?;
                let effective = app.configuration_for(Some(&session))?;
                output.write(&json!({"settings":rustytavern::config::safe_overrides(app.session_settings(&session)?),"enabled_plugins":effective.plugins.enabled()}))?;
            }
            SessionCommand::Configure {
                session,
                provider,
                model,
                context_limit,
                output_limit,
                expected_version,
                keep_prompt,
            } => {
                let mut target = app.store.session(&session)?;
                target.provider = provider.unwrap_or(target.provider);
                let config = app.config.provider(&target.provider)?;
                target.model = model.unwrap_or_else(|| {
                    if config.model.is_empty() {
                        target.model.clone()
                    } else {
                        config.model.clone()
                    }
                });
                let prompt = if keep_prompt {
                    target.options.clone()
                } else {
                    app.config.prompt.clone().unwrap_or_default()
                };
                target.options = PromptOptions {
                    context_limit: context_limit
                        .unwrap_or(prompt.context_limit.min(config.context_limit)),
                    output_limit: output_limit
                        .unwrap_or(prompt.output_limit.min(config.output_limit)),
                    ..prompt
                };
                target.version = expected_version.unwrap_or(target.version);
                output.write(&runtime.configure_session(&target, config).await?)?;
            }
            SessionCommand::AcceptDraft {
                session,
                generation,
                expected_version,
            } => {
                let version = expected_version.unwrap_or(app.store.session(&session)?.version);
                output.write(&app.store.accept_draft(&session, &generation, version)?)?;
            }
            SessionCommand::New {
                character,
                persona,
                provider,
                model,
                greeting,
                accept_reduced,
                ..
            } => {
                let card = app.store.card(&character)?;
                let config = app.config.provider(&provider)?;
                let selected = if greeting == 0 {
                    card.text("first_mes").to_owned()
                } else {
                    card.data()["alternate_greetings"]
                        .as_array()
                        .and_then(|values| values.get(greeting - 1))
                        .and_then(Value::as_str)
                        .ok_or_else(|| {
                            Error::new("invalid_greeting", "The greeting index does not exist.")
                        })?
                        .to_owned()
                };
                let model = model.unwrap_or(config.model.clone());
                if model.trim().is_empty() {
                    return Err(Error::new(
                        "configuration",
                        "The session requires a model ID.",
                    ));
                }
                let session = Session {
                    id: String::new(),
                    character_id: character,
                    persona_id: persona,
                    worldbook_ids: Vec::new(),
                    provider,
                    model,
                    head: None,
                    version: 0,
                    accept_reduced,
                    options: {
                        let prompt = app.config.prompt.clone().unwrap_or_default();
                        PromptOptions {
                            context_limit: prompt.context_limit.min(config.context_limit),
                            output_limit: prompt.output_limit.min(config.output_limit),
                            ..prompt
                        }
                    },
                    composition: json!({}),
                    title: None,
                    hidden: Vec::new(),
                };
                output.write(
                    &runtime
                        .create_session(&session, Some(&selected), config)
                        .await?,
                )?;
            }
            SessionCommand::Show { session, .. } => {
                let generations = app.store.generations(&session)?.iter().map(|g| json!({"id":g.id,"user_node":g.user_node,"status":g.status,"draft":g.draft,"accepted_message":g.accepted_message,"usage":g.usage,"error":g.error})).collect::<Vec<_>>();
                output.write(
                    &json!({"session":app.store.session(&session)?,"history":app.store.history(&session)?,"messages":app.store.messages(&session)?,"generations":generations}),
                )?;
            }
            SessionCommand::List { .. } => output.write(&app.store.list("session")?)?,
            SessionCommand::Export {
                session,
                output: _,
                include_traces,
            } => {
                output.download(
                    &app.store
                        .export_session(&session, include_traces)?
                        .encode()?,
                )?;
            }
            SessionCommand::Regenerate { session, .. } | SessionCommand::Retry { session, .. } => {
                output.handle = Some(
                    runtime
                        .regenerate(&session, runtime.provider_config(&session).await?)
                        .await?,
                );
            }
            SessionCommand::Continue { session, .. } => {
                output.handle = Some(
                    runtime
                        .continue_reply(&session, runtime.provider_config(&session).await?)
                        .await?,
                );
            }
            SessionCommand::Impersonate { session, .. } => {
                output.handle = Some(
                    runtime
                        .impersonate(&session, runtime.provider_config(&session).await?)
                        .await?,
                );
            }
            SessionCommand::Fork { session, at } => {
                output.write(&app.store.fork_session(&session, &at)?)?
            }
            SessionCommand::Rename { session, title } => {
                output.write(&app.store.rename_session(&session, &title)?)?
            }
            SessionCommand::Delete { session } => {
                app.store.delete_session(&session)?;
                output.write(&json!({ "deleted": session }))?
            }
            SessionCommand::Hide { session, at, show } => {
                output.write(&app.store.hide_message(&session, &at, !show)?)?
            }
            SessionCommand::Branch { session, at } => {
                output.write(&app.store.select_head(&session, &at)?)?
            }
            SessionCommand::Edit { session, at, input } => {
                output.write(&app.store.edit(&session, &at, &input.read()?)?)?
            }
            SessionCommand::Rebind {
                session,
                character,
                persona,
                accept_reduced,
            } => output.write(&app.store.rebind(
                &session,
                character.as_deref(),
                persona.as_deref(),
                accept_reduced,
            )?)?,
            SessionCommand::Recover { session } => output.write(
                &json!({"interrupted_generations":app.store.recover(&session, now_ms())?}),
            )?,
        },
        Command::Prompt {
            command: PromptCommand::Replay { generation },
        } => output.write(&runtime.replay(&generation).await?)?,
        Command::Prompt {
            command:
                PromptCommand::Inspect {
                    session,
                    input,
                    request: full_request,
                    ..
                },
        } => {
            let request = runtime
                .inspect_request(
                    &session,
                    &input.read()?,
                    runtime.provider_config(&session).await?,
                )
                .await?;
            if full_request {
                output.write(&request)?;
            } else {
                output.write(&request.plan)?;
            }
        }
        Command::Memory { command } => match command {
            MemoryCommand::Update { session, if_due } => output.write(
                &runtime
                    .update_memory(&session, !if_due, cancellation)
                    .await?,
            )?,
            MemoryCommand::Configure {
                session,
                interval,
                settings,
            } => {
                let target = app.store.session(&session)?;
                let mut config = target.configuration()?;
                let mut options = json!(config.options.memory_settings());
                let changes: serde_json::Map<String, Value> = serde_json::from_str(&settings)?;
                options.as_object_mut().unwrap().extend(changes);
                config.options.memory = Some(serde_json::from_value(options)?);
                if interval.is_some() {
                    config.options.memory_interval = interval;
                }
                let updated = app
                    .store
                    .configure_session(&session, target.version, config)?;
                output.write(&json!({"version":updated.version,"settings":updated.options.memory_settings(),"interval":updated.options.memory_interval()}))?;
            }
            MemoryCommand::Index { session } => {
                let target = app.store.session(&session)?;
                let indexed = memory::vectors::index(
                    app.store.as_ref(),
                    &target,
                    &app.credentials(),
                    cancellation,
                )
                .await?;
                output.write(&json!({"indexed":indexed}))?;
            }
            MemoryCommand::Purge { session } => {
                server
                    .store
                    .checked(expected_version, None)
                    .purge_vectors(&session)?;
                output.write(&json!({"purged":true}))?;
            }
            MemoryCommand::Show { session } => {
                let target = app.store.session(&session)?;
                let store = app.store.as_ref();
                let history = memory::visible(store, &target)?;
                let checkpoint = Checkpoint::read(store, &target, &history, false)?;
                let pending = checkpoint.memory.pending(&history);
                let (indexed, chunks) = memory::vectors::stats(store, &target, &history)?;
                output.write(&json!({"version":target.version,"memory":checkpoint.memory,"pending":pending.len(),"words":memory::words(pending),"tokens":memory::tokens(pending),"total":history.len(),
                    "due":memory::ready(&target,pending),"interval":target.options.memory_interval(),"settings":target.options.memory_settings(),
                    "revision":checkpoint.revision,"can_restore":checkpoint.previous>0,"indexed":indexed,"chunks":chunks,
                    "has_vectors":server.store.has_vectors(&session)?,"legacy_facts":memory::legacy_facts(store,&target)?}))?;
            }
            MemoryCommand::Restore {
                ref session,
                revision,
            }
            | MemoryCommand::Edit {
                ref session,
                revision,
                ..
            } => {
                let target = app.store.session(session)?;
                let store = app.store.as_ref();
                let history = memory::visible(store, &target)?;
                let restore = matches!(command, MemoryCommand::Restore { .. });
                let mut checkpoint = Checkpoint::read(store, &target, &history, restore)?;
                if revision.is_some_and(|r| r != checkpoint.revision) {
                    return Err(crate::stale());
                }
                if let MemoryCommand::Edit { summary, facts, .. } = command {
                    let current = &mut checkpoint.memory;
                    if let Some(summary) = summary {
                        current.through = if summary.trim().is_empty() {
                            None
                        } else {
                            current
                                .through
                                .clone()
                                .or_else(|| history.last().map(|m| m.id.clone()))
                        };
                        current.summary = summary.trim().to_owned();
                    }
                    if let Some(facts) = facts {
                        current.facts = facts
                            .lines()
                            .map(|line| line.trim().trim_start_matches(['-', '*']).trim())
                            .filter(|line| !line.is_empty())
                            .map(str::to_owned)
                            .collect();
                    }
                }
                checkpoint.save(store, &target, &history, restore)?;
                output.write(&json!({"memory":checkpoint.memory}))?;
            }
        },
        Command::Config { command } => match command {
            ConfigCommand::Show => output.write(&crate::settings::redacted(&app, local)?)?,
            ConfigCommand::Capabilities => output.write(
                &[
                    ProviderKind::OpenRouter,
                    ProviderKind::OpenAi,
                    ProviderKind::Anthropic,
                    ProviderKind::Gemini,
                    ProviderKind::Custom,
                ]
                .map(ProviderKind::capabilities),
            )?,
            ConfigCommand::Provider {
                test,
                name,
                kind,
                model,
                endpoint,
                api_key,
                context_limit,
                output_limit,
                parameters,
                routing,
                merge_system_messages,
            } => {
                let endpoint = if kind == "openuncensored" {
                    Some(rustytavern::provider::catalog::OPENUNCENSORED.to_owned())
                } else {
                    endpoint
                };
                let kind = match kind.as_str() {
                    "openrouter" => ProviderKind::OpenRouter,
                    "openai" => ProviderKind::OpenAi,
                    "anthropic" => ProviderKind::Anthropic,
                    "gemini" => ProviderKind::Gemini,
                    "custom" | "openuncensored" => ProviderKind::Custom,
                    _ => return Err(crate::invalid()),
                };
                if name.trim().is_empty() {
                    return Err(Error::new("configuration", "Enter a provider name."));
                }
                if context_limit <= output_limit || output_limit == 0 {
                    return Err(Error::new(
                        "configuration",
                        "The output limit must be positive and below the context limit.",
                    ));
                }
                let select = !model.trim().is_empty();
                let mut config = ProviderConfig {
                    kind,
                    endpoint,
                    context_limit,
                    output_limit,
                    parameters: serde_json::from_str(&parameters)?,
                    merge_system_messages,
                    routing: routing
                        .map(|value| serde_json::from_str(&value))
                        .transpose()?,
                    ..app
                        .config
                        .providers
                        .get(&name)
                        .map(|p| p.settings.clone())
                        .unwrap_or_default()
                };
                if select {
                    config.model = model;
                }
                if let Some(old) = app.config.providers.get(&name)
                    && old.api_key.is_some()
                    && (config.endpoint != old.settings.endpoint
                        || config.kind != old.settings.kind)
                    && api_key.is_none()
                {
                    return Err(Error::new(
                        "configuration",
                        "A new endpoint requires a new key or a new profile.",
                    ));
                }
                if config.endpoint.as_deref()
                    == Some(rustytavern::provider::catalog::OPENUNCENSORED)
                    && api_key
                        .as_ref()
                        .or_else(|| app.config.providers.get(&name)?.api_key.as_ref())
                        .is_none_or(|key| key.trim().is_empty())
                {
                    return Err(Error::new(
                        "configuration",
                        "Enter an OpenUncensored API key.",
                    ));
                }
                app.config.set_provider(&name, config, api_key);
                if test {
                    let mut config = app.config.provider(&name)?;
                    if kind != ProviderKind::Custom && config.api_key_env.is_none() {
                        return Err(Error::new(
                            "configuration",
                            "Enter an API key to test this provider.",
                        ));
                    }
                    config.timeout_seconds = config.timeout_seconds.min(20);
                    let endpoint = config
                        .endpoint
                        .as_deref()
                        .filter(|_| kind == ProviderKind::Custom)
                        .map(|url| url.trim_end_matches('/').trim_end_matches("/chat"));
                    let catalog = rustytavern::provider::catalog::fetch(
                        &config,
                        endpoint,
                        &app.credentials(),
                        cancellation,
                    )
                    .await?;
                    let ids = catalog.models.into_iter().map(|m| m.id).collect::<Vec<_>>();
                    output.write(&json!({"models":ids}))?;
                    return Ok(output);
                }
                if select && app.config.default_provider.is_none() {
                    app.config.default_provider = Some(name.clone())
                }
                server.save(&app, &tag)?;
                output.write(&json!({"provider":name}))?;
            }
            ConfigCommand::Preset { .. } => {
                let preset = serde_json::from_slice(&bytes()?)?;
                let base = app.config.prompt.clone().unwrap_or_default();
                let prompt = rustytavern::prompt::import_sillytavern(&preset, base)?;
                let summary =
                    json!({"blocks":prompt.blocks.len(),"prefill":!prompt.prefill.is_empty()});
                app.config.prompt = Some(prompt);
                server.save(&app, &tag)?;
                output.write(&summary)?;
            }
        },
        Command::Chat {
            session,
            input,
            events: _,
            idempotency_key,
        } => {
            let config = runtime.provider_config(&session).await?;
            output.handle = Some(
                runtime
                    .with_attachments(app.chat_attachments(&session)?)
                    .start(&session, &input.read()?, idempotency_key.as_deref(), config)
                    .await?,
            );
        }
    }
    Ok(output)
}

fn inspect_card(card: &Card) -> Value {
    json!({"id":card.id,"source_hash":card.source_hash,"format":card.format,"selected_envelope":card.selected_envelope,"conflicting_envelopes":card.conflicting_envelopes,"document":card.document,"diagnostics":card.diagnostics,"provenance":card.provenance,"decoder":card.decoder})
}
fn edited_bytes(card: &Card, patch: &[u8]) -> Result<Vec<u8>> {
    let mut document = card.document.clone();
    merge_patch(&mut document, &serde_json::from_slice(patch)?);
    card.export_edited(&document)
}
fn merge_patch(target: &mut Value, patch: &Value) {
    if let Some(object) = patch.as_object() {
        if !target.is_object() {
            *target = json!({});
        }
        for (key, value) in object {
            if value.is_null() {
                target.as_object_mut().map(|o| o.remove(key));
            } else {
                merge_patch(&mut target[key], value);
            }
        }
    } else {
        *target = patch.clone();
    }
}
