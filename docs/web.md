# Local daemon and browser client

The web app and CLI share one home on the same computer.
Both clients send commands to one persistent Rust daemon.
The daemon uses the Rust library for both clients.

![The CLI and the browser call the same HTTP API on the persistent daemon.](assets/web-architecture.svg)

`rtcli` and `rtd` are aliases for `rustytavern-cli` and `rustytavernd`.
The shaded area shows the daemon. The dashed boxes show external services.
MCP means Model Context Protocol.

[TikZ source](assets/web-architecture.tex) · [PDF](assets/web-architecture.pdf) · [SVG](assets/web-architecture.svg) · [Browser design](web-design.md) · [Feature map](compatibility.md#client-features)

## Start the app

Run these commands from the repository root on macOS or Linux.
The local build uses Rust 1.99 or later, Node.js 24 or later and npm.

```sh
./scripts/build-local.sh
./target/debug/rtcli
```

- The CLI starts the daemon if necessary. The daemon stays active when a client exits.
- Run `rtcli` or `rtcli web` to open the web app. Use `rtcli --help` to list commands.
- Run `./target/debug/rtcli stop` to stop the daemon. This command cancels active replies.
- Run `./target/debug/rtd --open` to start the daemon in the foreground and open the browser.
- Add `--home DIR` to either command to select another home. The default is `~/.rustytavern`.
- Use `rtd --port PORT` to select a fixed loopback port. The default port is automatic.
- Use `rtd --web-dir DIR` to select a static build. The daemon checks `web` beside the binary first. Development builds can use `web/dist` in the repository.
- Open the same URL in any tab while the daemon runs. A restart can change the port.

The daemon does not register a system service. You can start `rustytavernd` under a process manager.
The daemon serves the browser files itself. Node.js runs only during development and packaging.

## First chat

1. Select **Connect provider**. Select an API or platform. Enter the connection details. Select **Test connection**. Select **Save provider**.
   The app opens **Chat model**. Select a model. Select **Save defaults**.
2. Select **Characters**. Import a card or try Mira.
3. Create a persona. Select the greeting. Select **Start chat**.
4. Send a message. Open **Tools** to inspect skills and MCP servers.
5. Use **Chat settings** for one chat. Use **App settings** at the bottom left for defaults.

Leave the message box empty after a greeting or reply. Select **Continue** to extend it.
The app keeps the original as an alternative. The chat contains no new user message.
Type a message to switch back to **Send**.

Each sidebar item opens a page. Select a recent chat to return to the conversation.
**App settings** shows the current defaults. Search filters the groups.
**Manage tools** includes tool approval, skills and MCP servers.
**Appearance** shows a preview of the text size and message spacing.

## Model settings

- Open **Models**. Select **Chat model**, **Image model** or **Video model**.
- Select a provider. **Connect provider** adds a connection without a model.
- OpenRouter, OpenUncensored, OpenAI and Gemini can use one connection for all three outputs.
- The app loads the model list before you save a profile. **Load models** refreshes the list.
- For images and videos, select a profile or **Add a profile**. The app suggests a name for each new profile.
- Select **Save defaults**. Changes to a profile affect each chat that uses it.
- Select **Chat settings** to choose a profile for one chat. Select **App default** to remove the override.
- Select **Image** or **Video** in the composer. **Model** starts with the model from the active profile. Your selection applies to one request.
- Clear **Include chat context** in **Generation options** to omit chat history, memory and character defaults.
- **Generate prompt** uses one chat request to fill **Scene description** or **Motion and camera**. You can edit the text.
- **Scene description** grows to fit your text. The panel scrolls for long prompts. **Generate image** stays in view.
- Select the image model and reference before you generate the prompt. A change to either restores your original request.
- **Generate image** and **Generate video** request a description if you skip this step. The media model receives the description and the selected reference.
- **Reference image** lists the portrait and previous images. **Upload** previews a local file. The app adds the file to the chat when you generate.
- OpenUncensored uses the reference as the first frame of a video.
- A text-only model hides **Reference image**. Select an editing model in **Model** to use a reference.
- **Review prompt** shows the prompt when you clear **Include chat context**. **Generation options** includes the style, negative prompt and seed.
- **Regenerate** opens the saved prompt, model and reference. You can change them before you select **Generate image** or **Generate video**. The chat keeps the original file.
- The paperclip attaches an image. The wrench opens **Tools**.

### API or platform

| Connection | Selection |
| --- | --- |
| OpenAI Chat Completions server | Select **OpenAI-compatible (Chat Completions)**. Enter the API base URL. |
| Anthropic Messages server | Select **Anthropic-compatible (Messages)**. Leave the endpoint blank for Anthropic. |
| OpenAI Responses API | Select **OpenAI (Responses)**. |
| Gemini, OpenRouter or OpenUncensored | Select the platform name. |

The image and video forms list platforms that support these outputs.

The chat header opens the chat model picker for one chat.
The app loads models when you open a picker or change providers.
Type in the model field to filter the list. Select a model or press Enter. Escape cancels the search.
Use **Enter a model ID manually** if the provider has no model list.
The app supplies the [OpenUncensored API address](https://openuncensored.com/docs). OpenUncensored video requires a reference image. The connection test checks your key without sending a prompt.
**Show details** displays the error code and available diagnostic information.

Select a card in **Characters**. Use **Edit character** or **Remove character**.
The app asks for confirmation before removal. Existing chats keep their original cards.
Select **Chat settings → Identity** to use a new revision in an existing chat.

The app renders Markdown in descriptions, greetings and replies. The app formats each reply as it arrives.
The app uses a separate color for quoted dialogue. Use `==text==` to highlight text. Use a language name after the opening code fence for syntax highlighting.
The app shows image descriptions in place of remote images.

**Activity** counts each reasoning block, tool call and source as one step. The app groups each tool result with its call.
Expand **Activity** to see the number of updates that the browser received. **Partial** indicates a gap in the stream.

Open **Library → Worldbook library** to inspect the books that a card includes.
**Chat settings** counts the character book once. **Worldbooks** marks it as active. Select other books here.

Existing homes keep their SQLite data and `config.toml`.
You can continue a chat after a daemon rebuild if only the executable identity changes.
The chat keeps its model, limits and prompt settings.
If services or plugin settings change, review the changes first.
Use **Chat settings → Apply defaults** or `rtcli session configure SESSION_ID` to adopt the new configuration.
Stop the old daemon before you upgrade the binaries.

## Components

| Location | Responsibility |
| --- | --- |
| [Product library](../crates/tavern/README.md) | The library owns configuration, plugin composition, model calls and durable state. Embedders can still use it directly. |
| [Server](../crates/server/README.md) | Axum serves the API and static files. The daemon holds the home lock, SQLite connection, generation handles and approval queues. |
| [CLI](../crates/cli/README.md) | The CLI owns standard input, flags, local file paths, output, signals and exit codes. |
| [Web client](../web/README.md) | React and TypeScript manage navigation, forms, the transcript, drafts and browser downloads. |

The server binds `127.0.0.1`. The daemon takes an exclusive lock on `.daemon.lock`.
It writes a port and a random token to `.rustytavern-server.json` in the home.
Unix permissions limit access to the file owner. Protect the entire home.
The CLI checks the daemon before each connection. The CLI disables proxies and redirects for this connection.
The web app opens directly at `http://127.0.0.1:PORT/`. Each tab can use the same URL.
Other users and programs on this computer can also use the web app. Do not forward the port.

## HTTP API

All routes use `/api/v1`. The CLI sends a bearer token.
The daemon checks the host and rejects requests with a different origin.
Browser API requests must include [`Sec-Fetch-Site: same-origin`](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Sec-Fetch-Site).
The [Rust protocol](../crates/server/src/protocol.rs) defines the command types for both clients.
The [browser types](../web/src/api.d.ts) come from the command schema.

| Method and path | Result |
| --- | --- |
| `GET /health`, `GET /openapi.json` | The daemon returns the API version or the route and command schema. |
| `GET /bootstrap?offset=0` | The daemon returns 50 chats, library summaries, public settings and a settings tag. |
| `GET /sessions/{id}` | The daemon returns the selected branch, alternatives and the last generation. Use `before` and `version` for earlier pages. |
| `GET /portraits/{id}` | The daemon returns the PNG card or its embedded portrait. |
| `GET /media/{id}` | The daemon returns the image or video for a completed job. |
| `GET /media/{id}/events` | The daemon sends the current job as a server-sent event each second until the job ends. |
| `POST /commands` | The daemon runs a shared command. A generation returns `generation_id`. An export returns `download` with base64 data. |
| `POST /settings` | The daemon checks the settings tag. It saves the change or returns an approval ID. |
| `POST /tools` | The daemon lists tools, reads skill instructions, previews a card or tests one MCP connection. |
| `GET /generations/{id}` | The daemon returns the saved draft, status, usage, error and pending approvals. |
| `GET /generations/{id}/events` | The daemon sends server-sent events. The client reads the saved result after `settled`. |
| `POST /generations/{id}/cancel` | The daemon requests cancellation. |
| `POST /generations/{id}/approvals` | The daemon accepts `call_id` and `allow` for one pending call. |
| `POST /control/{action}` | The CLI opens a browser, reviews or approves local changes, or stops the daemon. These controls require the CLI token. |

For example, `rtcli session list` and the browser can send this body to `POST /commands`.

```json
{"command":{"op":"session","command":{"op":"list"}}}
```

The browser sends the chat version with changes. A rename also supplies the previous title.
The daemon checks these values inside the write transaction.
A settings change uses a separate tag. A stale tag returns HTTP 412.
A chat conflict returns HTTP 409. Refresh the view before you edit it again.
A chat submission uses an idempotency key. Repeating the same submission returns its original generation ID.
Clients read local files and send base64 data in `upload`. Clients write downloads to the selected destination.

## Generation and tools

The daemon owns the generation after the HTTP command returns.
It retains up to 512 recent events per run. A client can reconnect while the run continues.
A gap requires the client to read the durable draft. A disconnected run can continue for 60 seconds.
The daemon cancels an unanswered tool request after five minutes.
The first decision resolves a call. A later decision receives HTTP 409.

**Tools** shows the effective skill catalog and MCP configuration.
**Settings → Manage tools** manages the defaults.
A connection test starts the configured process or contacts the configured HTTP server.
The test lists tool definitions. It invokes no tool.
The user can enable or disable a server independently of a connection test.

A new folder, MCP server, plugin installation or advanced plugin override requires local review.
The browser shows an approval ID. Run `rtcli authorize ID` with the same home within five minutes.
Read the request before you type `yes`. A new MCP server starts disabled.
Refresh the browser after approval. Store provider keys in the provider form.
Keep private MCP environment values in `config.toml`.

## Delivery plan

| Stage | Verification |
| --- | --- |
| Shared commands | The existing CLI tests exercise the daemon through HTTP. |
| Persistent home | The [daemon tests](../crates/cli/tests/daemon.rs) check reuse, exclusive ownership, restart, browser access and stale settings. |
| Conversation | The [browser test](../web/tests/chat.spec.ts) starts with an empty home. It sends a message and reads a CLI rename. |
| Tools and recovery | The browser test reloads during skill approval. It changes alternatives, stops a reply and keeps partial text. It exports the chat and tests a local MCP server. |
| Packaging | CI checks the command schema and the web build. Release archives contain two binaries, aliases and the static browser client. |

Rebuild the architecture figure with `make -C docs/assets web-architecture.svg`.
The build uses TeX Live, Fira Sans, `latexmk` and `pdftocairo`.

## Chat memory

Open **⋯ → Memory** to check the summary and facts for the current branch.
Use **Chat settings → Memory → Memory settings** for one chat.
Use **App settings → Prompt and memory → Memory settings** for new chats.
The editor shows coverage, private facts, previous summaries and vector indexing controls.
The browser can request a summary and embeddings after a reply. The provider can charge for these requests.
See the [memory guide](user-guide.md#memory-commands).
