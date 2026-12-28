# Local HTTP service

The `rustytavern-server` crate hosts one RustyTavern home.
The `rustytavernd` binary calls `serve`. Both clients use the [same HTTP API](../../docs/web.md#http-api).

- `lib.rs` owns the listener, home lock, pairing and request checks.
- `protocol.rs` defines the CLI flags, JSON commands and generated command schema.
- `operations.rs` calls the product library. The handler accepts uploads and returns downloads.
- The provider test reads the model list without saving a profile. The card commands update or remove library entries.
- `runs.rs` owns active replies, event replay, cancellation and tool approval.
- `settings.rs` supplies browser data and handles configuration changes.
- The browser receives the character book ID and the entry count for each worldbook.

The server imports the product library. The server has no terminal dependency.
The [daemon tests](../cli/tests/daemon.rs) exercise both binaries.

```sh
cargo build --locked -p rustytavern-cli
cargo test --locked -p rustytavern-cli --test daemon
cargo run --locked -q -p rustytavern-server --example openapi
```

The daemon runs up to four media jobs. It resumes jobs with provider IDs after a restart.
See [Images and videos](../../docs/user-guide.md#images-and-videos).
