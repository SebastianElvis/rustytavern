use crate::client::{Client, Handle as GenerationHandle};
use crate::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use rustytavern::{config::default_home, session::GenerationStatus};
use serde::Serialize;
use std::io::{Read, Write};
use tokio_util::sync::CancellationToken;

static APPROVE_TOOLS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

pub async fn run(cli: Cli) -> Result<()> {
    APPROVE_TOOLS.get_or_init(|| cli.approve_tools);
    let home = cli.home.map(Ok).unwrap_or_else(default_home)?;
    let command = cli.command.unwrap();
    let events = matches!(
        command,
        Command::Chat { events: true, .. }
            | Command::Session {
                command: SessionCommand::Continue { events: true, .. }
                    | SessionCommand::Impersonate { events: true, .. }
                    | SessionCommand::Regenerate { events: true, .. }
                    | SessionCommand::Retry { events: true, .. }
            }
    );
    let generate = matches!(
        command,
        Command::Chat { .. }
            | Command::Session {
                command: SessionCommand::Continue { .. }
                    | SessionCommand::Impersonate { .. }
                    | SessionCommand::Regenerate { .. }
                    | SessionCommand::Retry { .. }
            }
    );
    let value = execute(&home, command).await?;
    if generate {
        return render(
            Client::connect(&home)
                .await?
                .stream(value["generation_id"].as_str().ok_or_else(invalid)?.into())
                .await?,
            events,
        )
        .await;
    }
    output(&value)
}
fn invalid() -> Error {
    Error::new("invalid_input", "The command input is invalid.")
}
pub async fn collect(
    home: PathBuf,
    command: Command,
    cancel: CancellationToken,
) -> Result<Vec<Value>> {
    tokio::select! {
    result=execute(&home,command)=>result.map(|value|vec![value]),
    _=cancel.cancelled()=>Err(Error::new("cancelled","The user cancelled the command.")),
    }
}
pub async fn execute(home: &std::path::Path, mut command: Command) -> Result<Value> {
    let Some(client) = Client::find(
        home,
        !matches!(command, Command::Stop | Command::Authorize { .. }),
    )
    .await?
    else {
        if matches!(command, Command::Stop) {
            return Ok(json!({"stopped":false}));
        }
        return Err(Error::new("server", "The daemon is not running."));
    };
    let mut upload = None;
    let mut output = None;
    let mut record = json!({});
    match &mut command {
        Command::Media {
            command: MediaCommand::Export { output: path, .. },
        } => output = Some(path.clone()),
        Command::Media {
            command: MediaCommand::Import { path, .. },
        } => upload = Some(STANDARD.encode(read_bytes(path, 32 << 20)?)),
        Command::Web => {
            let res = client.post("control/web", &json!({})).await?;
            rustytavern_server::open_browser(res["url"].as_str().ok_or_else(invalid)?)?;
            return Ok(json!({"opened":true}));
        }
        Command::Stop => return client.post("control/stop", &json!({})).await,
        Command::Authorize { id } => {
            let payload = json!({"id":id});
            let change = client.post("control/review", &payload).await?;
            eprintln!("{}", serde_json::to_string_pretty(&change)?);
            eprintln!("Type yes to authorize this change.");
            let mut line = String::new();
            std::io::stdin().read_line(&mut line)?;
            if line.trim() != "yes" {
                return Err(Error::new("cancelled", "The user declined the change."));
            }
            return client.post("control/authorize", &payload).await;
        }
        Command::PluginAlias(args) => {
            let (name, args) = args.split_first().ok_or_else(invalid)?;
            let (args, url) = match args {
                [] => (None, None),
                [url] => (None, Some(url.clone())),
                [flag, url] if flag == "--url" => (None, Some(url.clone())),
                [flag, v] if flag == "--args" => (Some(v.clone()), None),
                _ => return Err(invalid()),
            };
            command = Command::Plugin {
                command: PluginCommand::Run {
                    command: name.clone(),
                    input: CommandInput {
                        args,
                        url,
                        args_file: None,
                    },
                },
            }
        }
        Command::Chat { input, .. }
        | Command::Session {
            command: SessionCommand::Edit { input, .. },
        }
        | Command::Prompt {
            command: PromptCommand::Inspect { input, .. },
        } => {
            if let Some(p) = input.message_file.take() {
                input.message = Some(read_text(&p)?)
            }
        }
        Command::Plugin {
            command: PluginCommand::Run { input, .. },
        } => {
            if let Some(p) = input.args_file.take() {
                input.args = Some(read_text(&p)?)
            }
        }
        Command::Plugin {
            command: PluginCommand::Install { path, .. },
        } => *path = path.canonicalize()?,
        Command::Persona {
            command:
                PersonaCommand::Create {
                    description,
                    description_file,
                    ..
                },
        } => {
            if let Some(p) = description_file.take() {
                *description = Some(read_text(&p)?)
            }
        }
        Command::Card {
            command: CardCommand::Import { path, .. } | CardCommand::Update { patch: path, .. },
        }
        | Command::Config {
            command: ConfigCommand::Preset { path },
        }
        | Command::Worldbook {
            command: WorldbookCommand::Import { path },
        } => upload = Some(STANDARD.encode(read_bytes(path, rustytavern::card::MAX_INPUT_BYTES)?)),
        Command::Card {
            command:
                CardCommand::Export {
                    output: path,
                    patch,
                    ..
                },
        } => {
            if let Some(p) = patch.take() {
                upload = Some(STANDARD.encode(read_bytes(&p, 8 * 1024 * 1024)?))
            }
            output = Some(path.clone());
        }
        Command::Persona {
            command: PersonaCommand::Export { output: path, .. },
        } => {
            output = Some(path.clone());
            record["schema_version"] = json!(1);
        }
        Command::Worldbook {
            command:
                WorldbookCommand::Export {
                    output: path,
                    worldbook,
                },
        } => {
            output = Some(path.clone());
            record["exported"] = json!(worldbook);
        }
        Command::Card {
            command: CardCommand::Asset { output: path, .. },
        }
        | Command::Session {
            command: SessionCommand::Export { output: path, .. },
        } => output = Some(path.clone()),
        _ => {}
    }
    let reply = client
        .post(
            "commands",
            &Request {
                command,
                upload,
                expected_version: None,
                previous_title: None,
                settings_tag: None,
            },
        )
        .await?;
    if let Some(path) = output {
        let bytes = STANDARD
            .decode(reply["download"].as_str().ok_or_else(invalid)?)
            .map_err(|_| invalid())?;
        std::fs::write(&path, bytes)?;
        if record.get("exported").is_none() {
            record["output"] = json!(path)
        }
        return Ok(record);
    }
    Ok(reply)
}
async fn render(mut handle: GenerationHandle, events: bool) -> Result<()> {
    let interrupt = tokio::signal::ctrl_c();
    tokio::pin!(interrupt);
    let mut cancelling = false;
    let mut rendered = String::new();
    let mut terminal_seen = false;
    loop {
        tokio::select! {
            _ = &mut interrupt, if !cancelling => { cancelling = true; handle.cancel(); }
            event = handle.events.recv() => match event {
                Some(event) => {
                    terminal_seen |= matches!(event.r#type.as_str(), "completed"|"failed"|"cancelled"|"interrupted");
                    if let (Some(call), "tool_approval") = (&event.call_id, event.r#type.as_str()) {
                        handle.approver.approve(call, APPROVE_TOOLS.get().copied().unwrap_or(false));
                    }
                    if events { output(&event)?; }
                    // A repeated truncated reply discards its text. The output starts a new line with the kept draft.
                    else if event.r#type == "draft_reset" {
                        let kept = event.text.unwrap_or_default(); println!(); print!("{kept}"); std::io::stdout().flush()?; rendered = kept;
                    }
                    else if event.r#type == "text_delta" && event.missed_events.is_none() {
                        let text = event.text.unwrap_or_default(); print!("{text}"); std::io::stdout().flush()?; rendered.push_str(&text);
                    }
                }
                None => break,
            }
        }
    }
    let generation = handle.wait().await?;
    if events && !terminal_seen {
        output(
            &json!({"type":match generation.status { GenerationStatus::Completed=>"completed",GenerationStatus::Cancelled=>"cancelled",GenerationStatus::Interrupted=>"interrupted",_=>"failed" },"generation_id":generation.id,"text":generation.draft,"error":generation.error,"missed_events":true}),
        )?;
    }
    if !events {
        if let Some(rest) = generation.draft.strip_prefix(&rendered) {
            print!("{rest}");
        }
        println!();
    }
    match generation.status {
        GenerationStatus::Completed => Ok(()),
        _ => Err(generation.error.unwrap_or_else(|| {
            Error::new("generation_failed", "The generation did not complete.")
        })),
    }
}

fn output(value: &impl Serialize) -> Result<()> {
    println!("{}", serde_json::to_string(value)?);
    Ok(())
}
pub(super) fn read_bytes(path: &PathBuf, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    if path.as_os_str() == "-" {
        std::io::stdin()
            .take((limit + 1) as u64)
            .read_to_end(&mut bytes)?;
    } else {
        std::fs::File::open(path)?
            .take((limit + 1) as u64)
            .read_to_end(&mut bytes)?;
    }
    if bytes.len() > limit {
        return Err(Error::new(
            "invalid_input_size",
            "The input exceeds the byte limit.",
        ));
    }
    Ok(bytes)
}
pub(super) fn read_text(path: &PathBuf) -> Result<String> {
    String::from_utf8(read_bytes(path, 8 * 1024 * 1024)?)
        .map_err(|_| Error::new("invalid_utf8", "The input must contain UTF-8 text."))
}
