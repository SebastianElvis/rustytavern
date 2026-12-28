# Browser design

The conversation takes priority. The user can type a message as soon as a chat opens.
The app serves one person on one computer. The mockups use fictional chats, skills and servers.
The [design system](../web/DESIGN.md) lists the current colors and measurements.

![Mira and Rowan compare three replies in the desktop chat.](assets/web-chat.svg)

## The first minute

- **Existing home.** The app opens the last chat that this browser used. Otherwise, the app opens the newest chat.
- **Empty home.** The app shows one setup task at a time. The user selects a provider and a model. The user imports a character and creates a persona. The app skips each complete step.
- **New chat.** The user picks a character. The app uses the current persona and the default provider profile. The user can change either choice before starting. Multiple greetings get a preview with previous and next buttons.
- **First message.** The app focuses the composer. A user can start without configuring tools, memory, or worldbooks.

The design takes the single input focus from [Grok](https://grok.com/).
It keeps the character portraits and reply alternatives that the user expects from RisuAI and SillyTavern.
A new chat needs no dashboard or permanent settings column.

## Everyday use

| Location | Behavior |
| --- | --- |
| Left column | **New chat** starts a conversation. **Characters** manages cards. **Models** manages providers and default chat, image and video models. **Library** holds personas and worldbooks. Search filters recent chats. Each chat menu offers rename, export and delete. |
| Header | The title identifies the chat. The second line names the character and persona. The model opens its selector. **Chat settings** opens a page for the current chat. The menu groups **Memory** and **Inspect prompt** above **Rename**, **Export** and **Delete chat**. **Chat settings → Chat history** offers **Recover interrupted work**. |
| Transcript | The transcript shows user messages on the right and character replies on the left. Both use Markdown. The latest reply shows its alternative number and **Regenerate**. The arrows select saved alternatives. The last arrow stops at the last reply. The arrows never start another request. |
| Message menu | The user can copy, edit, hide, show, rewind, regenerate, or fork. An edit preserves the original. A fork opens a new chat. Rewind explains which messages leave the active branch. |
| Composer | **Tools** opens the current tool list. The empty composer shows **Continue** after a greeting or reply. Text changes the button to **Send**. The button shows **Stop** during generation. The slash menu includes **Continue**, **Write as me**, memory and prompt inspection. The pencil button runs **Write as me**. |
| Media | **Image** and **Video** open separate forms above the composer toolbar. The paperclip attaches an image. The app keeps the chat draft. **Generate prompt** fills the editable scene description. **Reference image** selects a portrait, an upload or a previous image. The video form uses **Motion and camera**. **Regenerate** reopens the form with the saved prompt and model. The new result stays on the same message. The message shows the job status, elapsed time and **Cancel**. A progress bar shows the percentage if the provider sends one. Otherwise, the bar shows activity. |
| Activity | The summary counts steps. The expanded view counts updates. Each reasoning block or tool call forms one step. Only a pending decision expands automatically. A user who scrolls up keeps the same reading position. **Latest reply** returns to the end. |

**Write as me** puts text in the composer for review. It never sends the text.
If the composer contains a draft, the user chooses whether to replace it.
**Continue** selects the longer reply and retains the original. Enter in the empty message box does nothing.
The delete dialog names the chat and offers an export first.

## Skills and MCP

![The Tools panel lists skill descriptions and MCP server status beside the active chat.](assets/web-tools.svg)

**Tools** opens the list in one click. The transcript stays in place.
The panel shows what the current chat can use. **Manage skills and servers** opens the matching app settings.
Both locations use the same details view. The title identifies the scope.

| Item | What the user sees | What the user can do |
| --- | --- | --- |
| Tool approval | The current rule shows **Ask every time**, **Ask for selected tools**, or **No prompts**. | The user reviews the exact tool names before applying the rule. The rule controls confirmation. It grants no new capabilities. |
| Skills | Each row shows a name and description. Details show the source folder label. | The user can refresh the catalog and review instructions. Large catalogs include a search field. Settings lists the approved folders in priority order. |
| MCP servers | Each row shows the server name, transport, tool count and last test result. **Off**, **Untested** and **Test failed** have text labels. | The user can inspect tools, test a connection and turn an approved server on or off. A test shows the time and any safe error. A past test does not imply a live connection. |
| Web access | The panel distinguishes web fetch from provider search. | The user can change the approval rules for these tools. |

The skill catalog gives the model short descriptions. The model calls `read_skill` when it needs instructions.
The UI shows the skill name and the requested file in the activity row.
The first matching folder supplies a duplicate name. An empty list offers **Manage skill folders**.
The current library lacks individual character skill switches. The UI omits those switches.

The MCP detail view shows the server, operation, input schema and effective tool name.
**Test connection** lists tools without calling them. The app explains when a test starts a local process.
A failed server can block plugin activation. The user can still open settings, disable that server and retry.
Use **Apply defaults** if the saved chat requires a new configuration revision.

## Decisions and recovery

![The left panel previews a model change. The narrow chat on the right requests permission for one call.](assets/web-panels.svg)

- **Permission.** The request shows the operation, destination and safe arguments. **Allow once** and **Deny** apply to one call. The app never preselects permission. Stop cancels the run.
- **Several calls.** The app shows the number of pending calls. It presents the oldest first. Each decision names its target. Another tab can resolve a request. The panel then moves to the next request.
- **Lost connection.** The app shows “The connection stopped. The app will check the saved reply.” The app keeps the draft. It disables a second send until it knows the outcome.
- **Partial reply.** The user can inspect retained text. The app offers **Keep partial reply** only when the library permits acceptance. A retry requires a separate action.
- **Conflict.** The daemon rejects stale changes. **Refresh** reloads the branch and keeps unsent text. The user decides whether to send again.
- **Unavailable configuration.** The app shows the error. Use **Inspect chat revisions** to read the saved configuration. The app never switches providers silently.

## Settings

**App settings** at the foot of the left column manages app configuration.
**Chat settings** in the header manages one chat.
Each settings group has an icon and a summary. Select a group to open its form.
Search filters the app settings. The prompt editor also accepts configuration keys.
The app shows validation errors beside the form.

| Group | App settings | Chat settings |
| --- | --- | --- |
| Providers and models | Profiles, endpoint, key replacement, discovery, capabilities, routing, sampling, reasoning, cache, system message handling and token limits | Provider, model and limits for the next reply |
| Media | Default image and video profiles, providers and model IDs | Image and video profiles for this chat |
| Prompt | History, context, output, lore and example budgets, instructions, roles, note and depth, prefill, ordered blocks and SillyTavern preset import | Current values, preview of omissions and explicit adoption of defaults |
| Memory | Summary and retrieval defaults | Coverage, branch summary, chat facts, updates, settings, restore and indexing |
| Identity and worldbooks | The library holds reusable records. | Character, persona, ordered worldbooks and compatibility warnings |
| Agent and tools | Step and token limits, truncated reply retries, approvals, skill folders and MCP servers | Effective values, allowed plugin overrides and reset to inherited values |
| Plugins | Installed plugins, services, bindings, grants and declared commands | Enabled plugins, overrides and the saved composition |
| Appearance | Transcript text size and message spacing | The chat inherits the appearance. |

**Save defaults** changes future chats. **Apply to this chat** changes one chat.
The model preview shows the current and proposed models. The user can compare prompt options.
The memory editor shows coverage and keeps facts in the selected chat. The user can copy previous shared facts.
The export dialog explains that the session export omits memory and session settings.

## Layout and appearance

- The transcript and composer share a maximum width of 780 px.
- Sidebar pages replace the chat view. They keep the current draft.
- A 405 px panel shows chat actions and composer tools. It replaces the navigation column when the window cannot fit both.
- At 960 px or less, a menu holds the navigation. At 800 px or less, settings use the full window.
- The transcript uses Georgia at 19 px by default. Controls use the system font at 15–16 px.
- Enter sends a message. Shift+Enter adds a line. Text composition suspends the Enter shortcut.
- Escape closes the top panel. Keyboard users can reach message actions without a pointer.
- A status region announces completed replies and pending decisions. It skips token updates.

The [delivery plan](web.md#delivery-plan) identifies the automated tests.
