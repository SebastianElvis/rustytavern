use clap::{Args, Subcommand};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub command: Command,
    pub upload: Option<String>,
    pub expected_version: Option<i64>,
    pub previous_title: Option<String>,
    pub settings_tag: Option<String>,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Connection {
    pub port: u16,
    pub token: String,
}
pub const DISCOVERY: &str = ".rustytavern-server.json";
#[derive(Subcommand, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Media {
        #[command(subcommand)]
        command: MediaCommand,
    },
    Model {
        #[command(subcommand)]
        command: ModelCommand,
    },
    Worldbook {
        #[command(subcommand)]
        command: WorldbookCommand,
    },
    Card {
        #[command(subcommand)]
        command: CardCommand,
    },
    Persona {
        #[command(subcommand)]
        command: PersonaCommand,
    },
    Session {
        #[command(subcommand)]
        command: SessionCommand,
    },
    Prompt {
        #[command(subcommand)]
        command: PromptCommand,
    },
    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },
    /// The memory holds a summary of the chat and facts about the character and the persona.
    Memory {
        #[command(subcommand)]
        command: MemoryCommand,
    },
    Plugin {
        #[command(subcommand)]
        command: PluginCommand,
    },
    Extension {
        #[command(subcommand)]
        command: ExtensionCommand,
    },
    Preset {
        #[command(subcommand)]
        command: PresetCommand,
    },
    #[command(external_subcommand)]
    #[serde(skip)]
    PluginAlias(Vec<String>),
    /// Open the browser client for this home.
    #[serde(skip)]
    Web,
    /// Stop the daemon for this home.
    #[serde(skip)]
    Stop,
    /// Review a local change that the browser requested.
    #[serde(skip)]
    Authorize { id: String },
    Chat {
        session: String,
        #[command(flatten)]
        input: MessageInput,
        #[arg(long)]
        #[serde(default)]
        events: bool,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
}
#[derive(Subcommand, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum ModelCommand {
    Discover {
        provider: String,
        #[arg(long)]
        endpoint: Option<String>,
        #[arg(long)]
        input: Option<String>,
        #[arg(long)]
        output: Option<String>,
        #[arg(long)]
        parameter: Option<String>,
    },
    Select {
        provider: String,
        model: String,
    },
}
#[derive(Subcommand, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorldbookCommand {
    Import {
        #[serde(skip)]
        path: PathBuf,
    },
    Inspect {
        worldbook: String,
    },
    List,
    Export {
        worldbook: String,
        #[arg(long)]
        #[serde(skip)]
        output: PathBuf,
    },
    Bind {
        session: String,
        #[arg(long = "book")]
        #[serde(default)]
        books: Vec<String>,
        #[arg(long)]
        expected_version: Option<i64>,
    },
}
#[derive(Subcommand, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum CardCommand {
    /// Apply a JSON merge patch. Existing chats keep the previous revision.
    Update {
        character: String,
        #[arg(long)]
        #[serde(skip)]
        patch: PathBuf,
    },
    /// Remove a character from the library. Existing chats keep their cards.
    Remove { character: String },
    Import {
        #[serde(skip)]
        path: PathBuf,
        #[arg(long)]
        #[serde(default)]
        json: bool,
    },
    Inspect {
        character: String,
        #[arg(long)]
        #[serde(default)]
        json: bool,
    },
    Asset {
        character: String,
        #[arg(long)]
        uri: String,
        #[arg(long)]
        #[serde(skip)]
        output: PathBuf,
    },
    List {
        #[arg(long)]
        #[serde(default)]
        json: bool,
    },
    Fetch {
        url: String,
        #[arg(long)]
        source: String,
        #[arg(long)]
        #[serde(default)]
        json: bool,
        /// The command prints the complete card and does not save it.
        #[arg(long)]
        #[serde(default)]
        preview: bool,
    },
    Export {
        character: String,
        #[arg(long)]
        #[serde(skip)]
        output: PathBuf,
        #[arg(long)]
        #[serde(default)]
        normalized: bool,
        #[arg(long)]
        #[serde(skip)]
        patch: Option<PathBuf>,
    },
}
#[derive(Subcommand, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum PersonaCommand {
    Export {
        persona: String,
        #[arg(long)]
        #[serde(skip)]
        output: PathBuf,
    },
    Create {
        #[arg(long)]
        name: String,
        #[arg(long, conflicts_with = "description_file")]
        description: Option<String>,
        #[arg(long)]
        #[serde(skip)]
        description_file: Option<PathBuf>,
        #[arg(long)]
        #[serde(default)]
        json: bool,
    },
    Show {
        persona: String,
        #[arg(long)]
        #[serde(default)]
        json: bool,
    },
    List {
        #[arg(long)]
        #[serde(default)]
        json: bool,
    },
}
#[derive(Subcommand, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum SessionCommand {
    /// The command sets one plugin setting or media default for this session.
    Set {
        session: String,
        key: String,
        /// The value uses TOML syntax.
        value: String,
    },
    /// The command removes one session setting.
    Unset {
        session: String,
        key: String,
    },
    /// The command prints the session settings and the enabled plugins.
    Settings {
        session: String,
    },
    Configure {
        session: String,
        /// The chat keeps its current prompt options.
        #[arg(long)]
        #[serde(default)]
        keep_prompt: bool,
        #[arg(long)]
        provider: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        context_limit: Option<usize>,
        #[arg(long)]
        output_limit: Option<usize>,
        #[arg(long)]
        expected_version: Option<i64>,
    },
    AcceptDraft {
        session: String,
        generation: String,
        #[arg(long)]
        expected_version: Option<i64>,
    },
    New {
        #[arg(long)]
        character: String,
        #[arg(long)]
        persona: String,
        #[arg(long)]
        provider: String,
        #[arg(long)]
        model: Option<String>,
        #[arg(long, default_value_t = 0)]
        #[serde(default)]
        greeting: usize,
        #[arg(long)]
        #[serde(default)]
        accept_reduced: bool,
        #[arg(long)]
        #[serde(default)]
        json: bool,
    },
    Show {
        session: String,
        #[arg(long)]
        #[serde(default)]
        json: bool,
    },
    List {
        #[arg(long)]
        #[serde(default)]
        json: bool,
    },
    Export {
        session: String,
        #[arg(long)]
        #[serde(skip)]
        output: PathBuf,
        #[arg(long)]
        #[serde(default)]
        include_traces: bool,
    },
    Regenerate {
        session: String,
        #[arg(long)]
        #[serde(default)]
        events: bool,
    },
    Retry {
        session: String,
        #[arg(long)]
        #[serde(default)]
        events: bool,
    },
    Branch {
        session: String,
        #[arg(long)]
        at: String,
    },
    Edit {
        session: String,
        #[arg(long)]
        at: String,
        #[command(flatten)]
        input: MessageInput,
    },
    /// The command extends the last reply. The original reply stays as an alternative.
    Continue {
        session: String,
        #[arg(long)]
        #[serde(default)]
        events: bool,
    },
    /// The command writes the next user message for the user. The chat stores no message.
    Impersonate {
        session: String,
        #[arg(long)]
        #[serde(default)]
        events: bool,
    },
    /// The command copies the branch that ends at a message into a new chat.
    Fork {
        session: String,
        #[arg(long)]
        at: String,
    },
    /// The command sets the chat name. An empty name removes it.
    Rename {
        session: String,
        title: String,
    },
    /// The command deletes the chat and its history.
    Delete {
        session: String,
    },
    /// The command omits a message from the prompt. The chat still shows it.
    Hide {
        session: String,
        #[arg(long)]
        at: String,
        /// The flag includes the message in the prompt again.
        #[arg(long)]
        #[serde(default)]
        show: bool,
    },
    Rebind {
        session: String,
        #[arg(long)]
        character: Option<String>,
        #[arg(long)]
        persona: Option<String>,
        #[arg(long)]
        #[serde(default)]
        accept_reduced: bool,
    },
    Recover {
        session: String,
    },
}
#[derive(Subcommand, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum MemoryCommand {
    /// The command changes only the memory settings of this chat.
    Configure {
        session: String,
        #[arg(long)]
        interval: Option<usize>,
        /// The JSON object contains the memory settings to change.
        #[arg(long, default_value = "{}")]
        settings: String,
    },
    /// The command restores the previous memory on this branch.
    Restore {
        session: String,
        #[arg(long)]
        revision: Option<i64>,
    },
    /// The command indexes visible messages with the selected embedding model.
    Index {
        session: String,
    },
    /// The command removes the stored embeddings for this chat.
    Purge {
        session: String,
    },
    Show {
        session: String,
    },
    /// The command asks the chat model for a new summary and new facts.
    Update {
        session: String,
        /// The flag updates the memory only after the memory interval of new messages.
        #[arg(long)]
        #[serde(default)]
        if_due: bool,
    },
    /// The command replaces the summary or the facts. The facts have one fact on each line.
    Edit {
        session: String,
        #[arg(long)]
        summary: Option<String>,
        #[arg(long)]
        facts: Option<String>,
        #[arg(long)]
        revision: Option<i64>,
    },
}
#[derive(Subcommand, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum PromptCommand {
    Replay {
        generation: String,
    },
    Inspect {
        session: String,
        #[command(flatten)]
        input: MessageInput,
        #[arg(long)]
        #[serde(default)]
        json: bool,
        #[arg(long)]
        #[serde(default)]
        request: bool,
    },
}
#[derive(Subcommand, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
#[allow(clippy::large_enum_variant)]
pub enum ConfigCommand {
    Show,
    Capabilities,
    Provider {
        #[arg(long)]
        name: String,
        #[arg(long, value_parser=["openrouter","openai","anthropic","gemini","openuncensored","custom"])]
        kind: String,
        #[arg(long, default_value = "")]
        #[serde(default)]
        model: String,
        /// Test the connection and list models without saving the profile.
        #[arg(long)]
        #[serde(default)]
        test: bool,
        #[arg(long)]
        endpoint: Option<String>,
        /// The command stores the key in config.toml.
        #[arg(long)]
        api_key: Option<String>,
        #[arg(long, default_value_t = 131072)]
        context_limit: usize,
        #[arg(long, default_value_t = 8192)]
        output_limit: usize,
        #[arg(long, default_value = "{}")]
        parameters: String,
        #[arg(long)]
        routing: Option<String>,
        #[arg(long)]
        #[serde(default)]
        merge_system_messages: bool,
    },
    /// The command reads a SillyTavern chat completion preset into the `[prompt]` table.
    /// Tavo and RisuAI read the same format.
    Preset {
        #[serde(skip)]
        path: PathBuf,
    },
}
/// The command lists appearance settings for embedded applications.
#[derive(Subcommand, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum ExtensionCommand {
    List,
}
/// A plugin changes agent behavior or adds content to the agent context.
#[derive(Subcommand, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum PluginCommand {
    Install {
        path: PathBuf,
        #[arg(long)]
        #[serde(default)]
        grant: Vec<String>,
        #[arg(long)]
        #[serde(default)]
        trust_processes: bool,
    },
    List {
        #[arg(long)]
        #[serde(default)]
        json: bool,
    },
    Inspect {
        plugin: String,
        #[arg(long)]
        #[serde(default)]
        json: bool,
    },
    Enable {
        plugin: String,
    },
    Disable {
        plugin: String,
    },
    Uninstall {
        plugin: String,
    },
    Run {
        command: String,
        #[command(flatten)]
        input: CommandInput,
    },
    Bind {
        service: String,
        plugin: String,
    },
}
#[derive(Subcommand, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum PresetCommand {
    Inspect {
        #[arg(default_value = "tavern")]
        preset: String,
        #[arg(long)]
        #[serde(default)]
        resolved: bool,
        #[arg(long)]
        #[serde(default)]
        json: bool,
    },
}
#[derive(Args, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandInput {
    #[arg(long, conflicts_with = "args_file")]
    pub args: Option<String>,
    #[arg(long)]
    #[serde(skip)]
    pub args_file: Option<PathBuf>,
    #[arg(long)]
    pub url: Option<String>,
}

#[derive(Args, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MessageInput {
    #[arg(long, conflicts_with = "message_file")]
    pub message: Option<String>,
    #[arg(long)]
    #[serde(skip)]
    pub message_file: Option<PathBuf>,
}

#[derive(Args, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MediaGenerate {
    pub session: String,
    #[arg(value_parser=["image","video"])]
    pub kind: String,
    #[arg(long)]
    pub message: Option<String>,
    #[arg(long)]
    pub prompt: Option<String>,
    #[arg(long)]
    pub negative: Option<String>,
    #[arg(long)]
    pub style: Option<String>,
    #[arg(long)]
    pub profile: Option<String>,
    #[arg(long)]
    pub seed: Option<u64>,
    /// The source is an image job ID, portrait, or a card asset URI.
    #[arg(long)]
    pub source: Option<String>,
    /// The request excludes the chat history, memory and character defaults.
    #[arg(long)]
    #[serde(default)]
    pub no_context: bool,
    /// The chat model converts the scene to an image or video prompt.
    #[arg(long)]
    #[serde(default)]
    pub describe: bool,
    /// The media model uses the reviewed prompt without a second chat request.
    #[arg(long)]
    pub reviewed_prompt: Option<String>,
    /// The provider uses this model for one request.
    #[arg(long, alias = "reference-model")]
    #[serde(alias = "reference_model")]
    pub model: Option<String>,
    #[arg(long)]
    #[serde(default)]
    pub preview: bool,
}

#[derive(Subcommand, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum MediaCommand {
    /// The command adds OpenRouter profiles to an empty media configuration.
    Setup {
        provider: String,
        #[arg(long, value_parser=["image","video"])]
        only: Option<String>,
    },
    Models {
        profile: String,
    },
    Generate(Box<MediaGenerate>),
    /// The new job reuses the prompt and reference from a previous job.
    Regenerate {
        id: String,
    },
    Character {
        character: String,
        #[arg(long)]
        appearance: Option<String>,
        #[arg(long)]
        negative: Option<String>,
        #[arg(long)]
        style: Option<String>,
        #[arg(long)]
        reference: Option<String>,
    },
    List {
        session: String,
    },
    Status {
        id: String,
    },
    Cancel {
        id: String,
    },
    Share {
        id: String,
        #[arg(long)]
        #[serde(default)]
        off: bool,
    },
    Import {
        session: String,
        #[serde(skip)]
        path: PathBuf,
        #[arg(long)]
        message: Option<String>,
    },
    Export {
        id: String,
        #[arg(long)]
        #[serde(skip)]
        output: PathBuf,
    },
}

pub fn spec() -> serde_json::Value {
    use serde_json::json;
    let mut schema = serde_json::to_value(schemars::schema_for!(Request)).unwrap();
    let mut defs = schema.as_object_mut().unwrap().remove("$defs").unwrap();
    defs["Request"] = schema;
    let mut doc = json!({"openapi":"3.1.0","info":{"title":"RustyTavern","version":"1"},"paths":{},"components":{"schemas":defs}});
    for (path, method) in [
        ("commands", "post"),
        ("bootstrap", "get"),
        ("settings", "post"),
        ("tools", "post"),
        ("sessions/{id}", "get"),
        ("portraits/{id}", "get"),
        ("media/{id}", "get"),
        ("media/{id}/events", "get"),
        ("generations/{id}", "get"),
        ("generations/{id}/events", "get"),
        ("generations/{id}/cancel", "post"),
        ("generations/{id}/approvals", "post"),
    ] {
        let op = &mut doc["paths"][format!("/api/v1/{path}")][method];
        *op = json!({"responses":{"200":{"description":"The operation succeeded."}}});
        if path.contains("{id}") {
            op["parameters"] =
                json!([{"name":"id","in":"path","required":true,"schema":{"type":"string"}}]);
        }
        if path == "commands" {
            op["requestBody"] = json!({"required":true,"content":{"application/json":{"schema":{"$ref":"#/components/schemas/Request"}}}});
        }
    }
    serde_json::from_str(&doc.to_string().replace("#/$defs/", "#/components/schemas/")).unwrap()
}
