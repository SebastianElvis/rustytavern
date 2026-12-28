# Terminal interface

The crate builds `rustytavern-cli` and `rustytavernd`. The [local build](../../docs/web.md) adds the aliases `rtcli` and `rtd`.

## Interface

The CLI opens an interactive conversation by default.
Slash commands open configuration forms and selectors.
Script commands expose the same typed operations.
The provider menu includes OpenUncensored.
Use `config provider --test` to list models before you save a profile.
Use `media generate SESSION image --describe --preview` to request an image prompt from the chat model.
Use `media generate SESSION video --source portrait --describe --preview` to request a motion prompt.
Use `--describe --reviewed-prompt "A lantern"` to skip a second chat request.
Use `--source portrait --reference-model qwen-image-3-edit` for an OpenUncensored edit.
Use `media generate SESSION image --no-context --prompt "A lantern"` to omit chat context.
Use `card update` and `card remove` to manage the library.
The [terminal guide](../../docs/user-guide.md#interactive-terminal) defines user tasks and keys.

## Design

The CLI owns terminal state and rendering.
The library owns product behavior and durable history.
The terminal and scripts use the same HTTP commands as the browser.
The terminal forwards cancellation and waits for durable completion.

`src/main.rs` starts the CLI. `src/daemon.rs` starts the daemon.
`src/client.rs` connects to the daemon for the selected home.
The CLI starts the daemon if necessary. The daemon remains active after the CLI exits.
`src/batch.rs` adapts typed operations to script or captured output.
`src/terminal/` owns the event loop, forms, selections, and rendering.

The [server crate](../server/README.md) owns the protocol and shared command handlers.

## Dependencies

The crate uses Ratatui for rendering.
The crate uses Crossterm for terminal events.
The crate uses `tui-textarea` for text editing.
The [workspace guide](../../docs/architecture.md#workspace-boundaries) records the complete graph.

## Verification

The repository root supports this command.

```sh
cargo build --locked -p rustytavern-cli
cargo test --locked -p rustytavern-cli
cargo run --locked -p rustytavern-cli
```

The [worldbook guide](../../docs/user-guide.md#worldbooks) defines archive storage, session bindings, and prompt profile support.

Use `media regenerate JOB` to request another result with the same prompt and reference.
Use `media generate` in scripts. Use `/image`, `/video` and `/media` in the terminal.
See [Images and videos](../../docs/user-guide.md#images-and-videos).
