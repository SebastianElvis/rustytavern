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
The `prompt::lore` module reads character books and native World Info maps. It evaluates regex keys, filters, groups and recursion.
The vector matcher compares word counts locally. It sends no text to an embedding provider.
The `prompt::macros` module expands card text, nested macro arguments and greetings. The same inputs produce the same choices during replay.
The store refreshes compatibility reports when it reads cards. It keeps the original bytes and revision IDs.
The prompt options accept version 2 memory settings. The reader maps an absent table to the earlier interval rules.
The store checks the original branch and the memory revision in one transaction. It preserves the write order of legacy summaries and facts. Deleting a chat removes its checkpoints and embeddings.
The runtime crate owns generation execution.

## Verification

```sh
cargo test --locked -p rustytavern --test foundation --test worldbooks --test prompt_phases --test native_exports --test plugin_state
```

The [worldbook guide](../../docs/user-guide.md#worldbooks) defines archive storage, session bindings, and prompt profile support.

Schema 6 stores media jobs by session and message. Version 5 exports include media metadata.
See [Images and videos](../../docs/user-guide.md#images-and-videos).
