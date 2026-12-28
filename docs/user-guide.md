# User guide

## Local daemon

Run `rtcli` or `rtcli web` to open the web app. See [First chat](web.md#first-chat).
The CLI starts `rustytavernd` when necessary. Both clients share one home.
Run `rtcli stop` to stop the daemon. Use `--home DIR` for each command that uses another home.
The [daemon guide](web.md) explains setup, browser access, upgrades and local approval.
The [feature map](compatibility.md#client-features) lists the browser controls for CLI operations.
The examples use the compatibility alias `rustytavern` for `rustytavern-cli`.

## Images and videos

Chat works without image or video models. You can omit the entire `[media]` section.
For one output type, use `rtcli media setup openrouter --only image` or `rtcli media setup openrouter --only video`.
Use [Models](web.md#model-settings) to add a profile or change the default model.
The app lists models for OpenRouter, OpenUncensored, OpenAI and Gemini before you save a profile.
Use **Chat settings** to select an image or video profile for one chat.

For both output types, run `rtcli media setup openrouter` once if your home has an `openrouter` provider and no media settings.
The command reuses the key from `config.toml`. It adds an image profile and a three-second video profile.
Install FFmpeg for video. The daemon uses `ffprobe` to check video files.

- Select **Image**. Enter a change in **Scene description** or leave the field empty.
- Select **Generate prompt**. The scene description box grows to fit the text. You can edit each line. **Edit scene** restores your original request.
- The **Scene** and **Style** lines describe the setting, light and art style. The **Framing** line gives the viewpoint and camera angle.
- The **Character** and **User** lines describe each person’s action, position and pose. The model uses **Off camera** for an absent person.
- The **Reference** line tells the image model which features to keep. The chat model receives no reference image.
- Select **Generate image**. The image model receives the edited description and the selected reference. If you skip **Generate prompt**, the app requests a description first.
- The chat provider can charge for each description. Clear **Include chat context** to send your own prompt without a chat request.
- For an earlier scene, open the message menu. Select **Illustrate this message**.
- Select **Video**. Use **Generate prompt** to fill **Motion and camera** from the chat. Edit the motion and select **Generate video**.
- Both forms accept a character portrait or a previous image when the model supports a reference. Select **Upload** to preview a local file. The app adds the file to the chat when you select **Generate image** or **Generate video**.
- OpenUncensored video requires an image for the first frame. Select a scene image to start with that scene.
- Select **Regenerate** to edit the saved prompt, model and reference. You can also change **Avoid** and **Seed** in **Generation options**.
- The app suggests a new seed if the previous job had one. Select **Generate image** or **Generate video** to add another result to the same message.
- The app leaves **Include chat context** off for this request. This keeps the saved prompt intact.
- The message shows the elapsed time. The bar shows the percentage when the provider supplies one. Otherwise, the bar shows activity. Select **Cancel** to stop local work.
- The provider can charge for each generation. Cancellation stops local work. The provider can still finish and charge for a job.

The user request takes priority. The latest visible message sets the scene.
The prompt uses up to five earlier messages, the scenario, character and persona descriptions, the current branch summary and saved facts.
The host omits hidden messages. The host reads only the selected branch through the target message.
The character and persona share facts across sessions. Those facts can contain details from other branches.
The image prompt captures one moment. The video prompt describes how each person moves and responds.
The chat model turns dialogue into visible actions and expressions. The prompt asks for a single illustration without lettering.
The browser selects the character portrait when the card and model support it. The app removes card metadata from the portrait.
**Model** starts with the model from the active profile. You can select another model for one request.
For [OpenUncensored](https://openuncensored.com/docs), select an editing model to use a reference image. The provider can charge for a reference.
The app checks the length of the final prompt. It ignores Markdown code fences around a description.
OpenUncensored allows 1500 characters for images and 4000 for videos. Each limit includes the negative prompt.
Select **No reference** if the model allows an optional reference.

```sh
rtcli media models image
rtcli media generate SESSION image --prompt "Show the red lantern" --preview
rtcli media generate SESSION image --prompt "Show the red lantern"
rtcli media list SESSION
rtcli media status JOB
rtcli media export JOB --output scene.png
rtcli media import SESSION reference.png
rtcli media generate SESSION video --source IMAGE_JOB --prompt "The flame flickers"
rtcli media regenerate JOB
rtcli media cancel JOB
rtcli media share JOB
rtcli media share JOB --off
```

The command returns a job ID. The daemon continues after the client closes.
Use `--message ID` for an earlier scene. Use `--source portrait` for the card portrait.
Use `--source IMAGE_JOB` for an image from this session. The command also accepts an embedded card asset URI.
Use `--no-context` with `--prompt` to omit chat history, memory and character defaults.
Use `--profile`, `--model`, `--style`, `--negative` or `--seed` for one request. Use `--style ""` to skip the default style.

The CLI uses local data for a regular preview. Without a rewrite, the media provider receives the scene.
Use `--describe --preview` to request an image or video prompt from the chat model. This request creates no image job.
Use `--describe --reviewed-prompt "A red lantern"` to use your edits without another chat request.
Use `--model qwen-image-3-edit --source portrait` for one OpenUncensored edit.
The job records the final prompt.

The chat model receives no media by default. Sharing sends the file with each new chat message on a branch that shows the attachment.
The limit is four files and 32 MiB in total. The Rig catalog must list the input type.
A session export contains job metadata and prompts. Use `media export` for the file.
Back up the `media` folder with the database.

### Media settings

The following example replaces the media tables in `config.toml`.

```toml
[media]
default_image_profile = "art"
default_video_profile = "clip"
default_style = "ink"
tools = false
auto_illustrate = false
max_image_bytes = 33554432
max_video_bytes = 268435456
max_duration_seconds = 60

[media.providers.router]
kind = "openrouter"
provider_ref = "openrouter"

[media.profiles.art]
modality = "image"
provider = "router"
model = "black-forest-labs/flux.2-klein-4b"
timeout_seconds = 180

[media.profiles.clip]
modality = "video"
provider = "router"
model = "x-ai/grok-imagine-video-1.5-lite"
resolution = "480p"
duration_seconds = 3
generate_audio = false
timeout_seconds = 600

[media.styles.ink]
positive_prefix = "Ink drawing"
positive_suffix = "Fine lines"
negative_prompt = "watermark"

[media.prompt_craft]
enabled = false
image_template = "Describe the latest scene as a single still."
video_template = "Describe one action and the camera motion."
```

Set `prompt_craft.enabled` to `true` to rewrite other media prompts before generation.
The app skips this rewrite for reviewed prompts and requests without chat context.
The rewrite uses the session model unless you set `provider` and `model` in that table.
Set `media.tools` to `true` to offer `generate_image` and `generate_video`.
Adopt the new settings in existing sessions. Each tool call needs approval.
The CLI declines calls unless you supply `--approve-tools`. That flag approves all tools.
Set `auto_illustrate` to `true` to request an image after each successful reply.
Automatic jobs need no further approval.

```sh
rtcli session set SESSION media.default_image_profile '"art"'
rtcli session set SESSION media.default_style '"ink"'
rtcli session set SESSION media.auto_illustrate false
rtcli media character CHARACTER --appearance "Green eyes" --negative "hat" --style ink --reference portrait
```

The character command replaces the visual defaults. It leaves the original card intact.
The session can also override `media.default_video_profile`.

| Provider kind | Output |
| --- | --- |
| `openrouter` | The host checks the image or video catalog before generation. |
| `openuncensored` | The host supports images and image edits. Each video needs a reference image. |
| `openai`, `gemini` | The host supports images and video jobs. |
| `xai`, `venice`, `minimax`, `novelai`, `a1111` | The host supports images. |
| `fal` | The queue accepts model paths such as `fal-ai/flux/dev`. Model parameters can differ. |
| `comfyui` | The workflow selects the model and output type. |

Use `provider_ref` for a chat provider of the same kind.
The `openuncensored` media provider can reference a `custom` connection at `https://api.openuncensored.com/v1`.
For a separate provider, put `api_key` in its media provider table.
Use HTTPS for remote endpoints. Local endpoints require `allow_loopback = true`.

```toml
[media.providers.local]
kind = "comfyui"
endpoint = "http://127.0.0.1:8188"
allow_loopback = true

[media.profiles.local_art]
modality = "image"
provider = "local"
workflow = "draw"
width = 1024
height = 1024

[media.workflows.draw]
path = "workflows/draw.api.json"
output_node = "9"
```

Save the ComfyUI API workflow under the home directory.
Use a complete input value such as `"{{prompt}}"` in the JSON.
The host replaces values for `prompt`, `negative_prompt`, `width`, `height`, `seed`, `steps`, `cfg`, `frames`, `fps` and `input_image`.
The workflow must use `prompt`. The `input_image` value requires a reference image.

## CLI reference

The `rustytavern-cli` binary opens the web app when you omit the command.
Run `rtcli --help` to list commands. Script commands work without a browser or a web build.
The global `--home PATH` option selects the home directory. The default is `RUSTYTAVERN_HOME`, then `~/.rustytavern`.
The home directory holds two files: `config.toml` for every setting and `rustytavern.db` for cards, personas, sessions, and plugin state.
The application writes `config.toml` with owner-only permissions. A save keeps your comments and key order. An unknown setting is an error.

### Configuration file

```toml
default_provider = "openrouter"      # the provider for new chats

[providers.openrouter]
kind = "openrouter"
model = "openai/gpt-4.1-mini"
api_key = "sk-or-..."
context_limit = 131072                # the model limit
output_limit = 8192
parameters = { temperature = 0.8 }

[prompt]                              # optional: the prompt options for new chats
context_limit = 131072
output_limit = 8192
lore_budget = 32768
example_budget = 8192
history_limit = 0                     # 0 keeps every message that fits the context limit
memory_interval = 20                  # The message trigger counts visible messages.
main_instruction = "You act as {{char}}."
post_history_instruction = "..."      # the text after the chat; other apps call it the jailbreak
post_history_role = "user"            # optional: system (default) or user
note = "..."                          # the author's note
note_depth = 4                        # optional: the chat messages after the note; no value puts it after the persona
note_role = "system"                  # optional: system, user, or assistant
prefill = "..."                       # optional: the start of each reply

[[prompt.blocks]]                     # optional: custom blocks in this order
name = "Style"
text = "{{char}} writes short replies."
role = "system"                       # system (default), user, or assistant
position = "depth"                    # before_character, after_character, before_history (default), after_history, or depth
depth = 2                             # the chat messages after the block; only the depth position uses it
enabled = true

[plugins]
enabled = ["lighthouse-notes"]       # installed plugins only

[plugins.agent]
max_steps = 32                       # the limit of tool rounds for one reply
confirm_tools = ["web_fetch"]        # the tools that wait for approval; "*" selects every tool
retry_truncated = 1                  # the repeats of a truncated reply; 0 disables them
max_tokens = 0                       # the token budget of one reply; 0 disables it

[plugins.skills]
paths = ["/Users/me/.rustytavern/skills"]

[plugins.mcp.servers.github]
command = "npx"
args = ["-y", "@modelcontextprotocol/server-github"]
env = { GITHUB_TOKEN = "ghp_..." }

[plugins.lighthouse-notes]           # an installed plugin
path = "/path/to/lighthouse-notes"
grants = ["prompt.contribute:before_character", "prompt.contribute:after_character"]
```

| Key | Meaning |
| --- | --- |
| `default_provider` | The provider profile for new chats. |
| `providers.NAME` | One provider profile. `api_key` stores the key in this file. The limits are the model limits. |
| `prompt` | The prompt options for new chats. A chat uses the lower limit of `prompt` and its provider. `session configure SESSION_ID` applies the table to a chat. `memory_interval` sets the memory updates. |
| `plugins.enabled` | The enabled installed plugin IDs. The essential plugins are always on. |
| `plugins.NAME` | The configuration of one plugin. A table with `path` is an installed plugin. |
| `extensions.NAME` | The library preserves appearance settings for embedded applications. |

The `config show` command prints the configuration and hides API keys and MCP environment values.

### Memory commands

Open **Chat settings → Memory** to see the summary, facts and coverage of the active branch.
Use **Memory settings** to change this chat. Use **App settings → Prompt and memory → Memory settings** for new chats.
The browser checks the triggers after each completed reply. A summary update makes a separate request to the chat model.
Scripts can call `memory update SESSION_ID --if-due`.

Each chat keeps its own facts. An old chat with a saved summary record starts with its previous facts.
**Copy earlier shared facts** adds the old list to the editor. **Save memory** saves a private copy.
**Restore previous** restores the earlier summary and facts for the visible branch.
Each update reads the previous summary, its facts and only the messages after that checkpoint.
New messages can arrive during an update. The next update includes those messages.
An automatic update returns `superseded: true` if a branch change or a newer memory edit makes the result obsolete.
An edit, a retry or a hidden message can invalidate a checkpoint.
The app then uses the last matching summary and its facts together.
The app keeps the visible messages in the prompt while they fit the context and history limits.
The transcript retains the original messages. A new fork starts with the copied transcript and its own empty memory.

```sh
rustytavern memory show SESSION_ID
rustytavern memory update SESSION_ID            # update now
rustytavern memory update SESSION_ID --if-due
rustytavern memory restore SESSION_ID
rustytavern memory configure SESSION_ID --interval 12 --settings '{"word_interval":800,"target_words":250}'
rustytavern memory configure SESSION_ID --settings '{"vectors":true,"matches":3}'
rustytavern memory edit SESSION_ID --summary TEXT --facts $'Fact one.\nFact two.'
```

The `memory update` command uses the model and the provider settings of the session. The result holds `updated`, `memory`, and `pending`.
An empty `--summary` removes the summary. The `--facts` value has one fact on each line.

#### Summary settings

The following example sets the defaults in `config.toml`. The app saves the same values from the memory editor.

```toml
[prompt]
memory_interval = 20

[prompt.memory]
schema_version = 2
enabled = true
paused = false
facts = true
word_interval = 0
token_interval = 0
keep_recent_tokens = 2048
target_words = 400
response_tokens = 0
max_messages = 0
prompt = "Summarize the story of {{user}} and {{char}} in {{words}} words."
template = "Earlier events — {{summary}}"
position = "before_history"
role = "system"
depth = 2
```

- The first message, word or token interval that the chat reaches triggers an update. Zero disables that trigger.
- A legacy prompt without a memory table still disables memory when `memory_interval` equals zero.
- `paused` stops automatic summaries. You can still use **Summarize now** when new messages exist.
- `enabled = false` excludes summaries and facts from chat and scene prompts. The app keeps the saved data.
- `facts = false` excludes facts from prompts and updates. The model can supply up to 40 facts per update.
- `response_tokens = 0` uses the chat output limit. `max_messages = 0` allows as many messages as the request limits permit.
- Rig estimates the recent token count. The prompt keeps the latest message and all messages after the summary.
- The placement options are `before_main`, `after_main`, `before_history` and `depth`. Depth zero follows the latest message.
- The summary and facts use the selected role. The roles are `system`, `user` and `assistant`.

#### Chat retrieval

Enable **Recall relevant messages** to search the visible branch. Retrieval works independently of summaries.
The default search compares local TF-IDF vectors. It includes the current input in the query.
The optional **Embedding model** sends visible chat text to the chat provider. The provider can charge for indexing.
This option requires the OpenAI embeddings interface on an OpenAI, OpenRouter or custom connection.
Use **Index chat** to index earlier messages. The browser indexes new text after a reply.
The semantic query uses recent messages from the index. It excludes the unsent input.
Inspection and replay never call the embedding model.

- `query_messages` selects recent messages. `retain` protects recent messages from retrieval.
- `matches` limits the number of results. `threshold` sets the minimum cosine similarity from 0 to 1.
- `chunk_size` sets the number of characters in each chunk. The app takes the best chunk per message.
- `vector_position` and `vector_depth` control placement. The `vector_template` field must contain `{{messages}}` once.
- `memory index SESSION_ID` fills the local embedding cache. `memory purge SESSION_ID` clears the cache.
- Disable retrieval before you clear the cache to prevent automatic indexing after the next reply.

### Session settings

A session can change the `plugins` settings of `config.toml` for itself. The database stores these settings.
The key is a dotted `plugins` path. The value uses TOML syntax. An object value merges by key. Any other value replaces the old value.

```sh
rustytavern session set SESSION_ID plugins.enabled '["lighthouse-notes"]'
rustytavern session set SESSION_ID plugins.agent.max_steps 4
rustytavern session settings SESSION_ID
rustytavern session unset SESSION_ID plugins.enabled
```

The `session set` and `session unset` commands also adopt the new plugin composition for that session. The session keeps its provider settings.
The `session settings` command prints the session settings and the enabled plugins. Other sessions keep `config.toml`.
A session export does not include the session settings.

The CLI prints metadata as JSON. The `--json` flag makes this intent explicit on inspection commands.
The CLI prints structured errors to stderr. The chat command prints reply text unless the caller selects `--events`.
A message accepts `--message TEXT` or `--message-file PATH`. A message-file value of `-` reads stdin.

### Character archives

The `card import PATH` command accepts legacy, CCv2 and CCv3 cards. It reads JSON, PNG, JPEG and CHARX files.
The app refreshes diagnostics on existing cards. You can keep the same card ID.
Use **Characters → Edit character** to edit greetings, tags, creator details and the character note.
Choose a note role and depth. Depth zero places the note after the current message.
The nickname supplies `{{char}}` in prompts and greetings.
The `card export CHARACTER_ID --output PATH` command returns original bytes.
The `--normalized` option exports card JSON. The `--patch PATH` option applies a JSON merge patch and retains the input container format.
The `card asset CHARACTER_ID --uri URI --output PATH` command writes one embedded asset.
Use an exact `embeded://` URI for CHARX files. Use `__asset:` and the exact asset path for PNG files.
The command validates the asset before it creates the output file.

Use `card update CHARACTER_ID --patch PATH` to apply a JSON merge patch to the card document.
For example, `{"data":{"name":"Mira"}}` changes the name.
The command returns the new card ID. Existing chats keep their previous revision.
Use `card remove CHARACTER_ID` to remove a card from the library.
The store deletes the card if no chat or generation uses it. A new import restores a hidden card.

### Provider profiles

Add `--test` to `config provider` to check the connection and list model IDs without saving changes.
The test needs no model ID. It sends no chat message.
Use `--kind openuncensored` for the [OpenUncensored API](https://openuncensored.com/docs).
The profile uses the custom Chat Completions protocol at `https://api.openuncensored.com/v1`.
The catalog checks the key through `/credits` and requests available models.
The loader also recognizes the bare API host in older OpenAI and custom profiles.

The `config provider` command writes one named profile. The `--api-key KEY` option stores the key in `config.toml`.
Omit `--model` to save a connection without selecting a model. The command keeps an existing model selection.
The profile stores the provider kind, endpoint, API key, context limit and output limit.
The CLI reads the selected chat model from the profile for compatibility. A custom provider requires an explicit endpoint: the API root or the full `/chat/completions` URL. Rig adds `/chat/completions` to an API root. An endpoint must not have a query string.
A custom provider without a key sends no `Authorization` header.
A custom provider can omit credentials for a local model. The native provider kinds are `openrouter`, `openai`, `anthropic`, `gemini`, and `custom`.
The adapters use Chat Completions, Responses, Messages, or native Gemini SSE as appropriate. The `config capabilities` command prints the supported adapter subset for each kind.
The `config provider --parameters JSON` option supplies validated settings: `temperature`, `top_p`, `stop`, `reasoning`, and `cache`. The `--routing JSON` option supplies explicit OpenRouter provider preferences.
The `reasoning` value is `off`, an effort (`minimal`, `low`, `medium`, `high`, `xhigh`, or `max`), or a token budget. The `cache` value is `none`, `short`, or `long`. Rig maps each setting to the protocol.
The [provider contracts](compatibility.md#provider-contracts) define these settings and their model restrictions. Provider profile updates affect a session only after `session configure` adopts them.

Rig checks each parameter against the protocol and its model catalog when the profile is saved. The adapter rejects a refused parameter with `unsupported_provider_parameter`. The adapter does not switch a model or vendor automatically.
The adapter retries a truncated reply only when `retry_truncated` is above zero. Each repeat doubles the output cap and replaces the partial text. The runtime records a failed generation when a stream closes without terminal success.

### Generation events

The `--events` option prints NDJSON. Each event contains `type` and `generation_id`.

| Type | Meaning |
| --- | --- |
| `prepared` | The store contains the submitted input and prepared generation. |
| `text_delta` | The store contains the acknowledged draft text. |
| `usage` | The adapter reports provider accounting data. |
| `completed` | The store contains the committed assistant node. |
| `failed` | The generation ends with a typed error. |
| `cancelled` | The caller cancels generation. |
| `interrupted` | Recovery identifies an expired unfinished writer. |

A text event contains `text`. A usage event contains `usage`.
A terminal event can contain the full draft in `text`. A failed event contains `error.code` and `error.message`.
The optional `missed_events` field signals an observer gap. The caller should use the durable final record after a gap.
Press Ctrl+C to cancel a generation. The CLI waits for the daemon to save the result. The runtime saves usage before it emits a usage event.
Failure, cancellation, and recovery retain saved usage.

### Chat management

```sh
rustytavern session continue SESSION_ID [--events]
rustytavern session impersonate SESSION_ID [--events]
rustytavern session fork SESSION_ID --at MESSAGE_ID
rustytavern session rename SESSION_ID "Harbor night"
rustytavern session hide SESSION_ID --at MESSAGE_ID [--show]
rustytavern session delete SESSION_ID
```

The `continue` command requires a reply at the session head. The store adds the longer reply as a sibling of the original reply and selects it as the head.
The `impersonate` command prints the text of the next user message. The store adds no message. The generation record keeps the text as its draft.
Both commands store a generation with `mode` set to `continue` or `impersonate`. A reply generation omits the field.
The `fork` command copies the branch that ends at the message into a new session with the same configuration. The copies have no generation links.
The `rename` command sets the session `title`. An empty title removes it. A rename does not change the session version.
The `hide` command adds the message ID to the session `hidden` list. The prompt omits hidden messages. The `--show` flag removes the ID.
The `delete` command removes the session, its messages, and its generations. The store rejects a deletion or a hide while a generation owns the session.

### Prompt inspection

The `prompt inspect SESSION_ID --message TEXT --json` command compiles the selected provider request. The command resolves the session provider profile without reading its credential value.
The command uses the same final request-body budget as generation. The plan includes `serialized_input_units` with the conservative request byte count.
The plan records `serialized_request_budget` omissions when wire overhead removes context. The command makes no model request.
The `--request` option returns the complete compiled request. The result contains `plan`, `prepared`, and `phase_trace`.
The `prepared.body` field contains the exact JSON body for dispatch. The result includes the endpoint, protocol, credential reference, and transformation trace.
The result excludes authentication headers and credential values. The default output contains the prompt plan only.
The command returns `enrichment_required` when an active hook needs external input. The `prompt replay GENERATION_ID` command uses the generation's saved enrichment and state revisions.
Replay runs pure compilation and compares the result with the saved request. Replay makes no enrichment or model request.

### Exit codes

| Code | Meaning |
| --- | --- |
| `0` | The operation completes. |
| `1` | A provider, source, transport, or I/O operation fails. |
| `2` | Input, configuration, or an unsupported format blocks the operation. |
| `3` | Compatibility or context constraints block generation. |
| `4` | A session conflict, missing record, or storage invariant blocks the operation. |
| `130` | The caller cancels generation. |

### Plugins and extensions

A plugin changes agent behavior or adds content to the agent context.
Embedded applications can use extensions for appearance settings.

The standard agent includes the essential plugins: the agent loop, `web_fetch`, skills, MCP tools, and the card sources.
The provider runs its native web search: `openrouter:web_search` on OpenRouter, `web_search` on OpenAI and Anthropic, and Google Search on Gemini. A custom endpoint has no web search.
A web search can add a cost at the provider.
The essential plugins are always on. The agent loop is the only conversation mode.
The `plugins.enabled` list in `config.toml` selects the installed plugins.
The [plugins module](../crates/tavern/README.md) lists each plugin ID, grant, and file location.

| Setting | Purpose |
| --- | --- |
| `plugins.skills.paths` | Each directory holds `NAME/SKILL.md` skills. The default is `HOME/skills`. |
| `plugins.mcp.servers.NAME` | One MCP server with `command`, `args`, and `env`, or one `url`. |

The `chat --events` command prints a `tool_call` and a `tool_result` event for each tool call. The web app shows each tool call under **Activity**.
A tool in `confirm_tools` waits for approval. The runtime emits a `tool_approval` event with the call name, its arguments, and a `call_id`.
The web app asks for a decision on each call.
The `chat` command declines the call unless the global `--approve-tools` option is present. The model receives a declined call as a skipped result. The runtime pauses the deadline from the first approval request to the last decision.
A call to an unknown tool, or a call with invalid arguments, returns its reason to the model as a skipped result. The model can then call the tool again or reply.
A repeated truncated reply emits a `draft_reset` event. Its `text` holds the kept draft. The `chat` command starts a new line with the kept draft.
The larger output cap applies only to the repeated turn and stays within the output limit of the model in the Rig catalog. A repeated turn does not count as a tool step.
The `usage` of a reply is the sum of its model calls. The token budget uses the total, or the input and output tokens when a provider reports no total.
The `max_tokens` budget stops the reply with `token_budget` before the next model call.

The `plugin install PATH` command checks a plugin directory with a `plugin.json` file, activates it, and records it in `config.toml`.
Each `--grant CAPABILITY` option approves one requested host capability. The `--trust-processes` option permits a plugin executable.
The `plugin enable ID` and `plugin disable ID` commands edit the `plugins.enabled` list.
The `plugin list` command lists essential and installed plugins. The `plugin inspect ID` command shows one plugin. Neither command starts external processes.
The `plugin uninstall ID` command removes the plugin table and keeps the plugin state.
The `plugin bind SERVICE PLUGIN_ID` command saves an explicit service binding. The `preset inspect tavern --resolved` command resolves the enabled composition.
The resolved inspection can start enabled trusted processes.

The `plugin run NAME --args JSON` command calls an enabled plugin command.
The command also accepts `--args-file PATH` or `--url URL`. The root alias form accepts `NAME --url URL` or `NAME --args JSON`.
The `card fetch URL --source NAME` command imports through a source plugin. Source imports retain provenance in the stored card record.
The `--preview` option prints the complete card and does not save it.
Ctrl+C cancels a source or plugin operation.
The [installed plugin guide](developer.md#installed-plugins) includes the manifest and implementation instructions. The [example index](../crates/tavern/examples/README.md) links executable examples.

The `extension list` command prints the [extensions](developer.md#extensions) in `config.toml`.
The web app ignores these settings. Use **App settings → Appearance** to change text size and message spacing.
The command help lists current commands and flags.

### Session and persona exports

The [native export interface](#native-records-and-exports) defines session and persona exports. The `session show SESSION_ID` command includes generation summaries and retained drafts.

## Session configuration revisions

A session uses saved configuration revisions. The host requires an explicit revision before generation or prompt inspection.
The host does not substitute current plugins when a saved composition differs.

### CLI interface

The `session new` command saves revision `1` with the initial session. The command saves the provider settings and resolved composition atomically.
Later `chat`, `session retry`, `session regenerate`, and `prompt inspect` commands use those saved provider settings. A change to `config.toml` does not change an existing session.

```sh
cargo run --locked -- --home ./home session configure SESSION_ID
cargo run --locked -- --home ./home session configure SESSION_ID --model MODEL --keep-prompt
cargo run --locked -- --home ./home session configure SESSION_ID --provider openrouter --model openai/gpt-4.1-nano
cargo run --locked -- --home ./home session configure SESSION_ID --context-limit 16384 --output-limit 512 --expected-version VERSION
```

The `session configure` command adopts the current enabled composition. The command reloads the selected provider profile.
The command uses that profile's model and limits unless an option overrides them. The command retains the previous model when the profile has no model.
The optional `--expected-version` value checks the session writer version. The command rejects a stale version and an active generation.

The `session rebind` command appends a revision for a character or persona change. The command retains the existing provider settings and composition.
The command does not rewrite greetings, transcript nodes, or generation snapshots.

The `session show` command exposes current and previous revisions in `session.composition.session_configurations`. The `configuration_schema` value identifies nested format version `1`.
The separate session `version` protects all writer operations. The configuration `revision` identifies a configuration change only.
The CLI returns exit status `2` for missing, invalid, unsupported, or oversized configuration input. The CLI returns exit status `4` for writer conflicts and unavailable or changed compositions.

### Library interface

The caller creates or configures a session through the runtime.

```rust
let session = runtime.create_session(&target, Some("Hello."), provider_config.clone()).await?;
let saved = runtime.provider_config(&session.id).await?;
let handle = runtime.start(&session.id, "Hello.", None, saved).await?;
let mut target = store.session(&session.id)?;
target.model = "another-model".into();
let updated = runtime.configure_session(&target, provider_config).await?;
```

The host checks `target.version` and references before atomic persistence. The host retains earlier revisions.
Direct store creation leaves a session unconfigured until `Runtime::configure_session` succeeds. An unconfigured session permits reads and exports but returns `session_configuration_required` for generation.

### Record and lock

The [session module](../crates/session/src/records.rs) defines `SessionConfiguration`. The [configuration schema](schemas/session-configuration-v1.schema.json) defines its serialized fields.

| Field | Content |
| --- | --- |
| `revision`, `identity` | The record stores its consecutive number and SHA-256 content hash. |
| `character_id`, `persona_id` | The record pins imported revision IDs. |
| `provider`, `model` | The record identifies the provider profile and selected model. |
| `provider_config` | The record retains settings and credential references. |
| `options`, `accept_reduced` | The record retains prompt settings and compatibility acceptance. |
| `profile` | The record identifies the selected base prompt profile. |
| `composition` | The record retains the exact service and product lock. |

The composition records plugin manifests, artifacts, configuration hashes, grants, bindings, and contributions. The product composition also records the product preset.
The `service_identity` value identifies the registry snapshot. The full `identity` also includes the product metadata and native implementations.
The native metadata records the executable hash, provider, profile, decoder, and driver implementation IDs. The default provider implementation ID uses its Rust type name.
The `ProviderAdapter::id` method can supply another stable implementation ID. The `validate_config` method must remain pure.
A custom adapter must override that method when its parameters differ from the HTTP adapter.

The `tavern` preset accepts a new build between replies when only the executable hash and its derived identities change.
The runtime checks the service IDs, plugin manifests, grants, bindings, settings and prompt contributions.
Each new generation records the active build. The saved session revision keeps the original build.
Replay still requires the original composition. Other presets require an exact match.
The host never resolves credential values while it saves a revision. Trusted native code remains responsible for its declared configuration and hidden mutable state.
An executable hash does not isolate native code.

### Failures and limits

| Error code | Meaning |
| --- | --- |
| `session_configuration_required` | The session has no saved configuration. |
| `session_configuration_changed` | The caller supplies different provider settings. |
| `pinned_composition_unavailable` | Current services or product metadata differ from the saved lock. |
| `composition_changed` | An embedded application must resolve its changed product composition again. |
| `session_conflict` | A stale writer version or active generation blocks the update. |
| `invalid_session_configuration` | A content hash, revision, limit, or current binding is invalid. |
| `unsupported_session_configuration` | The nested configuration schema is unsupported. |
| `session_configuration_limit` | The retained history exceeds a resource limit. |

The host permits at most 128 revisions and 8 MiB of serialized configuration history. The host returns an error before it commits a change that exceeds either limit.
The host retains previous records after a rejected change. The host does not remove old revisions automatically.

The native session export retains every configuration record. The export also archives each referenced card and persona, including revisions without generations.
The database uses marker `5` for the current storage contract. The database upgrade retains unconfigured legacy sessions.
An unsupported or damaged configuration blocks mutation through the configuration command. The stored transcript remains readable.

### Worldbook selections

Each configuration pins an ordered `worldbook_ids` list. The decoder treats an absent list as empty.
The encoder omits empty lists to retain older configuration hashes.

## Worldbooks

The library imports portable character books, `lorebook_v3` envelopes, and native SillyTavern World Info files. The format crate retains original bytes and unknown JSON fields.
The store uses the full SHA-256 hash of those bytes as the archive ID. A changed file creates a new ID.
The store does not replace an existing archive.

The SQLite store saves the character book when you import a card.
The store also imports compatible JSON worldbooks from CHARX archives.
The store reuses a character book with the same content. Field order and whitespace do not affect this check. The store retains separate files byte for byte.
The database upgrade adds books from existing cards to the library.
The chat uses the character book automatically. The prompt includes each matching entry once, even if you select the library copy.
Select any additional books that you want the chat to use.

### Web app

Open **Library → Worldbook library** to manage books.
Open **Chat settings → Worldbooks** to select books for a chat.
Each change to the selection adds a configuration revision.

### Script commands

```sh
rustytavern worldbook import ./harbor.json
rustytavern worldbook list
rustytavern worldbook inspect WORLDBOOK_ID
rustytavern worldbook export WORLDBOOK_ID --output ./harbor-copy.json
rustytavern worldbook bind SESSION_ID --book WORLDBOOK_ID --expected-version VERSION
rustytavern worldbook bind SESSION_ID
```

The export command writes the exact original bytes. The bind command replaces the full ordered selection.
A bind command without `--book` clears the selection. The command retains the saved provider settings and plugin composition.
The command does not adopt changed product settings.

### Worldbooks: Library interface

The caller imports bytes with `WorldBook::import` and saves them with `StoreBackend::save_worldbook`. The caller sets `Session::worldbook_ids` before creation or submits a new configuration revision.
Custom stores implement `save_worldbook` and `worldbook`. Default methods reject unsupported storage operations.
The selection permits at most 16 unique archives and 8 MiB of original bytes. Each generation snapshots selected IDs and documents for replay.
Old generations retain their selections. Native exports archive every referenced book.

### Prompt profiles

The `core-v1` profile reads character books, `lorebook_v3` books and native SillyTavern World Info files.
The compiler uses the embedded book first. It skips identical copies. Each standalone entry ID includes its archive ID.
The compiler checks recent chat messages against literal keys and regular expressions.
Use `use_regex: true` for CCv3 patterns. Use `/harbou?r/i` for a SillyTavern regex key.
An empty secondary list adds no requirement. An invalid pattern prevents activation.
The compiler checks each book's budget before the shared lore and context budgets.
Use **Chat settings → Inspect prompt** to check the result.
See [Worldbook records](compatibility.md#worldbook-records) for the rule list and limits.
A replacement profile implements `PromptProfile::draft_with_worldbooks` to execute other rules. The default trait method rejects a nonempty selection.

The [worldbook tests](../crates/tavern/tests/worldbooks.rs) check requests, replay, restart, limits, export validation, and migration. The [database figure](architecture.md#db-model) shows SQL and logical references.

### Custom prompts

The `[prompt]` table holds the text that the user adds to every request. The request has this order:

1. The main instruction. The card `system_prompt` replaces it. `{{original}}` in the card text inserts the main instruction.
2. The `before_character` blocks, the lore, the character fields, the persona, and the author's note without a depth.
3. The `after_character` blocks, the examples, and the `before_history` blocks.
4. The chat and the new message. A `depth` block or a note with `note_depth` goes before the last N chat messages. Depth 0 puts it after the new message.
5. The `after_history` blocks.
6. The post-history instruction. The card `post_history_instructions` replaces it. `{{original}}` in the card text inserts the post-history instruction.
7. The prefill, as an assistant message.

Each block, the note, and the prefill expand `{{char}}` and `{{user}}`.

The post-history instruction is the jailbreak slot of SillyTavern, RisuAI, and Tavo. The app ships no jailbreak text. Paste your own text there.
Gemini and some Claude models move every system message to the start of the request. Set `post_history_role = "user"` to keep the text after the chat.

The prefill makes the model continue your text. A model that refuses a prefill, such as Claude 4.6 and later, gets the request without it. The reply does not show the prefill.

`rustytavern config preset FILE` reads a SillyTavern chat completion preset. Tavo and community presets use the same format.
The command replaces the main instruction, the post-history instruction and its role, the prefill, and the blocks.
The `main` prompt sets the main instruction. The `jailbreak` prompt sets the post-history instruction.
Each other prompt with text becomes a block. The markers before it set its position. An absolute prompt becomes a `depth` block.
The command reads the global prompt order. It keeps disabled prompts as disabled blocks.

## Native records and exports

The library owns native serialization and validation. The CLI reads arguments and writes the resulting bytes.

| Record | Version | Authority |
| --- | --- | --- |
| SQLite database | `7` | The database stores the marker in `PRAGMA user_version`. |
| Application configuration | None | `config.toml` has no version field. An unknown setting is an error. |
| Runtime input snapshot | `2` | Each generation stores an immutable snapshot. |
| Enrichment progress | `1` | Each generation stores its saved hook results. |
| Native session export | `4` | The export contains revision archives and conversation records. |
| Native persona export | `1` | The export contains one content-addressed persona. |
| Session configuration | `1` | The session composition retains immutable configuration revisions. |

### Session export

```sh
cargo run --locked -- --home ./home session export SESSION_ID --output session.json
cargo run --locked -- --home ./home session export SESSION_ID --output session-traces.json --include-traces
```

The default export sets `includes_prompt_traces` to `false`. The exporter sets each generation's `request` to `null` in that mode.
The `--include-traces` flag retains the compiled plan, prepared request, and phase trace. Both modes retain conversation text, input snapshots, saved enrichment, and plugin state.
The flag controls compiled request traces only.

The [version 3 session schema](schemas/session-v3.schema.json) documents the historical version 3 format. The [version 4 session schema](schemas/session-v4.schema.json) adds the worldbook archives.
The [version 5 session schema](schemas/session-v5.schema.json) adds media jobs. The schema uses definitions from version 4. The [session module](../crates/session/src/records.rs) defines the corresponding Rust types.

| Field | Content |
| --- | --- |
| `session` | The record contains current bindings, prompt options, selected head, title, hidden messages, and version. |
| `characters` | The archive contains the current card and every referenced earlier card revision. |
| `personas` | The archive contains the current persona and every referenced earlier persona revision. |
| `messages` | The array contains the complete parent tree in insertion order. |
| `generations` | The array contains modes, statuses, drafts, snapshots, enrichment, usage, errors, and acceptance links. Snapshots record the selected worldbooks. |
| `plugin_state` | The array contains opaque state revisions for referenced plugin namespaces. |
| `worldbooks` | The archive contains the books referenced by the session, its configuration revisions, and its generation snapshots. |

The exporter reads these records in one SQLite read transaction. The exporter uses card and persona IDs from the session, configuration revisions, and generation snapshots.
The exporter derives state namespaces from the recorded compositions and pinned state inputs. The exporter retains every stored revision in those namespaces.
The exporter does not include unrelated state namespaces. The exporter does not interpret a plugin's state payload.
Unknown nested state values survive the export.

Each card archive contains its source hash, document, import metadata, provenance, and original bytes. A custom card also retains its decoder policy ID and normalized-data hash.
The reader validates custom records without loading decoder code. The JSON writer stores original bytes as base64 text.
The reader also accepts legacy arrays of integers from 0 to 255. The byte decoder enforces the card input limit without an intermediate numeric JSON tree.
An unchanged card export still returns those exact bytes. The character and persona archives use ID order.
The message and generation arrays use insertion order. State entries use namespace, key, and revision order.

### Library byte interface

```rust
let export = store.export_session(session_id, false)?;
let bytes = export.encode()?;
let decoded = SessionExport::decode(&bytes)?;
```

The encoder validates before serialization. The decoder checks the version, identities, references, trace settings, and accepted draft links.
The reader accepts versions 2 through 5. The writer uses version 5 for sessions with media jobs. Other sessions keep version 4.
Version 3 adds custom decoder records and containers. Version 4 adds worldbook archives.
Version 1 lacks complete revision archives and remains unsupported. The product supplies no native session-import CLI command.

### Persona export

```sh
cargo run --locked -- --home ./home persona export PERSONA_ID --output persona.json
```

The [persona schema](schemas/persona-v1.schema.json) defines the envelope. The `PersonaExport` type contains `schema_version: 1` and `persona`.
The persona record contains its ID, name, and description. The decoder verifies the ID against the name and description.

### Explicit partial-reply acceptance

```sh
cargo run --locked -- --home ./home session show SESSION_ID --json
cargo run --locked -- --home ./home session accept-draft SESSION_ID GENERATION_ID
```

The show command lists generation IDs, statuses, drafts, usage, and acceptance links. The acceptance command requires a nonempty failed, cancelled, or interrupted reply draft.
The command rejects a continuation or an impersonation draft.
The selected branch must end at that generation's user node. The store rejects acceptance while another writer owns the session.
The optional `--expected-version VERSION` argument rejects a stale caller view.

Acceptance creates an assistant message under the original user node. Acceptance selects that message as the session head.
The generation retains its original status and draft. The `accepted_message` field links the generation to the new message.
The next prompt includes the accepted message through normal history selection. An unaccepted draft remains outside message history.
A repeated acceptance returns the existing message with a current session version. The command does not change a completed generation into a partial reply.

### Database migration and credentials

The store creates schema 7. One transaction upgrades versions 1 through 6.
Version 6 adds the media job table. Version 7 records removed cards and updates card diagnostics.
The upgrade adds compatible card worldbooks to the library. It preserves original card bytes.
Decoder defaults supply absent enrichment and acceptance fields. Legacy sessions require explicit configuration before generation.
A failed upgrade rolls back. A future marker blocks writes.
Sessions and snapshots store credential references only. The provider resolves credential values during dispatch.
A `config:NAME` reference reads the `api_key` of that provider profile in `config.toml`. The application has no other credential source.
The [export tests](../crates/tavern/tests/native_exports.rs) check credential exclusion in both trace modes.

### Plugin schema markers

The exporter includes `@state-schema/PLUGIN_ID` revisions for each selected plugin namespace. The marker key is `schema`.
The exporter preserves unknown marker payloads as opaque JSON.

### Worldbook archives

Version 4 adds `worldbooks`. The decoder validates archive bytes, IDs, documents, and selected references.
Versions 2 and 3 remain readable without worldbooks.


## Model discovery

```sh
rustytavern model discover PROVIDER --input text --output text --parameter tools
rustytavern model discover PROVIDER --endpoint URL
rustytavern model select PROVIDER MODEL
```

Each discovery filter is optional. Rig lists the models. The Rig model catalog supplies the modalities, parameters, prices, and limits. A custom endpoint gets the facts of a model that the catalog knows by ID. The [model picker](web.md#model-settings) lists models for the selected provider.
Selection updates the provider profile. An existing session still requires explicit configuration adoption.
The [catalog contract](compatibility.md#model-catalog) distinguishes advertised capabilities from verified behavior.
