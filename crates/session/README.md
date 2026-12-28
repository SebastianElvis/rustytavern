# Sessions, prompts, and storage

The crate owns conversation records, pure prompt compilation, and durable storage.

## Interface

- The crate root exports session records and native export records.
- The `provider` module defines provider settings and capabilities.
- The `prompt` module defines prompt profiles, context selection, contributions, and saved enrichment.
- The `store` module defines `StoreBackend` and exports `SqliteStore`.
- `SqliteStore::recent` and `SqliteStore::page` return up to 50 records per page.
- The daemon uses `checked` to check a client version inside each write transaction.
- The store saves a pending plugin setting and the chat configuration revision in one transaction.

## Design

Prompt compilation performs no network or database operation.
The storage contract stays independent of the SQLite implementation.
The SQLite module owns transactions, migrations, fencing, and the [SQL schema](src/store/sqlite/schema.sql). The current schema version is 7.
The store keeps card revisions that chats still use.
The store saves each card and its worldbooks in one transaction. The store reuses identical character books. The prompt compiler uses the character book once.
The prompt compiler computes lore depth and timing from the current branch.
The runtime crate owns generation execution.

## Verification

```sh
cargo test --locked -p rustytavern --test foundation --test prompt_phases --test native_exports --test plugin_state
```

The [worldbook guide](../../docs/user-guide.md#worldbooks) defines archive storage, session bindings, and prompt profile support.

Schema 6 stores media jobs by session and message. Version 5 exports include media metadata.
See [Images and videos](../../docs/user-guide.md#images-and-videos).
