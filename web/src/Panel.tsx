import { useEffect, useState, useRef, type ReactNode } from "react"
import {
  ChevronDown,
  ChevronRight,
  ChevronLeft,
  X,
  BookOpen,
  Server,
  Plus,
  Download,
  ArrowUp,
  Settings2,
} from "lucide-react"
import {
  call,
  download,
  upload,
  type Home,
  type Chat,
  type Data,
  type Page,
  type Request,
  type Command,
  type Message,
} from "./client"
import { FailureMessage, Portrait, Prose } from "./App"

export type Screen = { title: string; data: Data }
type Props = {
  home: Home
  screen: Screen
  chat?: Chat
  page?: Page
  draft: string
  open: (title: string, data?: Data) => void
  close: (all?: boolean) => void
  refresh: (id?: string) => Promise<void>
  command: (cmd: Command, extra?: Partial<Request>, signal?: AbortSignal) => Promise<Data>
  act: (fn: () => Promise<unknown>) => Promise<void>
  action: (title: string) => void
  start: (mode: "regenerate", version?: number) => Promise<void>
  select: (at: string) => Promise<void>
  flash: (title: string) => void
  busy: boolean
  alert: ReactNode
  back: boolean
}
const example = {
  spec: "chara_card_v3",
  spec_version: "3.0",
  data: {
    name: "Mira",
    description: "{{char}} keeps a lighthouse on the coast. She knows every boat in the harbor.",
    personality: "Mira speaks softly. She asks pointed questions.",
    scenario: "{{user}} visits the harbor at night.",
    first_mes:
      "*Mira shields the match from the wind.*\n\n“The lighthouse keeper left his post three winters ago. Who lights the lamp every night?”",
    alternate_greetings: ["“Did you see the boat at the foot of the tower?”"],
    mes_example: "",
    creator_notes: "",
    system_prompt: "",
    post_history_instructions: "",
    tags: [],
    creator: "RustyTavern",
    character_version: "1",
    extensions: {},
  },
}
const entryCount = (n: number) => (n === 1 ? "1 entry" : n + " entries")
const pretty = (v: unknown) => (typeof v === "string" ? v : JSON.stringify(v, null, 2))
const json = (v: unknown) => JSON.stringify(v ?? {}, null, 2)
const lines = (v: string) =>
  v
    .split("\n")
    .map((x) => x.trim())
    .filter(Boolean)

function ModelInput({
  label,
  current,
  options,
  choose,
}: {
  label: string
  current: string
  options: string[]
  choose: (id: string) => void
}) {
  const [query, search] = useState<string | null>(null)
  const [index, highlight] = useState(0)
  const input = useRef<HTMLInputElement>(null)
  const list = useRef<HTMLDivElement>(null)
  const matches = options.filter((id) => id.toLowerCase().includes(query?.trim().toLowerCase() ?? ""))
  const active = matches[index]
  useEffect(() => {
    if (query !== null) list.current?.children[index]?.scrollIntoView({ block: "nearest" })
  }, [index, query])
  function select(id: string) {
    choose(id)
    input.current?.blur()
  }
  return (
    <div className="model-picker">
      <label>
        {label}
        <input
          ref={input}
          role="combobox"
          autoComplete="off"
          aria-autocomplete="list"
          aria-expanded={query !== null}
          aria-controls={query !== null ? "model-options" : undefined}
          aria-activedescendant={query !== null && active ? "model-" + index : undefined}
          value={query ?? current}
          placeholder="Search models"
          onFocus={() => {
            search("")
            highlight(0)
          }}
          onBlur={() => search(null)}
          onChange={(e) => {
            search(e.target.value)
            highlight(0)
          }}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.stopPropagation()
              e.currentTarget.blur()
            } else if (e.key === "Enter") {
              e.preventDefault()
              if (active) select(active)
            } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
              e.preventDefault()
              highlight(
                Math.max(0, Math.min(matches.length - 1, index + (e.key === "ArrowDown" ? 1 : -1))),
              )
            }
          }}
        />
        <ChevronDown size={17} aria-hidden />
      </label>
      {query !== null && (
        <div role="listbox" aria-label={label} id="model-options" ref={list}>
          {matches.map((id, i) => (
            <button
              type="button"
              key={id}
              role="option"
              id={"model-" + i}
              tabIndex={-1}
              aria-selected={i === index}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => select(id)}
            >
              {id}
            </button>
          ))}
          {!matches.length && <small role="status">No model matches your search.</small>}
        </div>
      )}
    </div>
  )
}

export function Panel(p: Props) {
  const {
    home: h,
    chat: c,
    screen: { title, data },
    open,
    close,
    act,
    command,
    refresh,
    busy,
    flash,
  } = p
  const session = c?.id ?? "",
    providers = h.config.providers ?? {},
    names = Object.keys(providers)
  const [form, setForm] = useState<Data>({}),
    [more, setMore] = useState<Data>(),
    [result, setResult] = useState<unknown>()
  const [filter, setFilter] = useState(""),
    [file, setFile] = useState<File>(),
    [preview, setPreview] = useState<Data>()
  const root = useRef<HTMLElement>(null),
    abort = useRef<AbortController | null>(null)
  const provider =
    form.provider ??
    data.provider ??
    (title === "Model" ? c?.provider : undefined) ??
    h.config.default_provider ??
    names[0]
  const profile = providers[provider] ?? {}
  const card =
    data.character && ["Character", "Edit character", "Remove character"].includes(title)
      ? h.cards.find((v) => v.id === data.character)
      : (h.cards.find(
          (v) =>
            v.id ===
            (form.character ?? data.character ?? (title === "Identity" ? c?.character_id : undefined)),
        ) ?? h.cards[0])
  const included = h.books.find((b) => b.id === card?.embedded_book)
  const chatCard = h.cards.find((v) => v.id === c?.character_id)
  const chatName =
    c?.title || chatCard?.name || h.removed_cards?.find((v) => v.id === c?.character_id)?.name
  const persona = form.persona ?? data.persona ?? c?.persona_id ?? h.personas[0]?.id
  const [books, setBooks] = useState<string[]>(c?.worldbook_ids ?? [])
  const scope =
    title === "Manage tools" || title === "Agent defaults" || data.global || !session
      ? undefined
      : session
  const model =
    form.model ?? (title === "Model" && provider === c?.provider ? c?.model : profile.model) ?? ""
  const message: Message = data.message
  const at = message?.id
  const set = (k: string, v: unknown) => {
    if (
      ["Connect provider", "Provider options"].includes(title) &&
      ["kind", "endpoint", "api_key", "name"].includes(k)
    ) {
      setMore(undefined)
      if (k === "endpoint" && !form.manual) setForm((prev) => ({ ...prev, model: undefined }))
    }
    setForm((prev) => ({ ...prev, [k]: v }))
  }
  const matches = (text: string) => text.toLowerCase().includes(filter.toLowerCase())
  const search = (
    <input
      type="search"
      placeholder="Search"
      aria-label="Search"
      value={filter}
      onChange={(e) => setFilter(e.target.value)}
    />
  )
  useEffect(() => {
    if (result !== undefined)
      root.current?.querySelector(".result")?.scrollIntoView({ block: "nearest" })
  }, [result])
  useEffect(() => {
    root.current?.focus()
    if (["Tools", "Manage tools", "Agent defaults", "Tool approval"].includes(title))
      act(async () => setMore(await call("tools", { op: "list", session: scope })))
    if (title === "Edit character" && card)
      act(async () => {
        const r = await command({
          op: "card",
          command: { op: "inspect", character: card.id },
        })
        setMore(r.document.data)
      })
    if (title === "Memory")
      act(async () => setMore(await command({ op: "memory", command: { op: "show", session } })))
    if (title === "Overrides")
      act(async () =>
        setMore(
          await command({
            op: "session",
            command: { op: "settings", session },
          }),
        ),
      )
    return () => abort.current?.abort()
  }, [])
  function button(label: string, fn: () => Promise<unknown> | void, style = "line", icon?: ReactNode) {
    return (
      <button key={label} className={style} disabled={busy} onClick={() => act(async () => fn())}>
        {icon}
        {label}
        {style === "line" && <ChevronRight />}
      </button>
    )
  }
  function nav(label: string, info?: string, to = label, values: Data = {}, icon?: ReactNode) {
    return (
      <button key={values.character ?? label} className="line" onClick={() => open(to, values)}>
        {icon}
        <span>
          {label}
          {info && <small>{info}</small>}
        </span>
        <ChevronRight />
      </button>
    )
  }
  function menu(items: string[]) {
    return items.filter(matches).map((label) => nav(label))
  }
  function field(k: string, label: string, initial: unknown = "", type = "text", list?: string) {
    const value = form[k] ?? initial ?? ""
    return (
      <label key={k}>
        {label}
        {type === "area" ? (
          <textarea rows={4} value={String(value)} onChange={(e) => set(k, e.target.value)} />
        ) : (
          <input
            type={type}
            list={list}
            value={String(value)}
            autoComplete={type === "password" ? "new-password" : "off"}
            onChange={(e) => set(k, e.target.value)}
          />
        )}
      </label>
    )
  }
  function toggle(key: string, label: string, initial = false) {
    return (
      <label className="check">
        <input
          type="checkbox"
          checked={form[key] ?? initial}
          onChange={(e) => set(key, e.target.checked)}
        />
        {label}
      </label>
    )
  }
  function pick(
    k: string,
    label: string,
    items: string[],
    value: string,
    render?: (key: string) => string,
  ) {
    return (
      <label>
        {label}
        <select
          value={value}
          onChange={(e) => {
            const v = e.target.value
            set(k, v)
            if (k === "kind") {
              set("model", undefined)
              set("manual", false)
              set("endpoint", "")
              set("api_key", "")
            }
            if (k === "character") {
              set("greeting", "0")
              set("reduced", false)
            }
            if (k === "provider") {
              set("model", providers[v].model)
              set("catalog", undefined)
              set("manual", false)
              setMore(undefined)
              setResult(undefined)
            }
          }}
        >
          {items.map((item) => (
            <option key={item} value={item}>
              {render?.(item) ?? item}
            </option>
          ))}
        </select>
      </label>
    )
  }
  const catalog =
    form.catalog ??
    (profile.kind === "custom"
      ? profile.endpoint?.replace(/\/(chat\/completions|chat)\/?$/, "").replace(/\/$/, "") + "/models"
      : "")
  const providerField = pick("provider", "Provider", names, provider)
  async function discover(signal: AbortSignal) {
    try {
      const list = await command(
        {
          op: "model",
          command: {
            op: "discover",
            provider,
            endpoint: catalog || null,
            input: form.input || null,
            output: form.output || null,
            parameter: form.parameter || null,
          },
        },
        {},
        signal,
      )
      if (profile.kind === "gemini")
        for (const item of list.models) item.id = item.id.replace(/^models\//, "")
      if (!signal.aborted) setMore(list)
    } catch (error) {
      if (!signal.aborted)
        setMore({
          error: error instanceof Error ? error : Error("The model list is unavailable."),
        })
    }
  }
  useEffect(() => {
    if (!provider || !["Model", "Models", "Apply defaults", "New chat"].includes(title)) return
    const controller = new AbortController()
    abort.current = controller
    discover(controller.signal)
    return () => controller.abort()
  }, [provider, title])
  function modelPicker(label: string, current: string, ids?: string[]) {
    const options = [...new Set([current, ...(ids ?? [])].filter(Boolean))]
    return (
      <>
        {!more && label === "Model" && <small role="status">The app is loading models…</small>}
        {more?.error && (
          <div role="status">
            <FailureMessage error={more.error} />
            <small>You can still enter a model ID.</small>
          </div>
        )}
        {ids && (
          <small role="status">
            {label === "Default model" && "The connection works. "}
            {ids.length
              ? `${ids.length} advertised ${ids.length === 1 ? "model" : "models"}`
              : "The provider lists no models. Enter a model ID."}
          </small>
        )}
        {form.manual ? (
          field("model", label, current)
        ) : options.length ? (
          <ModelInput
            label={label}
            current={current}
            options={options}
            choose={(id) => set("model", id)}
          />
        ) : (
          !ids && <p>Test the connection to load models.</p>
        )}
        {toggle("manual", "Enter a model ID manually")}
      </>
    )
  }
  const modelField = () => (
    <>
      {modelPicker(
        "Model",
        model,
        more?.models?.map((m: Data) => m.id),
      )}
      {title !== "New chat" && (
        <>
          {more?.models?.some((m: Data) => m.id === model) && (
            <details>
              <summary>Model capabilities</summary>
              <pre>{pretty(more.models.find((m: Data) => m.id === model).advertised)}</pre>
            </details>
          )}
          <details>
            <summary>Discovery filters</summary>
            {field("catalog", "Catalog address", catalog)}
            {field("input", "Input type")}
            {field("output", "Output type")}
            {field("parameter", "Parameter")}
          </details>
          {button(
            "Discover models",
            async () => {
              abort.current?.abort()
              abort.current = new AbortController()
              await discover(abort.current.signal)
            },
            "outline",
          )}
        </>
      )}
    </>
  )
  async function done(text = "The app saved your changes.", id?: string) {
    await refresh(id)
    close(true)
    flash(text)
  }
  async function save(values: Data) {
    const r = await call("settings", { tag: h.tag, ...values })
    if (r.approval) {
      setResult(
        "Review this request in the local terminal within five minutes. Use the same home as the daemon.\n\nrtcli authorize " +
          r.approval,
      )
      return
    }
    await done()
  }
  async function inspect(cmd: Command) {
    setResult(await command(cmd))
  }
  async function change(cmd: Command) {
    await command(cmd)
    await done()
  }
  function inspectBtn(label: string, cmd: Command) {
    return button(label, () => inspect(cmd))
  }
  function fileInput(accept: string) {
    return (
      <label>
        File
        <input
          type="file"
          accept={accept}
          onChange={(e) => {
            setFile(e.target.files?.[0])
            setPreview(undefined)
          }}
        />
      </label>
    )
  }
  function selected() {
    if (!file) throw Error("Select a file first.")
    return file
  }
  const limits = title === "Model" ? c?.options : h.config.prompt
  const contextLimit = Math.min(profile.context_limit, limits?.context_limit ?? Infinity),
    outputLimit = Math.min(profile.output_limit, limits?.output_limit ?? Infinity)
  const modelConfig = () => ({
    provider,
    model,
    keep_prompt: title === "Model",
    context_limit: Number(form.context_limit || contextLimit),
    output_limit: Number(form.output_limit || outputLimit),
  })
  const startNext = async (character: string) => {
    await refresh()
    if (!names.length) open("Connect provider")
    else if (!h.personas.length) open("Create persona", { character })
    else open("New chat", { character })
  }
  async function override(reset: boolean) {
    const key = form.key ?? "plugins.enabled",
      value = form.value ?? "[]"
    if (key !== "plugins.enabled" && key !== "plugins.agent" && !key.startsWith("plugins.agent.")) {
      return save({
        authorize: {
          kind: "override",
          session,
          key,
          value: reset ? undefined : value,
          title: c?.title,
          version: c?.version,
        },
      })
    }
    await change({
      op: "session",
      command: reset ? { op: "unset", session, key } : { op: "set", session, key, value },
    })
  }
  const plugin = data.plugin
  function content(): ReactNode {
    switch (title) {
      case "App settings":
        return (
          <>
            <p>These settings apply to the app. New chats use the defaults.</p>
            {search}
            {menu([
              "Providers",
              "Prompt and memory",
              "Agent defaults",
              "Manage tools",
              "Plugins",
              "Appearance",
              "Configuration",
              "Help",
            ])}
          </>
        )
      case "Help":
        return (
          <>
            <p>
              Enter sends a message. Shift+Enter adds a line. Type / to find an action. Escape closes
              this panel.
            </p>
            <p>
              The daemon saves chats and settings on this computer. The selected provider receives your
              prompt.
            </p>
          </>
        )
      case "Chat actions":
        return (
          <>
            {[
              "Continue",
              "Write as me",
              "Regenerate",
              "Memory",
              "Inspect prompt",
              "Export",
              "Rename",
              "Delete chat",
            ].map((v) => (
              <button className="line" key={v} onClick={() => p.action(v)}>
                {v}
                <ChevronRight />
              </button>
            ))}
            {button("Recover interrupted work", () =>
              change({ op: "session", command: { op: "recover", session } }),
            )}
          </>
        )
      case "Chat settings":
        return (
          <>
            <p>
              {chatName} · Revision {c?.revision ?? "—"}
            </p>
            {nav("Model", c?.model)}
            {menu([
              "Identity",
              "Worldbooks",
              "Memory",
              "Tools",
              "Overrides",
              "Inspect prompt",
              "Apply defaults",
              "Export",
            ])}
            {inspectBtn("Inspect chat revisions", {
              op: "session",
              command: { op: "show", session },
            })}
          </>
        )
      case "Connect provider":
      case "Provider options": {
        const old = providers[data.provider] ?? {}
        const root = "https://api.openuncensored.com/v1"
        const previous = old.kind === "custom" && old.endpoint === root ? "openuncensored" : old.kind
        const kind = form.kind ?? previous ?? "openai"
        const models: Record<string, string> = {
          openai: "gpt-4.1-mini",
          anthropic: "claude-sonnet-4-5",
          gemini: "gemini-2.5-flash",
          openrouter: "openai/gpt-4.1-mini",
          openuncensored: "",
          custom: "",
        }
        let defaultName = kind
        for (let n = 2; names.includes(defaultName); n++) defaultName = kind + "-" + n
        const name = (form.name ?? data.provider ?? defaultName) as string
        const endpoint = kind === "openuncensored" ? root : (form.endpoint ?? old.endpoint ?? "").trim()
        const suggested = previous === kind ? old.model : models[kind]
        const ids: string[] | undefined = more?.models
        const selectedModel = form.model ?? suggested
        async function submit(test: boolean) {
          if (!name.trim()) throw Error("Enter a profile name.")
          if (name !== data.provider && names.includes(name))
            throw Error("This profile already exists. Choose another name or edit the profile.")
          if (kind === "custom" && !endpoint) throw Error("Enter an endpoint for the local model.")
          if (!test && !selectedModel.trim()) throw Error("Enter a model ID or test the connection.")
          return command({
            op: "config",
            command: {
              op: "provider",
              test,
              name,
              model: selectedModel.trim(),
              kind,
              endpoint: endpoint || null,
              api_key: form.api_key || null,
              context_limit: Number(form.context_limit ?? old.context_limit ?? 131072),
              output_limit: Number(form.output_limit ?? old.output_limit ?? 8192),
              parameters: form.parameters ?? json(old.parameters),
              routing:
                form.routing === undefined
                  ? old.routing
                    ? json(old.routing)
                    : null
                  : form.routing || null,
              merge_system_messages: form.merge ?? old.merge_system_messages,
            },
          })
        }
        return (
          <>
            {pick("kind", "Provider type", Object.keys(models), kind, (id) =>
              id === "openuncensored" ? "OpenUncensored" : id,
            )}
            {field("name", "Profile name", name)}
            {kind === "openuncensored" ? (
              <small>{root}</small>
            ) : (
              field("endpoint", kind === "custom" ? "Endpoint" : "Endpoint (optional)", old.endpoint)
            )}
            {field(
              "api_key",
              old.configured ? "Replace key (blank keeps the current key)" : "API key",
              "",
              "password",
            )}
            {button(
              "Test connection",
              async () => {
                setMore(undefined)
                const list = await submit(true)
                if (kind === "gemini")
                  list.models = list.models.map((id: string) => id.replace(/^models\//, ""))
                setMore(list)
                if (!list.models.length) set("manual", true)
                if (
                  list.models.length &&
                  !form.manual &&
                  (!old.model || kind !== previous || endpoint !== (old.endpoint ?? "")) &&
                  !list.models.includes(selectedModel)
                )
                  set("model", list.models[0])
              },
              "outline",
            )}
            {modelPicker("Default model", selectedModel, ids)}
            <details>
              <summary>Limits and generation options</summary>
              {field("context_limit", "Context limit", old.context_limit ?? 131072, "number")}
              {field("output_limit", "Output limit", old.output_limit ?? 8192, "number")}
              {field("parameters", "Sampling, reasoning and cache (JSON)", json(old.parameters), "area")}
              {field(
                "routing",
                "OpenRouter routing (JSON)",
                old.routing ? json(old.routing) : "",
                "area",
              )}
              {toggle("merge", "Merge system messages", old.merge_system_messages)}
            </details>
            {button(
              "Save provider",
              async () => {
                await submit(false)
                await refresh()
                if (!h.cards.length) open("Characters")
                else if (!h.personas.length) open("Create persona")
                else if (!c && !h.sessions.length) open("New chat")
                else {
                  close(true)
                  flash("The app saved the provider.")
                }
              },
              "primary",
            )}
          </>
        )
      }
      case "Providers":
        return (
          <>
            {nav("Connect provider", undefined, "Connect provider", {}, <Plus />)}
            {names.map((n) => nav(n, providers[n].model, "Provider options", { provider: n }))}
            {names.length > 0 && (
              <>
                {nav("Default model", h.config.default_provider, "Models")}
                {inspectBtn("Adapter capabilities", {
                  op: "config",
                  command: { op: "capabilities" },
                })}
              </>
            )}
          </>
        )
      case "Models":
      case "Model":
      case "Apply defaults": {
        if (!names.length) return nav("Connect provider")
        const global = title === "Models"
        return (
          <>
            <p>{global ? "New chats use these defaults." : "This change affects only the open chat."}</p>
            {providerField}
            {modelField()}
            {!global && (
              <>
                <details>
                  <summary>Token limits</summary>
                  {field("context_limit", "Context limit", contextLimit, "number")}
                  {field("output_limit", "Output limit", outputLimit, "number")}
                </details>
                <h3>Change for the next reply</h3>
                <p>
                  {c?.model} → <strong>{model}</strong>
                </p>
                <p>
                  The chat keeps earlier replies. The server applies the current plugins.{" "}
                  {title === "Model"
                    ? "The chat keeps its prompt settings."
                    : "The chat adopts the prompt defaults."}
                </p>
                <details>
                  <summary>Compare prompt settings</summary>
                  <pre>{pretty({ current: c?.options, defaults: h.config.prompt })}</pre>
                </details>
              </>
            )}
            {button(
              global ? "Save defaults" : "Apply to this chat",
              async () => {
                if (global) {
                  await command({
                    op: "model",
                    command: { op: "select", provider, model },
                  })
                  const fresh = await call<Home>("bootstrap")
                  await call("settings", {
                    tag: fresh.tag,
                    default_provider: provider,
                  })
                } else
                  await command({
                    op: "session",
                    command: { op: "configure", session, ...modelConfig() },
                  })
                await done()
              },
              "primary",
            )}
            {global && (
              <>
                {nav("Providers", names.join(", "))}
                {nav("Connect provider", undefined, "Connect provider", {}, <Plus />)}
              </>
            )}
          </>
        )
      }
      case "Characters":
        return (
          <>
            {nav(
              "Import character",
              "PNG, JSON, CHARX or web address",
              "Import character",
              {},
              <Plus />,
            )}
            {!h.cards.length &&
              button(
                "Try Mira, the lighthouse keeper",
                async () => {
                  const r = await command(
                    { op: "card", command: { op: "import" } },
                    { upload: await upload(new Blob([json(example)])) },
                  )
                  await startNext(r.id)
                },
                "outline",
              )}
            {search}
            {h.cards
              .filter((v) => matches(v.name))
              .map((v) =>
                nav(
                  v.name,
                  h.cards.some((other) => other.id !== v.id && other.name === v.name)
                    ? v.id
                    : v.description?.slice(0, 85),
                  "Character",
                  { character: v.id },
                  <Portrait name={v.name} card={v} />,
                ),
              )}
          </>
        )
      case "Import character": {
        const remote = !!form.url
        const source = form.source ?? "chub"
        return (
          <>
            {fileInput(".json,.png,.charx,.jpg,.jpeg")}
            <h3>Or use a card source</h3>
            {pick("source", "Source", ["chub", "risurealm"], source)}
            {field("url", "Card address")}
            {button(
              "Preview",
              async () => {
                if (remote) {
                  const r = await command({
                    op: "card",
                    command: {
                      op: "fetch",
                      url: form.url,
                      source,
                      preview: true,
                    },
                  })
                  setPreview({ ...r.document.data, url: form.url, source })
                } else {
                  const bytes = await upload(selected())
                  setPreview({
                    ...(await call("tools", { op: "preview", upload: bytes })),
                    bytes,
                  })
                }
              },
              "outline",
            )}
            {preview && (
              <>
                <h3>{preview.name}</h3>
                <Prose text={preview.description} />
                {preview.reduced && <p>This card needs reduced compatibility.</p>}
                {button(
                  "Import character",
                  async () => {
                    const r = preview.bytes
                      ? await command(
                          { op: "card", command: { op: "import" } },
                          { upload: preview.bytes },
                        )
                      : await command({
                          op: "card",
                          command: {
                            op: "fetch",
                            url: preview.url,
                            source: preview.source,
                          },
                        })
                    await startNext(r.id)
                  },
                  "primary",
                )}
              </>
            )}
          </>
        )
      }
      case "Edit character":
        return (
          card &&
          more && (
            <>
              {field("name", "Character name", more.name)}
              {field("description", "Description", more.description, "area")}
              {field("personality", "Personality", more.personality, "area")}
              {field("scenario", "Scenario", more.scenario, "area")}
              {field("first_mes", "First greeting", more.first_mes, "area")}
              <details>
                <summary>Examples and instructions</summary>
                {field("mes_example", "Example dialogue", more.mes_example, "area")}
                {field("system_prompt", "System prompt", more.system_prompt, "area")}
                {field(
                  "post_history_instructions",
                  "Post-history instructions",
                  more.post_history_instructions,
                  "area",
                )}
              </details>
              <p>New chats use these changes. Existing chats keep the original card.</p>
              {button(
                "Save changes",
                async () => {
                  if (!(form.name ?? more.name).trim()) throw Error("Enter a character name.")
                  if (Object.keys(form).length) {
                    await command(
                      {
                        op: "card",
                        command: { op: "update", character: card.id },
                      },
                      {
                        upload: await upload(new Blob([json({ data: form })])),
                      },
                    )
                  }
                  await done("The app saved the character.")
                },
                "primary",
              )}
            </>
          )
        )
      case "Remove character":
        return (
          card && (
            <>
              <h3>{card.name}</h3>
              <small>{card.id}</small>
              <p>The app removes this card from your library. Only existing chats keep a copy.</p>
              {button(
                "Confirm removal",
                async () => {
                  await command({
                    op: "card",
                    command: { op: "remove", character: card.id },
                  })
                  await done("The app removed the character.")
                },
                "danger",
              )}
              {button("Cancel", () => close(), "outline")}
            </>
          )
        )
      case "Character":
        return (
          card && (
            <>
              <Portrait name={card.name} card={card} />
              <h3>{card.name}</h3>
              {button("New chat", () => startNext(card.id), "primary")}
              {nav("Edit character", undefined, "Edit character", {
                character: card.id,
              })}
              {button(
                "Remove character",
                () => open("Remove character", { character: card.id }),
                "danger",
              )}
              {included &&
                nav(
                  "Worldbook library",
                  (included.name || card.name) + " · " + entryCount(included.count),
                )}
              <Prose text={card.description} />
              {inspectBtn("Inspect card", {
                op: "card",
                command: { op: "inspect", character: card.id },
              })}
              {toggle("normalized", "Export normalized JSON")}
              {field("patch", "Optional JSON merge patch", "", "area")}
              {button(
                "Export card",
                async () =>
                  download(
                    await command(
                      {
                        op: "card",
                        command: {
                          op: "export",
                          character: card.id,
                          normalized: form.normalized,
                        },
                      },
                      {
                        upload: form.patch ? await upload(new Blob([form.patch])) : undefined,
                      },
                    ),
                    card.name + (form.normalized ? ".json" : "." + card.format.toLowerCase()),
                  ),
                "outline",
                <Download />,
              )}
              <details>
                <summary>Embedded asset</summary>
                {field("uri", "Asset URI")}
                {button("Download asset", async () =>
                  download(
                    await command({
                      op: "card",
                      command: {
                        op: "asset",
                        character: card.id,
                        uri: form.uri,
                      },
                    }),
                    "asset",
                  ),
                )}
              </details>
            </>
          )
        )
      case "Library":
        return (
          <>
            {nav("Create persona")}
            {h.personas.map((v) => nav(v.name, v.description, "Persona", { persona: v.id }))}
            {nav("Worldbook library", h.books.length === 1 ? "1 book" : h.books.length + " books")}
          </>
        )
      case "Persona":
        return (
          <>
            <p>{h.personas.find((v) => v.id === data.persona)?.description}</p>
            {button(
              "Export persona",
              async () =>
                download(
                  await command({
                    op: "persona",
                    command: { op: "export", persona: data.persona },
                  }),
                  "persona.json",
                ),
              "outline",
            )}
            {inspectBtn("Inspect persona", {
              op: "persona",
              command: { op: "show", persona: data.persona },
            })}
          </>
        )
      case "Create persona":
        return (
          <>
            {field("name", "Your name")}
            {field("description", "Description", "", "area")}
            {button(
              "Create persona",
              async () => {
                const r = await command({
                  op: "persona",
                  command: {
                    op: "create",
                    name: form.name,
                    description: form.description,
                  },
                })
                await refresh()
                if (names.length && card) open("New chat", { character: card.id, persona: r.id })
                else close(true)
              },
              "primary",
            )}
          </>
        )
      case "New chat":
      case "Identity": {
        if (!card) return nav("Characters")
        if (!h.personas.length) return nav("Create persona")
        if (!names.length) return nav("Connect provider")
        const greetings = [card.first_mes, ...(card.alternates ?? [])]
        const greeting = Number(form.greeting ?? 0)
        return (
          <>
            {pick(
              "character",
              "Character",
              h.cards.map((v) => v.id),
              card.id,
              (key) => h.cards.find((v) => v.id === key)!.name,
            )}
            {pick(
              "persona",
              "You play",
              h.personas.map((v) => v.id),
              persona,
              (key) => h.personas.find((v) => v.id === key)!.name,
            )}
            {included && (
              <small>
                {card.name} includes {entryCount(included.count)} from{" "}
                {included.name || "the character worldbook"}.
              </small>
            )}
            {title === "New chat" && (
              <>
                {providerField}
                {modelField()}
                <div className="row">
                  <h3>
                    Greeting {greeting + 1} of {greetings.length}
                  </h3>
                  <div>
                    <button
                      className="icon"
                      aria-label="Previous greeting"
                      disabled={!greeting}
                      onClick={() => set("greeting", greeting - 1)}
                    >
                      <ChevronLeft />
                    </button>
                    <button
                      className="icon"
                      aria-label="Next greeting"
                      disabled={greeting >= greetings.length - 1}
                      onClick={() => set("greeting", greeting + 1)}
                    >
                      <ChevronRight />
                    </button>
                  </div>
                </div>
                <blockquote>
                  <Prose text={greetings[greeting] || "This character has no greeting."} />
                </blockquote>
              </>
            )}
            {!!card.diagnostics?.length && (
              <details>
                <summary>Card diagnostics ({card.diagnostics.length})</summary>
                <pre>{pretty(card.diagnostics)}</pre>
              </details>
            )}
            {card.diagnostics?.some((d) => d.severity === "unsupported") && (
              <p>
                This card uses unsupported rules. Review the diagnostics before you allow reduced
                compatibility.
              </p>
            )}
            {toggle("reduced", "Allow reduced compatibility")}
            {button(
              title === "New chat" ? "Start chat" : "Apply to this chat",
              async () => {
                const fields = {
                  character: card.id,
                  persona,
                  accept_reduced: !!form.reduced,
                }
                const r = await command({
                  op: "session",
                  command:
                    title === "New chat"
                      ? { op: "new", ...fields, provider, model, greeting }
                      : { op: "rebind", ...fields, session },
                })
                await done(
                  title === "New chat" ? "The chat is ready." : "The chat uses the new identity.",
                  r.id,
                )
              },
              "primary",
            )}
          </>
        )
      }
      case "Worldbook library":
      case "Worldbooks":
        return (
          <>
            {fileInput(".json")}
            {button(
              "Import worldbook",
              async () => {
                await command(
                  { op: "worldbook", command: { op: "import" } },
                  { upload: await upload(selected()) },
                )
                await refresh()
                flash("The app imported the worldbook.")
              },
              "outline",
            )}
            {h.books
              .slice()
              .sort((a, b) => (books.indexOf(a.id) + 1 || 999) - (books.indexOf(b.id) + 1 || 999))
              .map((b) => (
                <div className="row" key={b.id}>
                  {title === "Worldbooks" && (
                    <input
                      aria-label={"Use " + b.name}
                      type="checkbox"
                      disabled={chatCard?.embedded_book === b.id}
                      checked={chatCard?.embedded_book === b.id || books.includes(b.id)}
                      onChange={(e) =>
                        setBooks(e.target.checked ? [...books, b.id] : books.filter((x) => x !== b.id))
                      }
                    />
                  )}
                  <button
                    className="line"
                    onClick={() =>
                      act(() =>
                        inspect({
                          op: "worldbook",
                          command: { op: "inspect", worldbook: b.id },
                        }),
                      )
                    }
                  >
                    <span>
                      {b.name ?? b.id}
                      <small>
                        {entryCount(b.count)}
                        {title === "Worldbooks" &&
                          chatCard?.embedded_book === b.id &&
                          " · Included with " + chatCard.name}
                      </small>
                    </span>
                    <ChevronRight />
                  </button>
                  {books.indexOf(b.id) > 0 && (
                    <button
                      className="icon"
                      aria-label="Move up"
                      onClick={() => {
                        const list = books.slice(),
                          i = list.indexOf(b.id)
                        list.splice(i, 1)
                        list.splice(i - 1, 0, b.id)
                        setBooks(list)
                      }}
                    >
                      <ArrowUp />
                    </button>
                  )}
                  <button
                    className="icon"
                    aria-label="Export worldbook"
                    onClick={() =>
                      act(async () =>
                        download(
                          await command({
                            op: "worldbook",
                            command: { op: "export", worldbook: b.id },
                          }),
                          "worldbook.json",
                        ),
                      )
                    }
                  >
                    <Download />
                  </button>
                </div>
              ))}
            {title === "Worldbooks" &&
              button(
                "Apply to this chat",
                () =>
                  change({
                    op: "worldbook",
                    command: { op: "bind", session, books },
                  }),
                "primary",
              )}
          </>
        )
      case "Media": {
        const media = h.config.media
        if (!media) {
          const router = names.find((n) => providers[n].kind === "openrouter")
          return router ? (
            <>
              <p>
                Images and videos are optional. Each request can incur a charge.
                Automatic generation stays off.
              </p>
              {pick("only", "Output", ["", "image", "video"], form.only ?? "", (s) =>
                s === "image" ? "Images only" : s === "video" ? "Videos only" : "Images and videos",
              )}
              {button(
                "Set up OpenRouter",
                () => change({
                  op: "media",
                  command: { op: "setup", provider: router, only: form.only || undefined },
                }),
                "primary",
              )}
            </>
          ) : (
            <p>Connect OpenRouter or add media profiles to config.toml.</p>
          )
        }
        const outputs = ["image", "video"].filter((kind) =>
          Object.values<Data>(media.profiles).some((p) => p.modality === kind),
        )
        if (!outputs.length) return <p>Add a media profile to config.toml to enable generation.</p>
        const kind = form.kind ?? outputs[0]
        const profiles = Object.keys(media.profiles).filter(
          (n) => media.profiles[n].modality === kind,
        )
        const sources = new Map([
          ["", "Character default"],
          ["portrait", "Character portrait"],
        ])
        for (const m of p.page?.messages ?? []) {
          for (const j of m.media ?? []) {
            if (j.asset && j.modality === "image") {
              const model = j.model?.split("/").pop() || "Upload"
              sources.set(j.id, `Image ${sources.size - 1} · ${model}`)
            }
          }
        }
        const profile = form[kind] || undefined
        const cmd = {
          op: "generate" as const,
          session,
          kind,
          profile,
          message: at,
          prompt: form.prompt || undefined,
          negative: form.negative || undefined,
          style: form.style || undefined,
          source: form.source || undefined,
          seed: form.seed ? Number(form.seed) : undefined,
        }
        return (
          <>
            {pick("kind", "Output", outputs, kind, (s) =>
              s === "image" ? "Image" : "Video",
            )}
            {pick(kind, "Profile", ["", ...profiles], profile ?? "", (s) =>
              s ? s + " · " + media.profiles[s].model : "Session default",
            )}
            {field("prompt", "What should the scene show?", "", "area")}
            <small>
              The request takes priority. The provider receives the current scene, recent messages
              and memory.
              {media.prompt_craft?.enabled && " The chat model rewrites the prompt after review."}
            </small>
            {pick(
              "source",
              "Reference image",
              [...sources.keys()],
              form.source ?? "",
              (s) => sources.get(s) ?? s,
            )}
            {Object.keys(media.styles).length > 0 &&
              pick(
                "style",
                "Style",
                ["", ...Object.keys(media.styles)],
                form.style ?? "",
                (s) => s || "Default",
              )}
            {field("negative", "Avoid")}
            {field("seed", "Seed", "", "number")}
            {button("Review prompt", async () => {
              const job = await command({ op: "media", command: { ...cmd, preview: true } })
              setResult([
                job.model,
                job.source && "Reference · " + (sources.get(job.source) ?? job.source),
                job.prompt,
                job.negative_prompt && "Avoid " + job.negative_prompt,
              ].filter(Boolean).join("\n\n"))
            })}
            {button(
              "Generate " + kind,
              async () => {
                await command({ op: "media", command: cmd })
                await done("The media job is in the queue.")
              },
              "primary",
            )}
            <label>
              Attach an image
              <input
                type="file"
                accept="image/png,image/webp,image/jpeg,image/gif"
                onChange={(e) => setFile(e.target.files?.[0])}
              />
            </label>
            {file &&
              button("Attach image", async () => {
                await command(
                  { op: "media", command: { op: "import", session, message: at } },
                  { upload: await upload(file) },
                )
                await done("The image is in the chat.")
              })}
          </>
        )
      }
      case "Message":
        return (
          <>
            {nav("Illustrate this message", undefined, "Media", { message })}
            {field("text", "Message", message.text, "area")}
            {button(
              "Save as an alternative",
              () =>
                change({
                  op: "session",
                  command: {
                    op: "edit",
                    session,
                    at,
                    input: { message: form.text ?? message.text },
                  },
                }),
              "primary",
            )}
            {button("Copy", async () => {
              await navigator.clipboard.writeText(message.text)
              flash("The clipboard contains the message.")
            })}
            {message.alternatives.map((a: string, i: number) =>
              button("Alternative " + (i + 1) + (a === at ? " · Current" : ""), async () => {
                await p.select(a)
                close(true)
              }),
            )}
            {message.role === "assistant" &&
              message.parent_id &&
              button("Regenerate this reply", async () => {
                if (at === c?.head) return p.start("regenerate")
                const target = await command({
                  op: "session",
                  command: { op: "branch", session, at: message.parent_id },
                })
                await p.start("regenerate", target.version)
              })}
            {button("Rewind to here", async () => {
              if (
                confirm("Later messages will leave this branch. The app keeps them as alternatives.")
              ) {
                await p.select(at)
                close(true)
              }
            })}
            {button("Branch into a new chat", async () => {
              const r = await command({
                op: "session",
                command: { op: "fork", session, at },
              })
              await done("The app created a branch.", r.id)
            })}
            {button(c?.hidden.includes(at) ? "Show in prompt" : "Hide from prompt", () =>
              change({
                op: "session",
                command: {
                  op: "hide",
                  session,
                  at,
                  show: c?.hidden.includes(at),
                },
              }),
            )}
          </>
        )
      case "Rename":
        return (
          <>
            {field("title", "Chat title", c?.title)}
            {button(
              "Rename",
              () =>
                change({
                  op: "session",
                  command: {
                    op: "rename",
                    session,
                    title: form.title ?? c?.title ?? "",
                  },
                }),
              "primary",
            )}
          </>
        )
      case "Delete chat":
        return (
          <>
            <p>The app will delete “{chatName}” and every branch in this chat.</p>
            {nav("Export")}
            {button(
              "Delete permanently",
              async () => {
                await command({
                  op: "session",
                  command: { op: "delete", session },
                })
                await done(
                  "The app deleted the chat.",
                  h.sessions.find((x) => x.id !== session)?.id ?? "",
                )
              },
              "danger",
            )}
          </>
        )
      case "Export":
        return (
          <>
            <p>The export includes all branches. It omits memory and session settings.</p>
            {toggle("traces", "Include prompt traces")}
            {button(
              "Export chat",
              async () =>
                download(
                  await command({
                    op: "session",
                    command: {
                      op: "export",
                      session,
                      include_traces: form.traces,
                    },
                  }),
                  "chat.json",
                ),
              "primary",
              <Download />,
            )}
          </>
        )
      case "Inspect prompt":
        return (
          <>
            {field("text", "Message", p.draft, "area")}
            {toggle("request", "Show the full request")}
            {inspectBtn("Inspect prompt", {
              op: "prompt",
              command: {
                op: "inspect",
                session,
                input: { message: form.text ?? p.draft },
                request: form.request,
              },
            })}
            {field("generation", "Generation ID", p.page?.last?.id)}
            {inspectBtn("Replay offline", {
              op: "prompt",
              command: {
                op: "replay",
                generation: form.generation ?? p.page?.last?.id,
              },
            })}
          </>
        )
      case "Memory":
        return (
          more && (
            <>
              <p>
                The summary covers {more.total - more.pending} of {more.total} messages.
              </p>
              {field("summary", "Summary of this branch", more.memory.summary, "area")}
              {field("facts", "Shared facts · One per line", more.memory.facts.join("\n"), "area")}
              <small>Chats with this character and persona share these facts.</small>
              {button(
                "Save memory",
                () =>
                  change({
                    op: "memory",
                    command: {
                      op: "edit",
                      session,
                      summary: form.summary,
                      facts: form.facts,
                    },
                  }),
                "primary",
              )}
              {toggle("due", "Only update when due")}
              {button("Update with the model", async () => {
                abort.current = new AbortController()
                await command(
                  {
                    op: "memory",
                    command: { op: "update", session, if_due: form.due },
                  },
                  {},
                  abort.current.signal,
                )
                await done()
              })}
              {busy && <button onClick={() => abort.current?.abort()}>Cancel update</button>}
            </>
          )
        )
      case "Prompt and memory": {
        const prompt = h.config.prompt,
          fields = [
            "history_limit",
            "memory_interval",
            "context_limit",
            "output_limit",
            "protocol_margin",
            "lore_budget",
            "example_budget",
            "note_depth",
          ]
        const labels = [
          "History limit",
          "Memory interval",
          "Context limit",
          "Output limit",
          "Protocol margin",
          "Lore budget",
          "Example budget",
          "Note depth",
        ]
        const textKeys = ["main_instruction", "post_history_instruction", "note", "prefill"]
        const roles = ["note_role", "post_history_role"]
        return (
          <>
            {search}
            {fields.map(
              (k, i) =>
                matches(k + " " + labels[i]) &&
                field(k, labels[i], prompt[k] ?? (i === 1 ? 20 : i === 7 ? "" : 0), "number"),
            )}
            {textKeys.map(
              (k, i) =>
                matches(k.replaceAll("_", " ")) &&
                field(
                  k,
                  ["Main instruction", "Post history instruction", "Author’s note", "Prefill"][i],
                  prompt[k],
                  "area",
                ),
            )}
            {roles.map((k) =>
              pick(
                k,
                k.replaceAll("_", " "),
                ["system", "user", "assistant"],
                form[k] ?? prompt[k] ?? "system",
              ),
            )}
            {field("blocks", "Ordered prompt blocks (JSON)", pretty(prompt.blocks ?? []), "area")}
            {button(
              "Save defaults",
              async () => {
                const updated = { ...prompt, ...form }
                fields.forEach((k) => {
                  if (updated[k] !== undefined)
                    updated[k] = updated[k] === "" ? null : Number(updated[k])
                })
                if (form.blocks !== undefined) updated.blocks = JSON.parse(form.blocks)
                await save({ prompt: updated })
              },
              "primary",
            )}
            <h3>SillyTavern preset</h3>
            {fileInput(".json")}
            {button("Import preset", async () => {
              const f = selected()
              if (!confirm("Replace the prompt defaults with " + f.name + "?")) return
              await command({ op: "config", command: { op: "preset" } }, { upload: await upload(f) })
              await done()
            })}
          </>
        )
      }
      case "Tools":
      case "Manage tools": {
        if (!more) return <p>The app is loading the tool list.</p>
        const rule = more.agent.confirm_tools,
          manage = title === "Manage tools"
        return (
          <>
            {nav(
              "Tool approval",
              rule.includes("*")
                ? "Ask every time"
                : rule.length
                  ? "Ask for selected tools"
                  : "No prompts",
              scope ? "Tool approval" : "Agent defaults",
            )}
            {more.skills.length + more.servers.length > 6 && search}
            <h3>Skills</h3>
            <p>The model can read these instructions when needed.</p>
            {more.skills
              .filter((v: Data) => matches(v.name))
              .map((v: Data) =>
                nav(v.name, v.description, "Skill", { ...v, global: manage }, <BookOpen />),
              )}
            {!more.skills.length && <small>The app found no skills.</small>}
            {manage && (
              <>
                {more.folders.map((f: string, i: number) => (
                  <p key={i}>
                    {i + 1}. {f}
                  </p>
                ))}
                {nav("Manage skill folders")}
              </>
            )}
            <h3>MCP servers</h3>
            <p>These servers provide tools for the chat.</p>
            {more.servers
              .filter((v: Data) => matches(v.name))
              .map((v: Data) =>
                nav(
                  v.name,
                  v.transport +
                    " · " +
                    (v.disabled ? "Off" : (sessionStorage.getItem("test:" + v.name) ?? "Untested")),
                  "MCP server",
                  { ...v, global: manage },
                  <Server />,
                ),
              )}
            {!more.servers.length && <small>You have no MCP servers.</small>}
            {manage && nav("Add MCP server")}
            <h3>Web access</h3>
            <p>The web_fetch tool reads public HTTPS pages. Native search depends on the provider.</p>
            {!manage &&
              nav("Manage skills and servers", "App settings", "Manage tools", {}, <Settings2 />)}
            {button("Refresh tools", async () =>
              setMore(await call("tools", { op: "list", session: scope })),
            )}
          </>
        )
      }
      case "Skill":
        return (
          <>
            <h3>{data.name}</h3>
            <p>{data.description}</p>
            <small>Folder · {data.folder}</small>
            {button("Review instructions", async () =>
              setResult(
                (
                  await call("tools", {
                    op: "skill",
                    session: scope,
                    name: data.name,
                  })
                ).text,
              ),
            )}
          </>
        )
      case "MCP server":
        return (
          <>
            <h3>{data.name}</h3>
            <p>
              {data.transport} · {data.disabled ? "Off" : "On"}
            </p>
            <p>
              A test connects to the server and lists its tools. A local test starts the configured
              process.
            </p>
            {button(
              "Test connection",
              async () => {
                const key = "test:" + data.name
                try {
                  const list = await call<Data[]>("tools", {
                    op: "test",
                    session: scope,
                    name: data.name,
                  })
                  sessionStorage.setItem(
                    key,
                    list.length + " tools · Last test OK · " + new Date().toLocaleTimeString(),
                  )
                  setResult(list)
                } catch (e) {
                  sessionStorage.setItem(key, "Test failed")
                  throw e
                }
              },
              "outline",
            )}
            <p>This change affects app settings. Existing chats can require a configuration update.</p>
            {button(
              data.disabled ? "Turn on" : "Turn off",
              () => save({ server: { name: data.name, disabled: !data.disabled } }),
              "primary",
            )}
          </>
        )
      case "Manage skill folders":
      case "Add MCP server":
      case "Install plugin": {
        const mcp = title === "Add MCP server",
          plugin = title === "Install plugin"
        return (
          <>
            <p>
              You must approve this change in the local terminal. The request expires after five minutes.
            </p>
            {mcp ? (
              <>
                {field("name", "Server name")}
                {pick("transport", "Transport", ["HTTP", "Local process"], form.transport ?? "HTTP")}
                {form.transport === "Local process" ? (
                  <>
                    {field("command", "Executable")}
                    {field("args", "Arguments · One per line", "", "area")}
                  </>
                ) : (
                  field("url", "URL")
                )}
              </>
            ) : (
              field("path", "Absolute folder path")
            )}
            {plugin ? (
              <>
                {field("grants", "Grants · One per line", "", "area")}
                {toggle("trust", "Trust local processes")}
              </>
            ) : (
              !mcp && toggle("remove", "Remove this folder")
            )}
            {button(
              "Request approval",
              () =>
                save({
                  authorize: mcp
                    ? {
                        kind: "mcp",
                        name: form.name,
                        ...(form.transport === "Local process"
                          ? {
                              command: form.command,
                              args: lines(form.args ?? ""),
                            }
                          : { url: form.url }),
                      }
                    : plugin
                      ? {
                          kind: "plugin",
                          path: form.path,
                          grants: lines(form.grants ?? ""),
                          trust: !!form.trust,
                        }
                      : {
                          kind: "skills",
                          path: form.path,
                          remove: !!form.remove,
                        },
                }),
              "primary",
            )}
          </>
        )
      }
      case "Tool approval":
      case "Agent defaults": {
        if (!more) return null
        const a = more.agent
        return (
          <>
            <p>{scope ? "This rule applies to this chat." : "These rules apply to the app."}</p>
            {field(
              "confirm",
              "Ask before these tools · One per line",
              a.confirm_tools.join("\n"),
              "area",
            )}
            <small>Use * for every tool. Leave the field empty for no prompts.</small>
            {field("max_steps", "Maximum tool rounds", a.max_steps, "number")}
            {field("retry_truncated", "Retries for a short reply", a.retry_truncated, "number")}
            {field("max_tokens", "Reply token budget", a.max_tokens, "number")}
            {button(
              scope ? "Apply to this chat" : "Save defaults",
              async () => {
                const agent = {
                  confirm_tools: lines(form.confirm ?? a.confirm_tools.join("\n")),
                  max_steps: Number(form.max_steps ?? a.max_steps),
                  retry_truncated: Number(form.retry_truncated ?? a.retry_truncated),
                  max_tokens: Number(form.max_tokens ?? a.max_tokens),
                }
                if (scope)
                  await change({
                    op: "session",
                    command: {
                      op: "set",
                      key: "plugins.agent",
                      value:
                        "{ " +
                        Object.entries(agent)
                          .map(([k, v]) => k + " = " + JSON.stringify(v))
                          .join(", ") +
                        " }",
                      session,
                    },
                  })
                else await save({ agent })
              },
              "primary",
            )}
            {scope &&
              button("Reset to app defaults", () =>
                change({
                  op: "session",
                  command: { op: "unset", session, key: "plugins.agent" },
                }),
              )}
          </>
        )
      }
      case "Overrides":
        return (
          <>
            <p>These plugin settings apply to this chat.</p>
            <pre>{pretty(more)}</pre>
            {field("key", "Plugin setting", "plugins.enabled")}
            {field("value", "Value in TOML", "[]", "area")}
            {button("Apply to this chat", () => override(false), "primary")}
            {button("Reset to inherited value", () => override(true))}
          </>
        )
      case "Plugins":
        return (
          <>
            {nav("Install plugin")}
            {h.installed.map((item) =>
              nav(item.id, item.enabled ? "On" : "Off", "Plugin", {
                plugin: item.id,
                ...item,
              }),
            )}
            {inspectBtn("All plugins", {
              op: "plugin",
              command: { op: "list" },
            })}
            <h3>Run a command</h3>
            {field("command", "Command name")}
            {field("args", "Arguments (JSON)", "{}", "area")}
            {field("url", "Optional URL")}
            {inspectBtn("Run", {
              op: "plugin",
              command: {
                op: "run",
                command: form.command,
                input: { args: form.args || "{}", url: form.url || null },
              },
            })}
          </>
        )
      case "Plugin":
        return (
          <>
            <h3>{plugin}</h3>
            <pre>{pretty(data.grants)}</pre>
            {button(
              data.enabled ? "Disable" : "Enable",
              () =>
                change({
                  op: "plugin",
                  command: { op: data.enabled ? "disable" : "enable", plugin },
                }),
              "primary",
            )}
            {inspectBtn("Inspect plugin", {
              op: "plugin",
              command: { op: "inspect", plugin },
            })}
            {field("service", "Service")}
            {button("Bind service", () =>
              change({
                op: "plugin",
                command: { op: "bind", plugin, service: form.service },
              }),
            )}
            {button(
              "Uninstall",
              async () => {
                if (confirm("Remove " + plugin + " from this home?"))
                  await change({
                    op: "plugin",
                    command: { op: "uninstall", plugin },
                  })
              },
              "danger",
            )}
          </>
        )
      case "Appearance":
        return (
          <>
            {field("size", "Transcript size", localStorage.getItem("size") ?? 19, "number")}
            {field("space", "Message spacing", localStorage.getItem("space") ?? 36, "number")}
            {field("theme", "Terminal extensions (JSON)", json(h.config.extensions), "area")}
            {button(
              "Save appearance",
              async () => {
                const theme = JSON.parse(form.theme ?? json(h.config.extensions))
                await save({ extensions: theme })
                for (const k of ["size", "space"]) {
                  if (form[k]) {
                    localStorage.setItem(k, form[k])
                    document.documentElement.style.setProperty("--" + k, Number(form[k]) + "px")
                  }
                }
              },
              "primary",
            )}
            {inspectBtn("Inspect extensions", {
              op: "extension",
              command: { op: "list" },
            })}
          </>
        )
      case "Configuration":
        return (
          <>
            {inspectBtn("Safe settings", {
              op: "config",
              command: { op: "show" },
            })}
            {inspectBtn("Inspect preset", {
              op: "preset",
              command: { op: "inspect", preset: "tavern" },
            })}
            {inspectBtn("Resolve services", {
              op: "preset",
              command: { op: "inspect", preset: "tavern", resolved: true },
            })}
          </>
        )
    }
  }
  return (
    <aside className="panel" aria-label={title} tabIndex={-1} ref={root}>
      <header>
        {p.back && (
          <button className="icon" aria-label="Back" onClick={() => close()}>
            <ChevronLeft />
          </button>
        )}
        <h2>{title}</h2>
        <button className="icon" aria-label="Close panel" onClick={() => close(true)}>
          <X />
        </button>
      </header>
      <div
        className="panel-body"
        inert={busy && ["Connect provider", "Provider options", "Edit character"].includes(title)}
      >
        {content()}
        {result !== undefined && (
          <section className="result">
            <div className="row">
              <b>Result</b>
              <button onClick={() => navigator.clipboard.writeText(pretty(result))}>Copy</button>
            </div>
            <pre tabIndex={0}>{pretty(result)}</pre>
          </section>
        )}
      </div>
      {p.alert}
      {busy && (
        <div className="loading" role="status">
          Working…
        </div>
      )}
    </aside>
  )
}
