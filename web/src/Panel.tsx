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
  Upload,
  ArrowUp,
  Settings2,
  BookUser,
  BookMarked,
  Bot,
  Brain,
  CircleHelp,
  Cpu,
  FileSearch,
  History,
  Image,
  Video,
  MessageSquare,
  Palette,
  Plug,
  Puzzle,
  RotateCcw,
  ShieldCheck,
  Sparkles,
  SlidersHorizontal,
  UserRound,
  UserRoundPlus,
  Wrench,
  Folder,
  Library,
  ScrollText,
  Cable,
  Search,
  Settings,
  Type,
  MoveVertical,
  KeyRound,
  Link,
  TextCursorInput,
  Gauge,
  ListOrdered,
  Code,
  Timer,
  Tag,
  type LucideIcon,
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
  close: (all?: boolean, provider?: string) => void
  refresh: (id?: string) => Promise<void>
  command: (cmd: Command, extra?: Partial<Request>, signal?: AbortSignal) => Promise<Data>
  act: (fn: () => Promise<unknown>) => Promise<void>
  start: (mode: "regenerate", version?: number) => Promise<void>
  select: (at: string) => Promise<void>
  flash: (title: string) => void
  busy: boolean
  alert: ReactNode
  navigation?: ReactNode
  covered: boolean
  back: boolean
}
const symbols: Record<string, LucideIcon> = {
  "Models and providers": Cpu,
  Models: Cpu,
  Profile: Tag,
  "Profile name": Tag,
  Provider: Server,
  "API or platform": Server,
  "Reference image": Image,
  "Scene description": Image,
  "Image prompt": Image,
  "Motion and camera": Video,
  Endpoint: Link,
  "Endpoint (optional)": Link,
  "API key": KeyRound,
  "Model ID": Cpu,
  "Provider name": Tag,
  "You play": UserRound,
  Character: BookUser,
  "History limit": History,
  "Memory interval": Timer,
  "Context limit": Gauge,
  "Output limit": Gauge,
  "Transcript size": Type,
  "Message spacing": MoveVertical,
  Instructions: ScrollText,
  "Prompt budgets": Gauge,
  "Blocks and roles": ListOrdered,
  "SillyTavern preset": Download,
  "Summary of this branch": ScrollText,
  "Chat facts · One per line": Brain,
  "Memory settings": SlidersHorizontal,
  "Main instruction": TextCursorInput,
  "Post history instruction": TextCursorInput,
  "Author’s note": BookOpen,
  Prefill: TextCursorInput,
  "Maximum tool rounds": Gauge,
  "Retries for a short reply": RotateCcw,
  "Reply token budget": Gauge,
  "Ask before these tools · One per line": ShieldCheck,
  "Plugin setting": Settings,
  "Value in TOML": Code,
  "Chat model": MessageSquare,
  Model: MessageSquare,
  "Image model": Image,
  "Video model": Video,
  "Prompt and memory": ScrollText,
  Appearance: Palette,
  "Manage tools": Wrench,
  Tools: Wrench,
  "Tool approval": ShieldCheck,
  "Agent defaults": ShieldCheck,
  "Manage skill folders": Folder,
  "Add MCP server": Server,
  Plugins: Puzzle,
  Plugin: Puzzle,
  "Install plugin": Plus,
  Configuration: Settings2,
  Help: CircleHelp,
  Identity: BookUser,
  Worldbooks: BookMarked,
  "Chat history": History,
  Memory: Brain,
  Overrides: SlidersHorizontal,
  "Inspect prompt": FileSearch,
  "Apply defaults": RotateCcw,
  Export: Download,
  "Inspect chat revisions": History,
  "Connect provider": Plug,
  Providers: Cable,
  "Provider options": Server,
  "Adapter capabilities": Bot,
  "Create persona": UserRoundPlus,
  Persona: UserRound,
  "Worldbook library": Library,
  "Edit character": BookUser,
  "Illustrate this message": Image,
  "Safe settings": ShieldCheck,
  "Inspect preset": FileSearch,
  "Resolve services": Cable,
}
function symbol(label: string) {
  const Icon = symbols[label]
  return Icon && <Icon aria-hidden />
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
        {symbol(label)}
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

const openUncensored = "https://api.openuncensored.com/v1"
const providerTypes: Record<string, string> = {
  openai: "OpenAI",
  anthropic: "Anthropic-compatible (Messages)",
  gemini: "Gemini",
  openrouter: "OpenRouter",
  openuncensored: "OpenUncensored",
  custom: "OpenAI-compatible (Chat Completions)",
}
const mediaTypes = ["openai", "gemini", "openrouter", "openuncensored"]
function providerType(connection: Data) {
  return connection.kind === "custom" && connection.endpoint === openUncensored
    ? "openuncensored"
    : connection.kind
}

function referenceHint(operations?: string[]) {
  if (!operations?.length) return ""
  if (!operations.includes("edit"))
    return "This model accepts text only. Select an editing model to use a reference image."
  if (!operations.includes("generate")) return "This model needs a reference image."
  return "This model accepts text or a reference image."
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
  const previous = data.job
  const [form, setForm] = useState<Data>(() => {
    if (!previous) return {}
    return {
      selection: { profile: previous.profile, model: previous.model },
      context: false,
      prompt: previous.prompt,
      negative: previous.negative_prompt,
      source: previous.source || "none",
      seed: previous.seed == null ? "" : String(Date.now() >>> 0),
    }
  })
  const [more, setMore] = useState<Data>(),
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
  const activeBooks = new Set(books)
  if (chatCard?.embedded_book) activeBooks.add(chatCard.embedded_book)
  const scope =
    title === "Manage tools" || title === "Agent defaults" || data.global || !session
      ? undefined
      : session
  const model =
    form.model ??
    (title === "Model" && provider === c?.provider
      ? c?.model
      : provider === h.config.chat_model?.provider
        ? h.config.chat_model?.model
        : "") ??
    ""
  const media = h.config.media
  const profiles = media?.profiles ?? {}
  const mediaKey = (kind: string) => "default_" + kind + "_profile"
  function mediaLabel(kind: string, chat = false) {
    if (chat && !more) return busy ? "Loading…" : "Check settings"
    const key = mediaKey(kind)
    const override = chat && more?.settings?.media?.[key]
    const profile = profiles[override || media?.[key]]
    return profile
      ? (chat && !override ? "App default · " : "") + (profile.model || profile.workflow)
      : "Choose a model"
  }
  const output = data.chatMedia
    ? ""
    : title === "Image model"
      ? "image"
      : title === "Video model"
        ? "video"
        : ""
  const connections = media?.providers ?? {}
  const sources = output
    ? [
        ...Object.keys(connections)
          .filter((id) => {
            const type = connections[id].kind
            return (
              output === "image" || mediaTypes.includes(type) || ["fal", "comfyui"].includes(type)
            )
          })
          .map((id) => "media:" + id),
        ...names
          .filter(
            (name) =>
              mediaTypes.includes(providerType(providers[name])) &&
              !Object.values<Data>(connections).some((v) => v.provider_ref === name),
          )
          .map((id) => "chat:" + id),
      ]
    : []
  const preferred = profiles[media?.[mediaKey(output)]]?.provider
  const source =
    output &&
    (form.source ??
      (data.provider ? "chat:" + data.provider : preferred ? "media:" + preferred : sources[0]))
  const sourceId = source?.slice(source.indexOf(":") + 1)
  const shared = source?.startsWith("chat:")
  const mediaType = shared ? providerType(providers[sourceId]) : connections[sourceId]?.kind
  const connection = shared ? { provider_ref: sourceId } : { provider: sourceId }
  const canLoad = mediaTypes.includes(mediaType)
  const connect = button(
    "Connect provider",
    () => open("Connect provider", { output: output || "chat" }),
    "outline",
    <Plus />,
  )
  const generation = title === "Image" || title === "Video"
  const reviewImage = title === "Image" && form.reviewed !== undefined
  useEffect(() => {
    if (reviewImage) root.current?.querySelector(".scene")?.scrollIntoView({ block: "start" })
  }, [reviewImage])
  const modality = title.toLowerCase()
  const defaultProfile = more?.settings?.media?.[mediaKey(modality)] ?? media?.[mediaKey(modality)]
  const choices = generation
    ? Object.keys(profiles).filter((id) => profiles[id].modality === modality)
    : []
  const selection = choices.includes(form.selection?.profile) ? form.selection : undefined
  const profileId = selection?.profile ?? (choices.includes(defaultProfile) ? defaultProfile : choices[0])
  const selectedProfile = profiles[profileId]
  const selectedModel = selection?.model ?? selectedProfile?.model
  const mediaProvider = selectedProfile?.provider
  const adapter = connections[mediaProvider]?.kind
  const referenceInput = useRef<HTMLInputElement>(null)
  const [thumbnail, setThumbnail] = useState("")
  useEffect(() => {
    if (!generation || !file) return
    const url = URL.createObjectURL(file)
    setThumbnail(url)
    return () => URL.revokeObjectURL(url)
  }, [generation, file])
  const canList = mediaTypes.includes(adapter)
  const [catalogs, setCatalogs] = useState(new Map<string, Data[]>())
  const capabilities = catalogs.get(mediaProvider)
  useEffect(() => {
    if (!canList || !more || capabilities) return
    const controller = new AbortController()
    call(
      "settings",
      { tag: h.tag, media_catalog: { kind: modality, provider: mediaProvider } },
      controller.signal,
    )
      .catch(() => ({ data: [] }))
      .then(({ data }) => {
        if (!controller.signal.aborted) setCatalogs((old) => new Map(old).set(mediaProvider, data))
      })
    return () => controller.abort()
  }, [canList, capabilities, modality, mediaProvider, more])
  const message: Message = data.message
  const at = message?.id
  const set = (k: string, v: unknown) => {
    if (generation) {
      if (
        form.reviewed !== undefined &&
        (["style", "context"].includes(k) ||
          (title === "Image" && ["source", "selection"].includes(k)))
      )
        setForm((prev) => ({ ...prev, reviewed: undefined }))
      setResult(undefined)
    }
    if (
      ["Connect provider", "Provider options"].includes(title) &&
      ["kind", "endpoint", "api_key", "name"].includes(k)
    ) {
      setMore(undefined)
    }
    setForm((prev) => ({ ...prev, [k]: v }))
  }
  const matches = (text: string) => text.toLowerCase().includes(filter.trim().toLowerCase())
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
    if (title === "Memory" || title === "Memory settings")
      act(async () => setMore(await command({ op: "memory", command: { op: "show", session } })))
    if (title === "Overrides" || title === "Chat settings" || data.chatMedia || generation)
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
        {icon ?? (style === "line" && symbol(label))}
        {label}
        {style === "line" && <ChevronRight />}
      </button>
    )
  }
  function nav(label: string, info?: string, to = label, values: Data = {}, icon?: ReactNode) {
    return (
      <button
        disabled={busy}
        key={values.character ?? label}
        className="line"
        onClick={() => open(to, values)}
      >
        {icon ?? symbol(to)}
        <span>
          {label}
          {info && <small>{info}</small>}
        </span>
        <ChevronRight />
      </button>
    )
  }
  function group(heading: string, rows: [string, string, string?, Data?][]) {
    const visible = rows.filter(([label, info]) => matches(heading + " " + label + " " + info))
    if (!visible.length) return null
    return (
      <section className="setting-group">
        <h3>{heading}</h3>
        {visible.map(([label, info, to = label, values]) => (
          <button
            key={label}
            disabled={busy}
            className="line"
            aria-label={label}
            aria-description={info}
            onClick={() => open(to, values)}
          >
            {symbol(label)}
            <span>{label}</span>
            <small>{info}</small>
            <ChevronRight />
          </button>
        ))}
      </section>
    )
  }
  function field(k: string, label: string, initial: unknown = "", type = "text", list?: string) {
    const value = form[k] ?? initial ?? ""
    return (
      <label key={k}>
        {symbol(label)}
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
        {symbol(label)}
        {label}
        <select
          value={value}
          onChange={(e) => {
            const v = e.target.value
            set(k, v)
            if (output && (k === "profile" || k === "source")) {
              if (k === "source") {
                set("profile", undefined)
                setMore(undefined)
              }
              set("name", undefined)
              set("manual", false)
              set("model", undefined)
            }
            if (k === "character") {
              set("greeting", "0")
              set("reduced", false)
            }
            if (k === "provider") {
              set("model", "")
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
  const providerField = (
    <div className="row provider-picker">
      {output
        ? pick("source", "Provider", sources, source, (v) => {
            const id = v.slice(v.indexOf(":") + 1)
            const entry = v.startsWith("media:") ? connections[id] : providers[id]
            const type = providerType(entry)
            const name = entry.provider_ref ?? id
            const label = providerTypes[type] ?? type
            return name.toLowerCase() === label.toLowerCase() ? label : name + " · " + label
          })
        : pick("provider", "Provider", names, provider)}
      {connect}
    </div>
  )
  async function discover(signal: AbortSignal) {
    try {
      if (output) {
        const catalog = await call(
          "settings",
          { tag: h.tag, media_catalog: { kind: output, ...connection } },
          signal,
        )
        if (!signal.aborted) setMore({ models: catalog.data })
        return
      }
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
    if (
      output
        ? !canLoad
        : !provider || !["Model", "Chat model", "Apply defaults", "New chat"].includes(title)
    )
      return
    const controller = new AbortController()
    abort.current = controller
    discover(controller.signal)
    return () => abort.current?.abort()
  }, [provider, title, source])
  function modelPicker(current: string) {
    const ids = more?.models?.map((m: Data) => m.id)
    const options = [...new Set<string>([current, ...(ids ?? [])].filter(Boolean))]
    const manual = output && !canLoad
    return (
      <>
        {more?.error && (
          <div role="status">
            <FailureMessage error={more.error} />
          </div>
        )}
        {manual || form.manual || (more && !ids?.length) ? (
          field("model", "Model ID", current)
        ) : (
          <ModelInput
            label="Model"
            current={current}
            options={options}
            choose={(id) => set("model", id)}
          />
        )}
        {!manual && (
          <div className="row">
            <small role="status">
              {!more
                ? "Loading models…"
                : ids?.length
                  ? ids.length + (ids.length === 1 ? " advertised model" : " advertised models")
                  : "You can enter a model ID."}
            </small>
            {button(
              "Load models",
              async () => {
                abort.current?.abort()
                abort.current = new AbortController()
                setMore(undefined)
                await discover(abort.current.signal)
              },
              "outline",
              <Search />,
            )}
          </div>
        )}
        {!manual && !!ids?.length && toggle("manual", "Enter a model ID manually")}
      </>
    )
  }
  const modelField = () => (
    <>
      {modelPicker(model)}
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
        </>
      )}
    </>
  )
  async function done(text = "The app saved your changes.", id?: string) {
    await refresh(id)
    const modelDefault = !data.chatMedia && ["Chat model", "Image model", "Video model"].includes(title)
    close(!(modelDefault && p.back))
    flash(text)
  }
  async function save(values: Data) {
    const r = await call("settings", { tag: h.tag, ...values })
    if (r.approval) {
      setResult(
        "Review this request with the CLI within five minutes. Use the same home as the daemon.\n\nrtcli authorize " +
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
    else if (!h.config.chat_model) open("Chat model", { character, setup: true })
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
  function memoryValues(initial: Data) {
    return Object.fromEntries(
      Object.entries(initial).map(([key, fallback]) => {
        const v = form["mem_" + key] ?? fallback
        return [key, typeof fallback === "number" ? Number(v) : v]
      }),
    )
  }
  function memoryControls(initial: Data, interval: number) {
    const values = memoryValues(initial)
    const number = (key: string, label: string) =>
      field("mem_" + key, label, initial[key], "number")
    const places: Record<string, string> = {
      before_main: "Before main instruction",
      after_main: "After main instruction",
      before_history: "Before chat history",
      depth: "At chat depth",
    }
    const placement = (prefix: string) => (
      <div className="paired">
        {pick(
          "mem_" + prefix + "position",
          prefix ? "Recall position" : "Summary position",
          Object.keys(places),
          values[prefix + "position"],
          (key) => places[key],
        )}
        {values[prefix + "position"] === "depth" &&
          number(prefix + "depth", prefix ? "Recall depth" : "Summary depth")}
      </div>
    )
    return (
      <>
        {toggle("mem_enabled", "Use summaries and facts", initial.enabled)}
        {values.enabled && (
          <>
            {toggle("mem_paused", "Pause automatic summaries", initial.paused)}
            <div className="paired">
              {field("memory_interval", "Memory interval", interval, "number")}
              {number("word_interval", "Word interval")}
              {number("token_interval", "Token interval")}
              {number("keep_recent_tokens", "Recent tokens to keep")}
            </div>
            <small>
              The first interval that the chat reaches triggers an update. The memory interval
              counts visible messages. Zero disables a trigger. Rig estimates tokens. It keeps recent messages alongside the summary.
            </small>
            {toggle("mem_facts", "Keep facts for this chat", initial.facts)}
            <details>
              <summary>{symbol("Instructions")}Summary instructions</summary>
              {field("mem_prompt", "Summary prompt", initial.prompt, "area")}
              <small>{"The prompt accepts {{words}}, {{char}} and {{user}}."}</small>
              <div className="paired">
                {number("target_words", "Target words")}
                {number("response_tokens", "Response tokens")}
                {number("max_messages", "Messages per update")}
              </div>
              <small>
                Zero uses the chat response limit or as many messages as the context allows.
              </small>
            </details>
            <details>
              <summary>{symbol("Blocks and roles")}Summary placement</summary>
              {field("mem_template", "Summary template", initial.template, "area")}
              <small>{"Keep {{summary}} in the template. Depth 0 follows the last message."}</small>
              {placement("")}
              {pick("mem_role", "Memory role", ["system", "user", "assistant"], values.role)}
            </details>
          </>
        )}
        <h3>Chat retrieval</h3>
        {toggle("mem_vectors", "Recall relevant messages", initial.vectors)}
        {values.vectors && (
          <>
            {field("mem_embedding_model", "Embedding model (optional)", initial.embedding_model)}
            <small>
              {values.embedding_model
                ? "The app sends visible messages to this chat’s provider for indexing. The provider can charge for this request. The provider must support OpenAI embeddings."
                : "Local search compares words on this computer. Leave this field empty to keep search offline."}
            </small>
            <details>
              <summary>{symbol("Overrides")}Retrieval settings</summary>
              <div className="paired">
                {number("query_messages", "Query messages")}
                {number("retain", "Recent messages to protect")}
                {number("matches", "Maximum matches")}
                {number("threshold", "Minimum score (0 to 1)")}
                {number("chunk_size", "Characters per chunk")}
              </div>
              {field("mem_vector_template", "Recall template", initial.vector_template, "area")}
              <small>{"Keep {{messages}} in the template."}</small>
              {placement("vector_")}
            </details>
          </>
        )}
      </>
    )
  }
  const plugin = data.plugin
  function content(): ReactNode {
    switch (title) {
      case "App settings":
        return (
          <>
            <label className="settings-search">
              <Search aria-hidden />
              {search}
            </label>
            {group("Preferences", [
              [
                "Models and providers",
                [
                  model || "Chat",
                  media?.default_image_profile ? mediaLabel("image") : "Image",
                  media?.default_video_profile ? mediaLabel("video") : "Video",
                ].join(" · "),
                "Models",
              ],
              ["Prompt and memory", h.config.prompt.context_limit.toLocaleString() + " context tokens"],
              [
                "Appearance",
                (localStorage.getItem("size") ?? 19) +
                  " px text · " +
                  (localStorage.getItem("space") ?? 36) +
                  " px spacing",
              ],
            ])}
            {group("Tools and plugins", [
              ["Manage tools", "Approvals, skills and MCP servers"],
              [
                "Plugins",
                h.installed.length
                  ? h.installed.filter((x) => x.enabled).length + " of " + h.installed.length + " active"
                  : "Install a plugin",
              ],
            ])}
            {group("Support", [
              ["Configuration", "Settings, presets and services"],
              ["Help", "Shortcuts and local data"],
            ])}
            <p className="no-settings">No settings match your search.</p>
          </>
        )
      case "Help":
        return (
          <>
            <p>
              Enter sends a message. Shift+Enter adds a line. Type / to find an action. Escape closes the
              current view.
            </p>
            <p>
              The daemon saves chats and settings on this computer. The selected provider receives your
              prompt.
            </p>
          </>
        )
      case "Chat settings":
        return (
          <>
            <p>
              {chatName} · Revision {c?.revision ?? "—"}
            </p>
            {group("Models", [
              ["Chat model", c?.model ?? "", "Model"],
              ["Image model", mediaLabel("image", true), "Image model", { chatMedia: true }],
              ["Video model", mediaLabel("video", true), "Video model", { chatMedia: true }],
            ])}
            {group("Conversation", [
              [
                "Identity",
                [chatCard?.name, h.personas.find((v) => v.id === persona)?.name]
                  .filter(Boolean)
                  .join(" · "),
              ],
              ["Worldbooks", activeBooks.size + " selected"],
              ["Memory", "Summary, chat facts and retrieval"],
              ["Tools", "Approvals, skills and overrides"],
            ])}
            {group("Advanced", [
              ["Inspect prompt", "Preview or replay a request"],
              ["Apply defaults", "Review the app defaults"],
              ["Chat history", "Revisions and export"],
            ])}
          </>
        )
      case "Chat history":
        return (
          <>
            {nav("Export")}
            {inspectBtn("Inspect chat revisions", {
              op: "session",
              command: { op: "show", session },
            })}
            {button("Recover interrupted work", () =>
              change({ op: "session", command: { op: "recover", session } }),
            )}
          </>
        )
      case "Connect provider":
      case "Provider options": {
        const old = providers[data.provider] ?? {}
        const kind = form.kind ?? providerType(old) ?? "openai"
        const mediaOnly = data.output && data.output !== "chat"
        const base = kind === "custom" ? "openai-compatible" : kind
        let defaultName = base
        for (let n = 2; names.includes(defaultName); n++) defaultName = base + "-" + n
        const name = (form.name ?? data.provider ?? defaultName) as string
        const endpoint =
          kind === "openuncensored" ? openUncensored : (form.endpoint ?? old.endpoint ?? "").trim()
        async function submit(test: boolean) {
          if (!name.trim()) throw Error("Enter a provider name.")
          if (name !== data.provider && names.includes(name))
            throw Error("This provider name is in use.")
          if (kind === "custom" && !endpoint) throw Error("Enter the Chat Completions API base URL.")
          return command({
            op: "config",
            command: {
              op: "provider",
              test,
              name,
              kind,
              endpoint: endpoint || null,
              api_key: form.api_key || null,
              context_limit: Number(form.context_limit ?? old.context_limit ?? 131072),
              output_limit: Number(form.output_limit ?? old.output_limit ?? 8192),
              parameters: form.parameters ?? json(old.parameters),
              routing:
                kind === "openrouter"
                  ? (form.routing ?? (old.routing ? json(old.routing) : "")) || null
                  : null,
              merge_system_messages:
                ["openrouter", "custom", "openuncensored"].includes(kind) &&
                (form.merge ?? old.merge_system_messages),
            },
          })
        }
        return (
          <>
            <label>
              <Server aria-hidden />
              API or platform
              <select
                value={kind}
                onChange={(e) => {
                  set("kind", e.target.value)
                  set("endpoint", "")
                  set("api_key", "")
                }}
              >
                {!mediaOnly && (
                  <optgroup label="Compatible APIs">
                    <option value="custom">{providerTypes.custom}</option>
                    <option value="anthropic">{providerTypes.anthropic}</option>
                  </optgroup>
                )}
                <optgroup label="Platforms">
                  {mediaTypes.map((id) => (
                    <option key={id} value={id}>
                      {id === "openai" ? "OpenAI (Responses)" : providerTypes[id]}
                    </option>
                  ))}
                </optgroup>
              </select>
            </label>
            {field("name", "Provider name", name)}
            {kind === "openuncensored" ? (
              <small>{openUncensored}</small>
            ) : (
              field(
                "endpoint",
                kind === "custom" ? "Endpoint" : "Endpoint (optional)",
                old.endpoint,
              )
            )}
            {kind === "custom" && (
              <small>The app adds /chat/completions to the API base URL.</small>
            )}
            {kind === "anthropic" && (
              <small>
                The app uses https://api.anthropic.com unless you enter another API base URL.
              </small>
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
                setMore(await submit(true))
              },
              "outline",
            )}
            {more && <small role="status">The connection works.</small>}
            <details>
              <summary>Limits and generation options</summary>
              {field("context_limit", "Context limit", old.context_limit ?? 131072, "number")}
              {field("output_limit", "Output limit", old.output_limit ?? 8192, "number")}
              {field("parameters", "Sampling, reasoning and cache (JSON)", json(old.parameters), "area")}
              {kind === "openrouter" &&
                field(
                  "routing",
                  "OpenRouter routing (JSON)",
                  old.routing ? json(old.routing) : "",
                  "area",
                )}
              {["openrouter", "custom", "openuncensored"].includes(kind) &&
                toggle("merge", "Merge system messages", old.merge_system_messages)}
            </details>
            {button(
              "Save provider",
              async () => {
                await submit(false)
                await refresh()
                if (data.output) close(false, name)
                else if (!p.back && !data.provider) open("Chat model", { provider: name, setup: true })
                else close()
                flash("The app saved the provider.")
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
            {names.map((n) => {
              const kind = providerType(providers[n])
              return nav(
                n,
                providerTypes[kind] +
                  (mediaTypes.includes(kind) ? " · Chat, image and video" : " · Chat"),
                "Provider options",
                { provider: n },
              )
            })}
            {names.length > 0 && (
              <>
                {inspectBtn("Adapter capabilities", {
                  op: "config",
                  command: { op: "capabilities" },
                })}
              </>
            )}
          </>
        )
      case "Models":
        return (
          <>
            {group("Default models", [
              ["Chat model", model || (names.length ? "Choose a model" : "Connect a provider")],
              ["Image model", mediaLabel("image")],
              ["Video model", mediaLabel("video")],
            ])}
            {group("Connections", [
              ...(names.length ? [["Providers", names.join(", ")] as [string, string]] : []),
              ["Connect provider", "Add a provider or test a connection"],
            ])}
          </>
        )
      case "Chat model":
      case "Model":
      case "Apply defaults": {
        if (!names.length) return connect
        const global = title === "Chat model"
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
                if (!model.trim()) throw Error("Choose a model.")
                if (global) {
                  await call("settings", { tag: h.tag, chat_model: { provider, model } })
                  if (data.setup || (!p.back && !h.sessions.length)) {
                    await refresh()
                    open(
                      !h.cards.length
                        ? "Characters"
                        : !h.personas.length
                          ? "Create persona"
                          : "New chat",
                      { character: data.character },
                    )
                    return
                  }
                } else
                  await command({
                    op: "session",
                    command: { op: "configure", session, ...modelConfig() },
                  })
                await done()
              },
              "primary",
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
              .filter((v) => matches([v.name, v.creator, ...(v.tags ?? [])].join(" ")))
              .sort((a, b) => Number(!!b.favorite) - Number(!!a.favorite))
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
      case "Edit character": {
        const greetings: string[] = form.alternate_greetings ?? more?.alternate_greetings ?? []
        const note = more?.extensions?.depth_prompt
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
                <summary>Alternate greetings ({greetings.length})</summary>
                {greetings.map((text, i) => (
                  <div key={i}>
                    <label>
                      Greeting {i + 2}
                      <textarea
                        rows={3}
                        value={text}
                        onChange={(e) =>
                          set(
                            "alternate_greetings",
                            greetings.map((g, j) => (i === j ? e.target.value : g)),
                          )
                        }
                      />
                    </label>
                    <button
                      onClick={() =>
                        set(
                          "alternate_greetings",
                          greetings.filter((_, j) => i !== j),
                        )
                      }
                    >
                      Remove greeting {i + 2}
                    </button>
                  </div>
                ))}
                <button onClick={() => set("alternate_greetings", [...greetings, ""])}>
                  <Plus /> Add greeting
                </button>
              </details>
              <details>
                <summary>Character note</summary>
                {field("notePrompt", "Note", note?.prompt, "area")}
                {field("noteDepth", "Depth", note?.depth ?? 4, "number")}
                {pick(
                  "noteRole",
                  "Role",
                  ["system", "user", "assistant"],
                  form.noteRole ?? note?.role ?? "system",
                )}
              </details>
              <details>
                <summary>Card details</summary>
                {toggle("favorite", "Favorite", !!more.extensions?.fav)}
                {field("nickname", "Nickname", more.nickname)}
                {field("creator", "Creator", more.creator)}
                {field("character_version", "Card version", more.character_version)}
                {field("tags", "Tags (comma-separated)", more.tags?.join(", "))}
                {field("creator_notes", "Creator notes", more.creator_notes, "area")}
              </details>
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
                    const { notePrompt, noteDepth, noteRole, favorite, ...data } = form
                    if (data.tags !== undefined)
                      data.tags = data.tags
                        .split(",")
                        .map((tag: string) => tag.trim())
                        .filter(Boolean)
                    if (favorite !== undefined) data.extensions = { fav: favorite }
                    if (
                      notePrompt !== undefined ||
                      noteDepth !== undefined ||
                      noteRole !== undefined
                    ) {
                      const depth = Number(noteDepth ?? note?.depth ?? 4)
                      if (!Number.isSafeInteger(depth) || depth < 0)
                        throw Error("Enter a whole number for the note depth.")
                      data.extensions ??= {}
                      data.extensions.depth_prompt = {
                        prompt: notePrompt ?? note?.prompt ?? "",
                        depth,
                        role: noteRole ?? note?.role ?? "system",
                      }
                    }
                    await command(
                      {
                        op: "card",
                        command: { op: "update", character: card.id },
                      },
                      {
                        upload: await upload(new Blob([json({ data })])),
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
      }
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
                {pick("provider", "Provider", names, provider)}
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
                if (title === "New chat" && !model.trim()) throw Error("Choose a model.")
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
                      checked={activeBooks.has(b.id)}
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
      case "Image model":
      case "Video model": {
        const kind = title === "Image model" ? "image" : "video"
        const key = mediaKey(kind)
        const choices = Object.keys(profiles).filter((id) => profiles[id].modality === kind)
        const describe = (id: string) =>
          id + " · " + (profiles[id]?.model || profiles[id]?.workflow || "Unavailable")
        if (data.chatMedia) {
          if (!more) return <p>The app is loading the chat settings.</p>
          const current = more.settings.media?.[key]
          const selected = form.profile ?? current ?? ""
          const path = "media." + key
          return (
            <>
              {choices.length > 0 && (
                <>
                  {pick("profile", title, ["", ...choices], selected, (id) =>
                    id
                      ? describe(id)
                      : media?.[key]
                        ? "App default · " + describe(media[key])
                        : "No app default",
                  )}
                  {button(
                    "Apply to this chat",
                    () =>
                      change({
                        op: "session",
                        command: selected
                          ? { op: "set", session, key: path, value: JSON.stringify(selected) }
                          : { op: "unset", session, key: path },
                      }),
                    "primary",
                  )}
                </>
              )}
              {!choices.length && (
                <p>
                  Add a profile in Models to use {kind === "image" ? "an image" : "a video"} model in
                  this chat.
                </p>
              )}
              {nav("Manage " + kind + " models", "App settings", "Models")}
            </>
          )
        }
        if (!source) return connect
        const available = choices.filter((id) => !shared && profiles[id].provider === sourceId)
        const selected = form.profile ?? (available.includes(media?.[key]) ? media[key] : available[0])
        const existing = profiles[selected]
        let suggested = kind
        for (let n = 2; profiles[suggested]; n++) suggested = kind + "-" + n
        const id = existing ? selected : (form.name ?? suggested).trim()
        const value = form.model ?? existing?.model ?? ""
        return (
          <>
            <p>Chats use this {kind} model unless you choose another profile in Chat settings.</p>
            {providerField}
            {available.length > 0 &&
              pick(
                "profile",
                "Profile",
                mediaType === "comfyui" ? available : [...available, ""],
                selected,
                (id) => (id ? describe(id) : "Add a profile"),
              )}
            {existing?.workflow ? <p>Workflow · {existing.workflow}</p> : modelPicker(value)}
            {mediaType === "openuncensored" && kind === "image" && (
              <small>{referenceHint(more?.models?.find((m: Data) => m.id === value)?.operations)}</small>
            )}
            {mediaType === "openuncensored" && kind === "video" && (
              <small>OpenUncensored needs a reference image for each video.</small>
            )}
            {!existing && field("name", "Profile name", suggested)}
            {existing && <small>Model changes affect every chat that uses this profile.</small>}
            {button(
              "Save defaults",
              async () => {
                if (!id) throw Error("Enter a profile name.")
                if (!existing && Object.hasOwn(profiles, id)) throw Error("This profile name is in use.")
                if (!value.trim() && !existing?.workflow) throw Error("Choose a model.")
                await save({
                  media_model: {
                    kind,
                    profile: id,
                    model: value.trim(),
                    ...(existing ? {} : connection),
                  },
                })
              },
              "primary",
            )}
          </>
        )
      }
      case "Image":
      case "Video": {
        const kind = modality
        if (!choices.length)
          return nav("Set up " + kind + " model", "Choose a provider and model", title + " model")
        if (!more) return <small role="status">Loading chat settings…</small>
        const describe = form.context !== false
        const video = kind === "video"
        const label = video ? "Motion and camera" : "Scene description"
        const checking = canList && !capabilities
        const models = new Map<string, { profile: string; model: string }>()
        const addModel = (profile: string, model: string) => {
          const p = profiles[profile]
          const key = p.provider + ":" + (p.workflow || model)
          if (!models.has(key)) {
            if (canList && p.provider === mediaProvider) profile = profileId
            models.set(key, { profile, model })
          }
          return key
        }
        const defaultKey = choices.includes(defaultProfile)
          ? addModel(defaultProfile, profiles[defaultProfile].model)
          : undefined
        for (const id of choices) addModel(id, profiles[id].model)
        for (const item of capabilities ?? []) addModel(profileId, item.id)
        const current = addModel(profileId, selectedModel)
        const model = capabilities?.find((m) => m.id === selectedModel)
        const operations = adapter === "openuncensored" && !video ? model?.operations : undefined
        const refs = adapter === "openrouter" ? model?.supported_parameters?.input_references : undefined
        const textOnly = operations?.length && !operations.includes("edit")
        const needsImage = video
          ? adapter === "openuncensored" || model?.required_input_modalities?.includes("image")
          : refs?.min > 0 || (operations?.length && !operations.includes("generate"))
        const supportsReference =
          adapter === "openrouter" && model
            ? video
              ? model.supported_frame_images?.includes("first_frame")
              : refs?.max > 0
            : !["xai", "venice", "minimax"].includes(adapter) && !textOnly
        const sources = new Map<string, string>()
        if (needsImage) sources.set("", "Choose a reference…")
        else {
          if (describe) sources.set("", "Character default")
          sources.set("none", "No reference")
        }
        if (chatCard?.portrait) sources.set("portrait", "Character portrait")
        if (file) sources.set("upload", file.name)
        let index = 0
        for (const m of p.page?.messages ?? []) {
          for (const j of m.media ?? []) {
            if (j.asset && j.modality === "image") {
              const model = j.model?.split("/").pop() || "Upload"
              sources.set(j.id, `Image ${++index} · ${model}`)
            }
          }
        }
        if (previous?.source && !sources.has(previous.source))
          sources.set(previous.source, "Saved reference")
        const source = !supportsReference
          ? "none"
          : sources.has(form.source)
            ? form.source
            : chatCard?.portrait &&
                (describe || needsImage) &&
                (needsImage || mediaTypes.includes(adapter))
              ? "portrait"
              : sources.keys().next().value
        const missing = needsImage && !source
        const reviewed = describe && form.reviewed !== undefined
        const cmd = {
          op: "generate" as const,
          session,
          kind,
          profile: profileId,
          describe,
          reviewed_prompt: reviewed ? form.reviewed : undefined,
          message: at,
          prompt: form.prompt || undefined,
          negative: form.negative || undefined,
          style: form.style || (previous && !describe ? "" : undefined),
          no_context: form.context === false,
          source: source === "none" ? "" : source || undefined,
          model: selectedModel,
          seed: form.seed ? Number(form.seed) : undefined,
        }
        return (
          <>
            <div className="paired media-pickers">
              <label>
                <Cpu aria-hidden />
                Model
                <select value={current} onChange={(e) => set("selection", models.get(e.target.value))}>
                  {[...models].map(([key, { profile, model }]) => (
                    <option key={key} value={key}>
                      {profiles[profile].workflow || model} · {profiles[profile].provider}
                      {key === defaultKey ? " (default)" : ""}
                    </option>
                  ))}
                </select>
              </label>
              {checking ? (
                <small role="status">Loading models…</small>
              ) : !supportsReference ? (
                <small>{referenceHint(operations) || "This model accepts text only."}</small>
              ) : (
                <div className="reference">
                  <div className="row">
                    <label htmlFor="reference-image">{symbol("Reference image")}Reference image</label>
                    <button
                      type="button"
                      className="draft"
                      aria-label="Upload reference"
                      onClick={() => referenceInput.current?.click()}
                    >
                      <Upload />
                      Upload
                    </button>
                    <input
                      hidden
                      ref={referenceInput}
                      type="file"
                      accept="image/png,image/webp,image/jpeg,image/gif"
                      aria-label="Reference file"
                      onChange={(event) => {
                        const next = event.target.files?.[0]
                        if (!next) return
                        setFile(next)
                        set("imported", undefined)
                        set("source", "upload")
                        event.target.value = ""
                      }}
                    />
                  </div>
                  <div className="row">
                    {source === "portrait" && chatCard && (
                      <Portrait name={chatCard.name} card={chatCard} />
                    )}
                    {source === "upload" && thumbnail && (
                      <img className="portrait" alt="Uploaded reference" src={thumbnail} />
                    )}
                    <select
                      id="reference-image"
                      value={source ?? ""}
                      onChange={(e) => set("source", e.target.value)}
                    >
                      {[...sources].map(([key, title]) => (
                        <option key={key} value={key} disabled={needsImage && !key}>
                          {title}
                        </option>
                      ))}
                    </select>
                  </div>
                </div>
              )}
            </div>
            {source === "upload" && (
              <small>The app adds this image to the chat when you generate.</small>
            )}
            {describe ? (
              <div className="scene">
                <div className="row" inert={checking || missing}>
                  <label htmlFor="scene-prompt">
                    {symbol(label)}
                    {label}
                  </label>
                  {reviewed
                    ? button("Edit scene", () => set("reviewed", undefined), "draft", <RotateCcw />)
                    : button(
                        "Generate prompt",
                        async () => {
                          const job = await command({ op: "media", command: { ...cmd, preview: true } })
                          set("reviewed", job.prompt)
                        },
                        "draft",
                        <Sparkles />,
                      )}
                </div>
                <textarea
                  id="scene-prompt"
                  rows={4}
                  disabled={busy}
                  placeholder={
                    video
                      ? "Describe the motion or use the current scene."
                      : "Describe a change or use the current scene."
                  }
                  value={reviewed ? form.reviewed : (form.prompt ?? "")}
                  onChange={(e) => set(reviewed ? "reviewed" : "prompt", e.target.value)}
                />
              </div>
            ) : (
              field("prompt", label, "", "area")
            )}
            {missing && <small>Select a reference image or upload one to continue.</small>}
            <details>
              <summary>Generation options</summary>
              {toggle("context", "Include chat context", true)}
              {form.context === false && (
                <small>The app omits chat history, memory and character defaults.</small>
              )}
              {Object.keys(media.styles).length > 0 &&
                pick(
                  "style",
                  "Style",
                  ["", ...Object.keys(media.styles)],
                  form.style ?? "",
                  (s) => s || (previous && !describe ? "Use the prompt as written" : "Default"),
                )}
              {field("negative", "Avoid")}
              {field("seed", "Seed", "", "number")}
              {nav("Manage " + kind + " models", undefined, title + " model")}
            </details>
            <div className="row media-actions" inert={checking || missing}>
              {describe ? (
                <small>
                  {reviewed
                    ? "The " + kind + " model uses your edits."
                    : "One chat request uses recent messages and memory."}
                </small>
              ) : (
                button(
                  "Review prompt",
                  async () => {
                    const job = await command({ op: "media", command: { ...cmd, preview: true } })
                    setResult(
                      [
                        job.model,
                        job.source && "Reference · " + (sources.get(job.source) ?? job.source),
                        job.prompt,
                        job.negative_prompt && "Avoid " + job.negative_prompt,
                      ]
                        .filter(Boolean)
                        .join("\n\n"),
                    )
                  },
                  "outline",
                  <FileSearch />,
                )
              )}
              {button(
                "Generate " + kind,
                async () => {
                  if (source === "upload") {
                    const reference =
                      form.imported ??
                      (
                        await command(
                          { op: "media", command: { op: "import", session, message: at } },
                          { upload: await upload(selected()) },
                        )
                      ).id
                    set("imported", reference)
                    cmd.source = reference
                  }
                  await command({ op: "media", command: cmd })
                  await done("The media job is in the queue.")
                },
                "primary",
              )}
            </div>
          </>
        )
      }
      case "Attach image":
        return (
          <>
            <label>
              Choose an image
              <input
                type="file"
                accept="image/png,image/webp,image/jpeg,image/gif"
                onChange={(e) => setFile(e.target.files?.[0])}
              />
            </label>
            {file &&
              button("Add to chat", async () => {
                await command(
                  { op: "media", command: { op: "import", session, message: at } },
                  { upload: await upload(file) },
                )
                await done("The image is in the chat.")
              })}
          </>
        )
      case "Message":
        return (
          <>
            {nav("Illustrate this message", undefined, "Image", { message }, <Image />)}
            {nav("Animate this message", undefined, "Video", { message }, <Video />)}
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
      case "Memory settings":
        return (
          more && (
            <>
              <p>These settings apply only to this chat.</p>
              {memoryControls(more.settings, more.interval)}
              {button(
                "Save memory settings",
                async () => {
                  await command({
                    op: "memory",
                    command: {
                      op: "configure",
                      session,
                      interval: Number(form.memory_interval ?? more.interval),
                      settings: JSON.stringify(memoryValues(more.settings)),
                    },
                  })
                  await refresh()
                  close()
                  flash("The app saved the memory settings.")
                },
                "primary",
              )}
            </>
          )
        )
      case "Memory": {
        if (!more) return <p>The app is loading memory.</p>
        const settings = more.settings
        const waiting = more.pending + " messages · " + more.words + " words · ~" + more.tokens + " tokens"
        const state = !settings.enabled
          ? "Off"
          : settings.paused || (!more.interval && !settings.word_interval && !settings.token_interval)
            ? "Manual"
            : more.due
              ? "Update due"
              : "Automatic"
        const dirty = form.summary !== undefined || form.facts !== undefined
        const reload = async () => {
          setMore(await command({ op: "memory", command: { op: "show", session } }))
          setForm({})
        }
        const revision = more.revision
        const action = async (op: "restore" | "update" | "index" | "purge") => {
          if (dirty && !confirm("Discard your unsaved memory edits?")) return
          if (op === "purge" && !confirm("Remove stored vectors for this chat?")) return
          abort.current = new AbortController()
          await command(
            {
              op: "memory",
              command:
                op === "restore"
                  ? { op, session, revision }
                  : op === "update"
                    ? { op, session, if_due: false }
                    : { op, session },
            },
            {},
            abort.current.signal,
          )
          await reload()
        }
        return (
          <>
            <div className="memory-status">
              <div className="row">
                <strong>{state}</strong>
                <span>
                  {more.total - more.pending} of {more.total} messages
                </span>
              </div>
              <progress
                aria-label="Summary coverage"
                max={more.total || 1}
                value={more.total - more.pending}
              />
              <small>
                {more.pending
                  ? waiting + " since the last summary"
                  : "The summary covers all messages."}
              </small>
            </div>
            {nav("Memory settings")}
            {field("summary", "Summary of this branch", more.memory.summary, "area")}
            {field("facts", "Chat facts · One per line", more.memory.facts.join("\n"), "area")}
            <small>
              {settings.enabled && settings.facts
                ? "Only this chat uses these facts."
                : "The app keeps these facts out of the prompt."}
            </small>
            {more.legacy_facts.some((fact: string) => !more.memory.facts.includes(fact)) &&
              button(
                "Copy earlier shared facts",
                () =>
                  set(
                    "facts",
                    [
                      ...new Set([
                        ...(form.facts ?? more.memory.facts.join("\n")).split("\n").filter(Boolean),
                        ...more.legacy_facts,
                      ]),
                    ].join("\n"),
                  ),
                "outline",
              )}
            {button(
              "Save memory",
              async () => {
                await command({
                  op: "memory",
                  command: {
                    op: "edit",
                    session,
                    revision,
                    summary: form.summary,
                    facts: form.facts,
                  },
                })
                await reload()
                flash("The app saved this chat’s memory.")
              },
              "primary",
            )}
            {settings.enabled &&
              more.pending > 0 &&
              button("Summarize now", () => action("update"), "outline")}
            {more.can_restore && button("Restore previous", () => action("restore"), "outline")}
            {settings.vectors && (
              <>
                <h3>Chat retrieval</h3>
                <small>
                  {settings.embedding_model
                    ? more.indexed + " of " + more.chunks + " chunks indexed"
                    : "Local search uses " + more.chunks + " chunks."}
                </small>
                {settings.embedding_model && button("Index chat", () => action("index"), "outline")}
              </>
            )}
            {more.has_vectors && button("Remove stored vectors", () => action("purge"), "outline")}
            {busy && <button onClick={() => abort.current?.abort()}>Cancel update</button>}
          </>
        )
      }
      case "Prompt and memory": {
        const prompt = h.config.prompt,
          fields = [
            "history_limit",
            "context_limit",
            "output_limit",
            "protocol_margin",
            "lore_budget",
            "example_budget",
            "note_depth",
          ]
        const labels = [
          "History limit",
          "Context limit",
          "Output limit",
          "Protocol margin",
          "Lore budget",
          "Example budget",
          "Note depth",
        ]
        const textKeys = ["main_instruction", "post_history_instruction", "note", "prefill"]
        const limits = fields.map(
          (k, i) =>
            matches(k + " " + labels[i]) &&
            field(k, labels[i], prompt[k] ?? (k === "note_depth" ? "" : 0), "number"),
        )
        const instructions = textKeys.map((k, i) => {
          const label = ["Main instruction", "Post history instruction", "Author’s note", "Prefill"][i]
          return matches(k + " " + label) && field(k, label, prompt[k], "area")
        })
        return (
          <>
            {search}
            <div className="paired">{limits.slice(0, 3)}</div>
            {matches(
              "Memory settings summaries facts memory interval word interval chat retrieval vectors embedding model",
            ) && (
              <details open={!!filter}>
                <summary>{symbol("Memory")}Memory settings</summary>
                <small>
                  New chats use these settings. Each existing chat keeps its own settings.
                </small>
                {memoryControls(h.config.memory_defaults, prompt.memory_interval ?? 20)}
              </details>
            )}
            {instructions.some(Boolean) && (
              <details open={!!filter}>
                <summary>{symbol("Instructions")}Instructions</summary>
                {instructions}
              </details>
            )}
            {limits.slice(3).some(Boolean) && (
              <details open={!!filter}>
                <summary>{symbol("Prompt budgets")}Prompt budgets</summary>
                <div className="paired">{limits.slice(3)}</div>
              </details>
            )}
            <details open={!!filter}>
              <summary>{symbol("Blocks and roles")}Blocks and roles</summary>
              {["note_role", "post_history_role"].map((k) => (
                <div key={k}>
                  {pick(
                    k,
                    k === "note_role" ? "Note role" : "Post history role",
                    ["system", "user", "assistant"],
                    form[k] ?? prompt[k] ?? "system",
                  )}
                </div>
              ))}
              {field("blocks", "Ordered prompt blocks (JSON)", pretty(prompt.blocks ?? []), "area")}
            </details>
            {button(
              "Save defaults",
              async () => {
                const updated: Data = {
                  ...prompt,
                  ...Object.fromEntries(
                    Object.entries(form).filter(([k]) => !k.startsWith("mem_")),
                  ),
                }
                if (
                  Object.keys(form).some((k) => k.startsWith("mem_") || k === "memory_interval")
                ) {
                  updated.memory = memoryValues(h.config.memory_defaults)
                  updated.memory_interval = Number(
                    form.memory_interval ?? prompt.memory_interval ?? 20,
                  )
                }
                fields.forEach((k) => {
                  if (updated[k] !== undefined)
                    updated[k] = updated[k] === "" ? null : Number(updated[k])
                })
                if (form.blocks !== undefined) updated.blocks = JSON.parse(form.blocks)
                await save({ prompt: updated })
              },
              "primary",
            )}
            <details>
              <summary>{symbol("SillyTavern preset")}SillyTavern preset</summary>
              {fileInput(".json")}
              {button("Import preset", async () => {
                const f = selected()
                if (!confirm("Replace the prompt defaults with " + f.name + "?")) return
                await command({ op: "config", command: { op: "preset" } }, { upload: await upload(f) })
                await done()
              })}
            </details>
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
            {!manage && session && nav("Overrides", "Plugin settings for this chat")}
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
              You must approve this change with the CLI. The request expires after five minutes.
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
            <div className="paired">
              {field("size", "Transcript size", localStorage.getItem("size") ?? 19, "number")}
              {field("space", "Message spacing", localStorage.getItem("space") ?? 36, "number")}
            </div>
            <div
              className="sample"
              style={{
                fontSize: Math.min(
                  32,
                  Math.max(16, Number(form.size ?? localStorage.getItem("size") ?? 19)),
                ),
                gap: Math.min(
                  88,
                  Math.max(14, Number(form.space ?? localStorage.getItem("space") ?? 36)),
                ),
              }}
            >
              <span>Who lights the lamp?</span>
              <span>Mira looks up at the tower.</span>
            </div>
            {button(
              "Save appearance",
              () => {
                if (form.size !== undefined && !(form.size >= 16 && form.size <= 32))
                  throw Error("Choose a text size from 16 to 32.")
                if (form.space !== undefined && !(form.space >= 14 && form.space <= 88))
                  throw Error("Choose a spacing from 14 to 88.")
                for (const k of ["size", "space"]) {
                  if (form[k]) {
                    localStorage.setItem(k, form[k])
                    document.documentElement.style.setProperty("--" + k, Number(form[k]) + "px")
                  }
                }
                close(true)
                flash("The browser saved your appearance.")
              },
              "primary",
            )}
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
    <aside
      className={title === "Image" ? "panel image-panel" : "panel"}
      aria-label={title}
      role={p.navigation ? "main" : undefined}
      inert={p.covered}
      tabIndex={-1}
      ref={root}
    >
      <header>
        {p.navigation}
        {p.back && (
          <button className="icon" aria-label="Back" onClick={() => close()}>
            <ChevronLeft />
          </button>
        )}
        <h2>{title}</h2>
        <button
          className="icon"
          aria-label={p.navigation ? "Return to chat" : "Close panel"}
          onClick={() => close(true)}
        >
          <X />
        </button>
      </header>
      <div
        className="panel-body"
        inert={
          busy &&
          (generation || ["Connect provider", "Provider options", "Edit character"].includes(title))
        }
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
