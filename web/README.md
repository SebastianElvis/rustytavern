# RustyTavern browser client

The browser uses the [local daemon](../docs/web.md) for data, commands and event streams.
The [design guide](DESIGN.md) defines the visual system.

Run these commands from the repository root.

```sh
./scripts/build-local.sh
./target/debug/rtcli web
```

Run `npm --prefix web run dev` to rebuild files when you edit them.
Refresh the browser after a build. The daemon serves the static files and HTTP API on the same port.

**Models** lists models for the selected provider. **Test connection** checks a draft profile.
**App settings** controls defaults. **Chat settings** controls the open chat.
**Characters** supports edits and removal. Existing chats keep their original cards.
**Show details** expands an API error.
The model field filters the list as you type.
The app renders Markdown in card previews, descriptions, greetings and replies.
The worldbook library shows the books that cards include.
**Continue** extends a greeting or reply when the message box is empty.
**Activity** counts steps. Expand **Activity** to see the update count.

The chat shows your messages on the left and character replies on the right.
Chat requires no image or video model. You can configure either model or both.
Select **Media** in the composer to [generate an image or a video](../docs/user-guide.md#images-and-videos).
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
