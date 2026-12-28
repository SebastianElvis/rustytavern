# RustyTavern

[![CI](https://github.com/SebastianElvis/rustytavern/actions/workflows/ci.yml/badge.svg)](https://github.com/SebastianElvis/rustytavern/actions/workflows/ci.yml)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

RustyTavern supports persistent character conversations on your computer.
The [web app](docs/web.md) provides the chat interface. The CLI runs commands and scripts.
Both use the same local Rust daemon.
The daemon runs the RustyTavern library.

> [!WARNING]
> RustyTavern is alpha software. The data formats and the plugin API can change in any release.

![The web app design shows a character chat.](docs/assets/web-chat.svg)

## Features

- Import character cards (PNG, JSON, CHARX) from a file, Chub, or RisuRealm.
- Use worldbooks, personas, and custom prompt blocks.
- Chat with OpenRouter, Anthropic, Google Gemini, OpenAI, or a local OpenAI-compatible server.
- Regenerate, edit, and branch a conversation. Export a session with its full history.
- Keep chat memory across sessions.
- Add behavior through plugins: tools, MCP servers, skills, web fetch, and card sources.
- Script every action through the CLI. Inspect the exact request before you send it.

RustyTavern reads the same card formats as SillyTavern and RisuAI.
It does not claim full parity with them.
The [compatibility guide](docs/compatibility.md) lists the supported formats and providers.

## Install

The local build requires Rust 1.99 or later, Node.js 24 or later and npm.
Run these commands from the repository root on macOS or Linux.

```sh
./scripts/build-local.sh
export PATH="$PWD/target/debug:$PATH"
```

The script builds two binaries and the web app.
The local build and the release archives include the following aliases.

| Binary | Alias | Purpose |
| --- | --- | --- |
| `rustytavernd` | `rtd` | The daemon serves the browser and the HTTP API on this computer. |
| `rustytavern-cli` | `rtcli` | The CLI opens the web app and runs commands. The `rustytavern` alias supports existing scripts. |

A Rust-only build uses `cargo build --locked -p rustytavern-cli`.
It creates both binaries. The browser also needs the web build.

## Quick start

- Run `rtcli` or `rtcli web` to open the web app. The CLI starts the daemon if necessary.
- Follow the [first chat guide](docs/web.md#first-chat) to connect a provider and start a chat.
- Run `rtcli --help` to list commands. Run `rtcli session list` to list chats.
- Run `rtd --open` to start the daemon in the foreground and open the web app.
- Run `rtcli stop` to stop the daemon.

RustyTavern keeps its data in `~/.rustytavern`.
The `config.toml` file holds every setting, including API keys.
The `rustytavern.db` file holds cards, personas, sessions, and plugin state.
RustyTavern does not read API keys from environment variables.

The [user guide](docs/user-guide.md) explains the web app, CLI commands and configuration file.

## Script example

```sh
rustytavern --home ./home card import crates/tavern/examples/lumen.json --json
rustytavern --home ./home persona create --name Alex --description "Alex charts the coast."
rustytavern --home ./home session new \
  --character CHARACTER_ID --persona PERSONA_ID --provider openrouter
rustytavern --home ./home chat SESSION_ID --message "Hello." --events
```

The import and create commands print the IDs as JSON.
The [CLI reference](docs/user-guide.md#cli-reference) lists all commands.

## For developers

```sh
cargo build --locked --workspace
cargo test --locked --workspace --all-targets
```

The tests use local model endpoints. The tests do not need an API key.

| Document | Content |
| --- | --- |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Setup, checks, and the pull request process. |
| [AGENTS.md](AGENTS.md) | Instructions for AI coding agents. |
| [Architecture](docs/architecture.md) | Crates, dependency direction, and figures. |
| [Developer guide](docs/developer.md) | Plugins, extensions, prompt hooks, and the process protocol. |
| [Product roadmap](docs/product.md) | Target features and current support. |
| [Compatibility guide](docs/compatibility.md) | Formats, providers, and reference comparisons. |

The workspace contains six Rust crates.

| Crate | Role |
| --- | --- |
| [`rustytavern-core`](crates/core/README.md) | Errors, identities, and card and worldbook formats. |
| [`rustytavern-session`](crates/session/README.md) | Sessions, prompt compilation, and SQLite storage. |
| [`rustytavern-runtime`](crates/runtime/README.md) | Providers, the agent runtime, and plugin contracts. |
| [`rustytavern`](crates/tavern/README.md) | The assembled library and the essential plugins. |
| [`rustytavern-server`](crates/server/README.md) | The local HTTP API and browser server. |
| [`rustytavern-cli`](crates/cli/README.md) | The CLI and daemon binaries. |

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) before you open a pull request.
Report security problems as described in [SECURITY.md](SECURITY.md).

## License

RustyTavern is licensed under the [Apache License, Version 2.0](LICENSE).

RustyTavern is an independent project.
It is not affiliated with SillyTavern, RisuAI, Chub, or RisuRealm.
The authors studied pinned SillyTavern and RisuAI sources for format compatibility.
The repository contains no source files copied from those projects.
The [compatibility guide](docs/compatibility.md#source-identity-and-license) records the pinned versions.
