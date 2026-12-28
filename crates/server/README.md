# Local HTTP service

The `rustytavern-server` crate hosts one RustyTavern home.
The `rustytavernd` binary calls `serve`. Both clients use the [same HTTP API](../../docs/web.md#http-api).

- `lib.rs` owns the listener, home lock and request checks. The web app uses same-origin requests. The CLI uses a bearer token.
- `protocol.rs` defines the CLI flags, JSON commands and generated command schema.
- `operations.rs` calls the product library. The handler accepts uploads and returns downloads.
- The media generation command uses `describe` to request an image or video prompt from the chat model. A preview also makes this call.
- The optional `reviewed_prompt` replaces that call. The optional `model` selects a model for one request. The server also accepts the old name `reference_model`.
- The media command `regenerate` takes a job ID. It queues a new job with the saved prompt and reference.
- The media generation command accepts `no_context`. The request then requires a prompt.
- The memory commands show coverage, change chat settings, restore checkpoints and manage chat embeddings.
- The browser reads the effective defaults from `config.memory_defaults`. The `memory configure` command changes only the memory options of the selected chat.
- The provider command accepts a connection without a model. The browser sets the chat default with `chat_model` in `POST /api/v1/settings`.
- The provider test reads the model list without saving a profile. The card commands update or remove library entries.
- `runs.rs` owns active replies, event replay, cancellation and tool approval.
- `settings.rs` supplies browser data and handles configuration changes.
- The `media_catalog` field in `POST /api/v1/settings` lists models for a provider and an output type. The request saves no changes.
- The `media_model` field in `POST /api/v1/settings` sets one default media profile. The server checks the settings tag before it saves the change.
- The browser receives character tags, creator names and favorite status. It also receives the character book ID and the entry count for each worldbook.

The server imports the product library. The CLI uses local controls to open the web app, review changes, approve changes and stop the daemon.
The [daemon tests](../cli/tests/daemon.rs) exercise both binaries.

```sh
cargo build --locked -p rustytavern-cli
cargo test --locked -p rustytavern-cli --test daemon
cargo run --locked -q -p rustytavern-server --example openapi
```

The daemon runs up to four media jobs. It resumes jobs with provider IDs after a restart.
See [Images and videos](../../docs/user-guide.md#images-and-videos).
