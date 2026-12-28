# Changelog

This file records each user-visible change.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
The project uses [Semantic Versioning](https://semver.org/). Before version 1.0.0, a minor version can break compatibility.

## Unreleased

### Added

- Each chat can update its summary and facts from new messages.
- Users can restore earlier summaries and search past messages.
- Character cards and World Info entries support more macros, regular expressions and activation rules.

- Users can select separate chat, image and video models from provider lists.
- The chat model describes what each person does in an image or a video.
- Users can select a portrait, a chat image or an upload as a reference.
- **Regenerate** opens the saved prompt and model for editing. The chat keeps the original.

- Users can test provider connections and search model lists. The app supports OpenUncensored.
- Users can edit or remove characters. Chats keep their original cards.
- Card imports add compatible worldbooks to the library.
- The browser separates app settings from chat settings.
- The browser shows error details and renders Markdown in cards and replies.
- The **Continue** button extends a reply without a new user message.

- Users can generate images and videos from the current chat. Each model is optional.
- The browser shows media progress and a cancel button.

- The `rustytavernd` daemon serves the CLI and web app on one computer.
- Run `rtcli web` to open the browser. Run `rtcli stop` to stop the daemon.
- The browser supports character chats, model selection, skills, MCP servers and tool approvals.

- Import JPEG-prefixed CHARX cards and retain their image and assets after an edit.
- The Apache-2.0 license.
- Contributor, agent, and security documents.
- Continuous integration, a dependency policy, and release builds.
- A version 4 session export schema that describes worldbook archives.

### Changed

- Users can reopen the local web address without a new link.
- The chat keeps reply actions near the messages. The **⋯** menu groups other chat actions.

- Image prompts now separate the scene, style, character pose, user pose and camera view.
- The image and video forms use one model selector. The active profile supplies the default model.
- The **Scene description** box grows to fit the prompt.

- The web app replaces the terminal interface. Both `rtcli` and `rtcli web` open the web app.
- Script commands still work without a browser.

- The browser opens a page for each sidebar item.
- Chats accept compatible app builds. The app still checks plugin settings.

- The browser counts activity steps and shows the number of updates.
- The prompt compiler supports lore timing and insertion depth.

- The browser shows character replies on the left and user messages on the right.
- The store upgrades the database to version 7. Session exports with media use version 5.

- The `rustytavern-cli` client starts the daemon when necessary.
- Local builds and release archives include the `rtcli` and `rtd` aliases.
- The `rustytavern` alias supports existing scripts.

### Fixed

- The app restores the last valid summary and its facts after a retry or an edit.
- A new reply no longer interrupts a summary update.

- **Chat settings** counts the character worldbook once.
- The app accepts scene descriptions with Markdown code fences or bold image labels.
- The app checks the final prompt length instead of rejecting replies over 1200 characters.

### Security

- Upgrade `rusqlite` to 0.41 for the SQLite fix in RUSTSEC-2026-0459.
- Upgrade `zip` to 9 for RUSTSEC-2026-0367, RUSTSEC-2026-0368, RUSTSEC-2026-0369, and RUSTSEC-2026-0429.
- Upgrade `rmcp` to 3.9 for RUSTSEC-2026-0462.

## 0.1.0

### Added

- Users can test provider connections and search model lists. The app supports OpenUncensored.
- Users can edit or remove characters. Chats keep their original cards.
- Card imports add compatible worldbooks to the library.
- The browser separates app settings from chat settings.
- The browser shows error details and renders Markdown in cards and replies.
- The **Continue** button extends a reply without a new user message.

- Character cards in PNG, JSON, and CHARX formats, with Chub and RisuRealm sources.
- Worldbooks, personas, custom prompt blocks, prefill, and preset import.
- Providers for OpenRouter, Anthropic, Google Gemini, OpenAI, and custom servers, on Rig.
- An agent loop with native tool calls, web search, web fetch, MCP tools, and skills.
- Sessions with regenerate, edit, branches, and native exports.
- Chat memory with summaries and facts.
- An interactive terminal app and a script interface.
- Native runtime plugins, installed third-party plugins, and external card-source processes.
