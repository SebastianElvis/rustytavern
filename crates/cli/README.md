# Command-line interface

The crate builds `rustytavern-cli` and `rustytavernd`. The [local build](../../docs/web.md) adds the aliases `rtcli` and `rtd`.

## Interface

Run `rtcli` or `rtcli web` to open the [web app](../../docs/web.md).
Run `rtcli --help` to list commands.
Scripts can use the CLI without a browser or a web build.
Use `memory show SESSION` to check memory coverage. The [memory commands](../../docs/user-guide.md#memory-commands) configure summaries and retrieval.
Use `config provider --test` to list models before you save a profile.
Use `media generate SESSION image --describe --preview` to request an image prompt from the chat model.
Use `media generate SESSION video --source portrait --describe --preview` to request a motion prompt.
Use `--describe --reviewed-prompt "A lantern"` to skip a second chat request.
Use `--source portrait --reference-model qwen-image-3-edit` for an OpenUncensored edit.
Use `media generate SESSION image --no-context --prompt "A lantern"` to omit chat context.
Use `card update` and `card remove` to manage the library.
The [CLI reference](../../docs/user-guide.md#cli-reference) describes the commands.

## Design

The CLI and the web app use the same HTTP commands.
The library owns product behavior and durable history.
The CLI forwards Ctrl+C during generation. It waits for the daemon to save the result.

`src/main.rs` starts the CLI. `src/daemon.rs` starts the daemon.
`src/client.rs` connects to the daemon for the selected home.
The CLI starts the daemon if necessary. The daemon remains active after the CLI exits.
`src/batch.rs` handles local files, commands and output.
The [server crate](../server/README.md) owns the protocol and shared command handlers.

## Verification

Run these commands from the repository root.

```sh
cargo build --locked -p rustytavern-cli
cargo test --locked -p rustytavern-cli
cargo run --locked -p rustytavern-cli -- --help
```

The [worldbook guide](../../docs/user-guide.md#worldbooks) defines archive storage, session bindings, and prompt profile support.

Use `media regenerate JOB` to request another result with the same prompt and reference.
See [Images and videos](../../docs/user-guide.md#images-and-videos).
