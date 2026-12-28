# RustyTavern browser client

The browser uses the [local daemon](../docs/web.md) for data, commands and event streams.
The [design guide](DESIGN.md) defines the visual system.

Run these commands from the repository root.

```sh
./scripts/build-local.sh
./target/debug/rtcli
```

Run `npm --prefix web run dev` to rebuild files when you edit them.
Refresh the browser after a build. You can open the same URL in a new tab. The daemon serves the static files and HTTP API on the same port.

The browser saves text size and message spacing locally under **App settings → Appearance**.
Each sidebar item opens a page. The browser keeps the chat draft when you switch pages.
**App settings** shows defaults. **Chat settings** shows the settings for the open chat.
**Models** lists chat, image and video models. Select a model to change its default.
**Connect provider** groups compatible APIs and platform presets.
The Chat Completions option uses the `custom` adapter. The Messages option uses the `anthropic` adapter.
The app saves each connection without selecting a model.
**Test connection** checks the connection before you save it.
Each model picker loads a searchable list. **Load models** refreshes the list.
OpenRouter, OpenUncensored, OpenAI and Gemini support image and video lists.
**Characters** searches names, creators and tags. The list shows favorites first.
**Edit character** supports alternate greetings, character notes, nicknames, tags and creator details.
Existing chats keep their original cards.
**Show details** expands an API error.
The model field filters the list as you type.
The app renders Markdown in card previews, descriptions, greetings and replies.
The worldbook library shows the books that cards include. **Chat settings** counts the character worldbook once.
The header menu groups memory and prompt inspection above chat management.
The sidebar menu offers **Rename**, **Export** and **Delete chat**.
The pencil button runs **Write as me**. You can review the draft before you send it.
**Chat settings → Chat history** includes **Recover interrupted work**.
**Continue** extends a greeting or reply when the message box is empty.
**Activity** counts steps. Expand **Activity** to see the update count.

The chat shows your messages on the right and character replies on the left.
Chat requires no image or video model. You can configure either model or both.
Clear **Include chat context** in **Generation options** to omit chat history, memory and character defaults.
**Model** starts with the model from the chat or app profile. Your selection applies to one request.
**Generate prompt** describes what the character and the user do. Both forms use your edits.
**Scene description** grows to fit the prompt. Each image prompt from the chat has separate lines for the scene, style, character, user and framing.
**Reference image** accepts a portrait, a previous image or an upload when the model supports it.
Select **Regenerate** to edit the saved prompt, model and reference. Select **Generate image** or **Generate video** to start the request.
The paperclip attaches an image. The wrench opens **Tools**.
Select **Image** or **Video** in the composer to [generate an image or a video](../docs/user-guide.md#images-and-videos).
The chat shows the elapsed time and the progress that the provider reports.

## Tests

The test creates a temporary home. It uses a local model fixture.
It requires the debug binaries, the browser build and Python 3 for the local MCP fixture. The [media tests](tests/media.spec.ts) use FFmpeg and ffprobe.

```sh
cd web
npx --no-install playwright install chromium
npm test
```

Set `CHROME_CHANNEL=chrome` to use an existing Chrome installation.

## Command types

Run these commands from `web` after a change to the Rust protocol.

```sh
cargo run --locked -q -p rustytavern-server --example openapi > ../target/api.json
npx --no-install openapi-typescript ../target/api.json --default-non-nullable false -o src/api.d.ts
npm run build
```

The browser test covers desktop and 390 px layouts.
CI checks that the command types match the Rust schema.

## Chat memory

Open **⋯ → Memory** to check the summary and facts for the current branch.
Use **Chat settings → Memory → Memory settings** for one chat.
Use **App settings → Prompt and memory → Memory settings** for new chats.
The editor shows coverage, private facts, previous summaries and vector indexing controls.
The browser can request a summary and embeddings after a reply. The provider can charge for these requests.
See the [memory guide](../docs/user-guide.md#memory-commands).
