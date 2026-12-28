# Generation runtime

The crate runs durable character generations with the [Rig](https://crates.io/crates/rig-agent) agent loop.

## Interface

- The crate root exports `Runtime`, `GenerationHandle`, `CompiledRequest`, and runtime events.
- The `agent` module exports `AgentDriver` and the `AgentTool` contract. The `driver` module exports `ConversationDriver` and `AgentEvent`.
- The `provider` module exports provider contracts, prepared requests, Rig model construction, the model catalog, and Rig error mapping.
- The OpenUncensored catalog checks the key through the credits route. It lists available models.
- The `source` module exports public artifact fetching and the Chub and RisuRealm adapters.
- The `plugin` module exports `RuntimePlugin`, `PluginContext`, `PluginRegistry`, and prompt hooks. The `plugin::process` module hosts external card sources.
- The `phases` module defines the prompt hook phases.
- The `memory` module stores the chat summary and facts. A manual update requires a positive memory interval.

The `created` field on `GenerationHandle` identifies the original writer for an idempotency key.

## Design

The runtime freezes inputs and plugin composition. The runtime saves the request before dispatch.
The `tavern` preset accepts [compatible host rebuilds](../../docs/user-guide.md#record-and-lock) between generations.
Each generation records the active build. Replay requires the original composition.
The runtime saves drafts before delivery and settles each generation.
Parallel tool approvals pause the driver deadline once until the last decision.
Rig sends each request, parses each stream, and runs the tool loop. The runtime keeps tool composition, durable drafts, usage records, leases, and error codes.
The source module validates URL grants, addresses, redirects, and artifact limits.
The plugin registry owns grants, dependencies, service bindings, and composition leases.
The [plugin guide](../../docs/developer.md#runtime-plugins) defines author interfaces.
The [protocol guide](../../docs/developer.md#external-card-source-protocol) defines process messages.

## Verification

```sh
cargo test --locked -p rustytavern --test runtime --test agent_loop --test providers --test tool_provider --test sources --test plugins
```

The agent checks approval for media tools. Rig checks the input type of shared files.
See [Images and videos](../../docs/user-guide.md#images-and-videos).
