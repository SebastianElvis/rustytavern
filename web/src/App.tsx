import { Children, memo, useEffect, useState, useRef, useLayoutEffect } from "react"
import { createRoot } from "react-dom/client"
import Markdown from "react-markdown"
import remarkGfm from "remark-gfm"
import { remarkHighlightMark } from "remark-highlight-mark"
import rehypeHighlight from "rehype-highlight"
import {
  BookUser,
  Cpu,
  Library,
  Search,
  Settings,
  Plus,
  ChevronLeft,
  ChevronRight,
  ChevronDown,
  ArrowUp,
  RotateCw,
  Ellipsis,
  Brain,
  FileSearch,
  Download,
  PenLine,
  TextCursorInput,
  Trash2,
  SlidersHorizontal,
  Menu,
  Square,
  X,
  ArrowDown,
  PanelLeft,
  Wrench,
  Paperclip,
  Image as ImageIcon,
  Images,
  Video,
  Check,
  TriangleAlert,
} from "lucide-react"
import {
  request,
  type Card,
  type Failure,
  type Home,
  type Page,
  type Data,
  type Command,
  type Message,
  type Request,
  call,
  active,
  events,
} from "./client"
import { Panel, type Screen } from "./Panel"
import "./style.css"

function Brand() {
  return (
    <div className="brand">
      <svg
        width="32"
        height="38"
        viewBox="0 0 30 38"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinejoin="round"
      >
        <path d="M11 9Q8 -1 19 3Q22 4 19 9M3 15L10 9H20L27 15ZM6 15L9 32H21L24 15M6 34H24" />
        <path fill="currentColor" d="M15 20Q22 28 15 29Q9 28 15 20Z" />
      </svg>
      RustyTavern
    </div>
  )
}
const portraits = new Map<string, { users: number; image: Promise<string> }>()
export const Prose = memo(function Prose({ text }: { text: string }) {
  return (
    <div className="prose">
      <Markdown
        remarkPlugins={[remarkGfm, remarkHighlightMark]}
        remarkRehypeOptions={{
          handlers: {
            highlight: (state, node) => ({
              type: "element",
              tagName: "mark",
              properties: {},
              children: state.all(node),
            }),
          },
        }}
        rehypePlugins={[rehypeHighlight]}
        components={{
          p: ({ children }) => (
            <p>
              {Children.map(children, (child) =>
                typeof child === "string"
                  ? child.split(/("[^"\n]+"|“[^”\n]+”|「[^」\n]+」)/u).map((part, i) =>
                      i % 2 ? (
                        <span className="dialogue" key={i}>
                          {part}
                        </span>
                      ) : (
                        part
                      ),
                    )
                  : child,
              )}
            </p>
          ),
          img: ({ alt }) => <span>{alt}</span>,
          a: ({ href, children }) => (
            <a href={href} target="_blank" rel="noreferrer">
              {children}
            </a>
          ),
        }}
      >
        {text}
      </Markdown>
    </div>
  )
})

export function Portrait({
  name,
  user = false,
  card,
}: {
  name: string
  user?: boolean
  card?: Pick<Card, "id" | "format">
}) {
  const [src, setSrc] = useState("")
  useEffect(() => {
    setSrc("")
    if (!card || user || card.format === "json") return
    const id = card.id
    let disposed = false
    const entry = portraits.get(id) ?? {
      users: 0,
      image: request("portraits/" + id)
        .then((r) => r.blob())
        .then((blob) => URL.createObjectURL(blob))
        .catch(() => ""),
    }
    entry.users++
    portraits.set(id, entry)
    entry.image.then((url) => {
      if (!disposed) setSrc(url)
    })
    return () => {
      disposed = true
      if (!--entry.users) {
        portraits.delete(id)
        entry.image.then((url) => URL.revokeObjectURL(url))
      }
    }
  }, [card?.id, user])
  const art = user
    ? "rowan"
    : name === "Mira" || name === "Lumen"
      ? "mira"
      : ["sun", "moon", "mira"][name.length % 3]
  return (
    <img className="portrait" alt="" src={src || "/assets/" + art + ".svg"} onError={() => setSrc("")} />
  )
}
const destinations = {
  new: ["New chat", Plus],
  characters: ["Characters", BookUser],
  models: ["Models", Cpu],
  library: ["Library", Library],
  settings: ["App settings", Settings],
} as const
type Destination = keyof typeof destinations
function currentPage() {
  const key = new URLSearchParams(location.search).get("page")
  return key && Object.hasOwn(destinations, key) ? (key as Destination) : undefined
}
const shortcuts = [
  "New chat",
  "Characters",
  "Model",
  "Tools",
  "Memory",
  "Worldbooks",
  "Inspect prompt",
  "Export",
  "Continue",
  "Write as me",
  "Regenerate",
  "Chat settings",
  "App settings",
]
for (const key of ["size", "space"]) {
  const value = localStorage.getItem(key)
  if (value) document.documentElement.style.setProperty("--" + key, Number(value) + "px")
}
const homeRequest = call<Home>("bootstrap")
function approvalQuestion(name: string, call: string) {
  const tool = call.split(" ", 1)[0]
  try {
    const input = JSON.parse(call.slice(tool.length))
    if (tool === "read_skill" && typeof input.name === "string") {
      return input.path
        ? "Can " + name + " read " + input.path + " from the " + input.name + " skill?"
        : "Can " + name + " read the " + input.name + " skill?"
    }
    if (tool === "web_fetch" && typeof input.url === "string")
      return "Can " + name + " open " + new URL(input.url).host + "?"
  } catch {
    // The tool can use plain text arguments.
  }
  const [server, operation] = tool.split("__", 2)
  return "Can " + name + " run " + (operation ? operation + " on " + server : tool) + "?"
}
export function FailureMessage({ error }: { error: Failure }) {
  const hints: Record<string, string> = {
    provider_auth: "The provider rejected the API key. Check the provider type and key.",
    provider_credit: "The provider requires more credit.",
    provider_rate_limit: "The provider limits the request rate. Try again later.",
    provider_transport: "Check the endpoint and the network connection.",
    provider_http: "Check the API path and the model ID.",
    invalid_provider_stream: "The response does not match the selected provider protocol.",
    unsupported_behavior: "Open the card diagnostics to see the unsupported rules.",
    invalid_input: "Check the required fields and their values.",
    stale_settings: "The app detected a newer version of the settings.",
  }
  const detail = error.detail ?? hints[error.code ?? ""]
  return (
    <>
      {error.message}
      {(detail || error.code || error.status) && (
        <details>
          <summary>Show details</summary>
          {detail && <div>{detail}</div>}
          <code>
            {[error.code, error.status && "Local HTTP " + error.status].filter(Boolean).join(" · ")}
          </code>
        </details>
      )}
    </>
  )
}
function MediaResult({
  job,
  setJob,
  regenerate,
}: {
  job: Data
  setJob: (job: Data) => void
  regenerate?: () => void
}) {
  const [url, setUrl] = useState("")
  const [error, setError] = useState("")
  const active = job.status === "queued" || job.status === "running"
  const path = "media/" + job.id
  useEffect(() => {
    const controller = new AbortController()
    const signal = controller.signal
    let objectUrl = ""
    async function load() {
      if (active) {
        await events(
          path,
          (update) => {
            if (!signal.aborted) setJob(update)
          },
          signal,
        )
      } else if (job.asset) {
        const file = await (await request(path, undefined, signal)).blob()
        if (!signal.aborted) {
          objectUrl = URL.createObjectURL(file)
          setUrl(objectUrl)
        }
      }
    }
    load().catch((e) => {
      if (!signal.aborted) setError(e.message)
    })
    return () => {
      controller.abort()
      if (objectUrl) URL.revokeObjectURL(objectUrl)
    }
  }, [active, path])
  if (active || (job.asset && !url && !error)) {
    const kind = job.modality
    const label = !active ? "Loading" : job.status === "queued" ? "Queued" : "Generating"
    const seconds = Math.max(0, Math.floor((Date.now() - job.created_at_ms) / 1000))
    const percent =
      job.progress == null ? undefined : Math.min(100, Math.max(0, Math.floor(job.progress)))
    return (
      <figure className="media working">
        <div className="media-state">
          {kind === "video" ? <Video aria-hidden /> : <Images aria-hidden />}
          <div>
            <strong role="status">
              {label} {kind}
            </strong>
            <small>
              {job.model?.split("/").pop() || "Upload"} · {Math.floor(seconds / 60)}:
              {String(seconds % 60).padStart(2, "0")}
            </small>
          </div>
          {active && (
            <button
              className="stop"
              title="The provider can still charge for this job."
              onClick={() =>
                call("commands", {
                  command: { op: "media", command: { op: "cancel", id: job.id } },
                })
                  .then(setJob)
                  .catch((e) => setError(e.message))
              }
            >
              Cancel
            </button>
          )}
        </div>
        <div className="media-meter">
          <div role="progressbar" aria-label={label + " " + kind} aria-valuenow={percent}>
            <span style={{ width: percent == null ? undefined : percent + "%" }} />
          </div>
          {percent != null && <b>{percent}%</b>}
        </div>
        {error && <p role="alert">{error}</p>}
      </figure>
    )
  }
  return (
    <figure className="media">
      {url &&
        (job.modality === "image" ? (
          <img src={url} alt={job.prompt || "Uploaded image"} />
        ) : (
          <video src={url} controls playsInline preload="metadata" />
        ))}
      <figcaption>
        <details>
          <summary>
            {job.model || "Upload"} · {job.status}
          </summary>
          <p>{job.prompt}</p>
          {job.negative_prompt && <p>Avoid {job.negative_prompt}</p>}
          <small>
            {job.id} {job.seed != null && " · Seed " + job.seed}
          </small>
          {job.asset && (
            <button
              onClick={() =>
                call("commands", {
                  command: {
                    op: "media",
                    command: { op: "share", id: job.id, off: job.send_to_model },
                  },
                })
                  .then(setJob)
                  .catch((e) => setError(e.message))
              }
            >
              {job.send_to_model ? "Stop sharing with chat model" : "Share with chat model"}
            </button>
          )}
        </details>
        {job.origin !== "uploaded" && job.prompt && (
          <button
            className="regenerate"
            aria-label={"Regenerate " + job.modality}
            title="The provider can charge for a new result. The original stays in the chat."
            disabled={!regenerate}
            onClick={regenerate}
          >
            <RotateCw aria-hidden />
            Regenerate
          </button>
        )}
        {url && (
          <a href={url} download={job.id + "." + job.asset.mime.split("/")[1]}>
            Save
          </a>
        )}
      </figcaption>
      {(error || job.error) && <p role="alert">{error || job.error.message}</p>}
    </figure>
  )
}

function App() {
  const [home, setHome] = useState<Home>(),
    [page, setPage] = useState<Page>(),
    [offline, setOffline] = useState<Failure>()
  const menu = useRef<HTMLDivElement>(null)
  const [menuChat, setMenuChat] = useState<string>()
  const [destination, setDestination] = useState(currentPage)
  const [screens, setScreens] = useState<Screen[]>([]),
    [rail, setRail] = useState(false),
    [search, setSearch] = useState(false),
    [filter, setFilter] = useState("")
  const [draft, setDraft] = useState(""),
    [busy, setBusy] = useState(false),
    [notice, setNotice] = useState(""),
    [error, setError] = useState<Failure>()
  const [run, setRun] = useState(""),
    [reply, setReply] = useState(""),
    [pending, setPending] = useState<string[][]>([]),
    [steps, setSteps] = useState<{
      items: string[]
      updates: number
      partial: boolean
    }>()
  const [away, setAway] = useState(false),
    [verbose, setVerbose] = useState(false)
  const scroll = useRef<HTMLDivElement>(null),
    composer = useRef<HTMLTextAreaElement>(null),
    follow = useRef(true),
    opener = useRef<HTMLElement | null>(null)
  const chosen = useRef(""),
    drafts = useRef(new Map<string, string>()),
    key = useRef({ text: "", id: "", session: "" })
  const [narrow, setNarrow] = useState(window.innerWidth <= 800)
  useEffect(() => {
    const resize = () => {
      menu.current?.hidePopover()
      setNarrow(window.innerWidth <= 800)
      if (window.innerWidth > 960) setRail(false)
    }
    window.addEventListener("resize", resize)
    return () => window.removeEventListener("resize", resize)
  }, [])
  const connected = Object.keys(home?.config.providers ?? {}).length > 0
  const ready = !!home?.config.chat_model
  const next = !ready
    ? connected
      ? "Chat model"
      : "Connect provider"
    : !home?.cards.length
      ? "Characters"
      : !home.personas.length
        ? "Create persona"
        : "New chat"
  const rootTitle = destination === "new" ? next : destination && destinations[destination][0]
  const screen = screens.at(-1) ?? (rootTitle ? { title: rootTitle, data: {} } : undefined),
    inline = screen && ["Image", "Video", "Attach image"].includes(screen.title),
    fullPage = !!destination || screens[0]?.title === "Chat settings",
    nested = screens.length > (destination ? 0 : 1),
    chat = page?.session,
    id = chat?.id ?? "",
    messages = page?.messages ?? [],
    last = messages.at(-1)
  useEffect(() => {
    document.title = fullPage && screen ? screen.title + " · RustyTavern" : "RustyTavern"
  }, [fullPage, screen?.title])
  const writingAsUser = page?.last?.mode === "impersonate"
  const cardFor = (cid?: string) =>
    home?.cards.find((c) => c.id === cid) ?? home?.removed_cards?.find((c) => c.id === cid)
  const character = (cid: string) => cardFor(cid)?.name || "Character"
  const name = character(chat?.character_id ?? ""),
    persona = home?.personas.find((p) => p.id === chat?.persona_id)?.name ?? "You"
  const open = (title: string, data: Data = {}) => {
    if (!screen) opener.current = document.activeElement as HTMLElement
    setRail(false)
    setError(undefined)
    setScreens((s) =>
      s.at(-1)?.title === title
        ? s
        : [
            ...(inline && ["Image", "Video", "Attach image"].includes(title) ? s.slice(0, -1) : s),
            { title, data },
          ],
    )
  }
  function visit(key?: Destination, push = true) {
    if (push && key !== destination) history.pushState(null, "", key ? "?page=" + key : "/")
    if (!screen && key) opener.current = document.activeElement as HTMLElement
    setDestination(key)
    setScreens([])
    setRail(false)
    setError(undefined)
  }
  function close(all = false, provider?: string) {
    setError(undefined)
    if (!all && nested)
      return setScreens((s) => {
        const stack = s.slice(0, -1)
        const parent = stack.at(-1)
        if (provider && parent)
          stack[stack.length - 1] = { ...parent, data: { ...parent.data, provider } }
        return stack
      })
    visit()
    requestAnimationFrame(() =>
      opener.current?.isConnected ? opener.current.focus() : composer.current?.focus(),
    )
  }
  function flash(text: string) {
    setNotice(text)
    setTimeout(() => setNotice((t) => (t === text ? "" : t)), 3200)
  }
  function fail(e: unknown) {
    setError(e instanceof Error ? e : Error("The operation failed."))
  }
  async function act(fn: () => Promise<unknown>) {
    if (busy) return
    setBusy(true)
    setError(undefined)
    try {
      await fn()
    } catch (e) {
      fail(e)
    } finally {
      setBusy(false)
    }
  }
  async function load(session: string) {
    const data = await call<Page>("sessions/" + session)
    if (session !== chosen.current) return
    setPage(data)
    if (active(data.last)) setRun(data.last!.id)
    return data
  }
  async function choose(session: string, initial = false) {
    drafts.current.set(id, draft)
    chosen.current = session
    sessionStorage.setItem("chat", session)
    setDraft(drafts.current.get(session) ?? "")
    if (!initial) visit()
    setPage(undefined)
    setReply("")
    setRun("")
    setPending([])
    setSteps(undefined)
    setError(undefined)
    follow.current = true
    setAway(false)
    if (session) {
      await load(session)
      requestAnimationFrame(() => composer.current?.focus())
    }
  }
  async function refresh(session?: string) {
    const h = await call<Home>("bootstrap")
    setHome(h)
    if (session !== undefined && session !== id) await choose(session)
    else if (id) await load(id)
  }
  useEffect(() => {
    homeRequest
      .then(async (h) => {
        setHome(h)
        const saved = sessionStorage.getItem("chat")
        if (saved) {
          try {
            await choose(saved, true)
            return
          } catch {
            sessionStorage.removeItem("chat")
          }
        }
        if (h.sessions.length) await choose(h.sessions[0].id, true)
      })
      .catch((e) => setOffline(e))
  }, [])
  useEffect(() => {
    function focus() {
      if (!busy && !run && !screen && !page?.before) refresh().catch(fail)
    }
    function esc(e: KeyboardEvent) {
      if (e.key === "Escape" && !menu.current?.matches(":popover-open")) {
        if (rail) setRail(false)
        else if (screen) close()
      }
    }
    const pop = () => visit(currentPage(), false)
    window.addEventListener("popstate", pop)
    window.addEventListener("focus", focus)
    window.addEventListener("keydown", esc)
    return () => {
      window.removeEventListener("popstate", pop)
      window.removeEventListener("focus", focus)
      window.removeEventListener("keydown", esc)
    }
  })
  useEffect(() => {
    if (!run || !id) return
    const controller = new AbortController(),
      signal = controller.signal
    const path = "generations/" + run
    async function listen() {
      const items: string[] = [],
        tools: number[] = []
      let gap = false,
        partial = false,
        thinking = false,
        updates = 0
      setReply("")
      setPending([])
      setSteps(undefined)
      try {
        const initial = await call(path, undefined, signal)
        if (signal.aborted) return
        setPending(initial.pending ?? [])
        await events(
          path,
          ({ type, text, missed_events }) => {
            if (signal.aborted) return
            const missed = type === "gap" || missed_events
            if (missed) {
              gap = partial = true
              thinking = false
              tools.length = 0
            }
            if (type === "text_delta" && !gap) setReply((t) => t + text)
            if (type === "draft_reset") {
              gap = false
              setReply(text)
            }
            if (type === "tool_approval")
              call(path, undefined, signal)
                .then((g) => !signal.aborted && setPending(g.pending ?? []))
                .catch(() => {})
            const reasoning = type === "reasoning_delta" || type === "thinking"
            const activity = text && (reasoning || ["tool_call", "tool_result", "source"].includes(type))
            if (activity) {
              updates++
              if (type === "tool_call") tools.push(items.length)
              if (reasoning && thinking) items[items.length - 1] += text
              else if (type === "tool_result" && tools.length) items[tools.pop()!] += "\n" + text
              else items.push((reasoning ? "Thinking" : type.replaceAll("_", " ")) + " · " + text)
            }
            if (activity || missed) setSteps({ items: items.slice(), updates, partial })
            thinking = reasoning && !!text
          },
          signal,
        )
        let g = await call(path, undefined, signal)
        while (active(g) && !signal.aborted) {
          setReply(g.draft)
          setPending(g.pending ?? [])
          await new Promise((r) => setTimeout(r, 400))
          g = await call(path, undefined, signal)
        }
        if (signal.aborted) return
        setPending([])
        setReply("")
        setRun("")
        if (g.mode === "impersonate" && g.status === "completed") setDraft(g.draft)
        if (g.error) setError(g.error)
        await load(id).catch(fail)
        if (g.status !== "completed" || g.mode === "impersonate") return
        const memory = await command({
          op: "memory",
          command: { op: "show", session: id },
        }).catch(fail)
        if (
          memory?.settings?.vectors &&
          memory.settings.embedding_model &&
          memory.indexed < memory.chunks
        )
          await command({
            op: "memory",
            command: { op: "index", session: id },
          }).catch(fail)
        if (memory && memory.due)
          await command(
            {
              op: "memory",
              command: { op: "update", session: id, if_due: true },
            },
            { expected_version: memory.version },
          ).catch(fail)
      } catch {
        if (signal.aborted) return
        setError(Error("The connection stopped. The app will check the saved reply."))
        setTimeout(() => {
          if (signal.aborted) return
          setError(undefined)
          listen()
        }, 1500)
      }
    }
    listen()
    return () => controller.abort()
  }, [run, id])
  useEffect(() => {
    if (!run || !pending.length) return
    const controller = new AbortController()
    const timer = setInterval(
      () =>
        call("generations/" + run, undefined, controller.signal)
          .then((g) => setPending(g.pending ?? []))
          .catch(() => {}),
      1500,
    )
    return () => {
      clearInterval(timer)
      controller.abort()
    }
  }, [run, pending.length])
  useLayoutEffect(() => {
    if (follow.current && scroll.current) scroll.current.scrollTop = scroll.current.scrollHeight
  }, [messages, reply, steps, pending, fullPage])
  useLayoutEffect(() => {
    if (composer.current) {
      const t = composer.current
      t.style.height = "auto"
      t.style.height = t.scrollHeight + "px"
    }
  }, [draft, fullPage, inline])
  async function command(cmd: Command, extra: Partial<Request> = {}, signal?: AbortSignal) {
    const request: Request = {
      expected_version: chat?.version,
      previous_title: chat?.title,
      settings_tag: home?.tag,
      command: cmd,
      ...extra,
    }
    return call("commands", request, signal)
  }
  async function start(
    mode: "chat" | "regenerate" | "impersonate" | "continue",
    version = chat?.version,
  ) {
    if (!id || run) return
    if (mode === "impersonate" && draft && !confirm("Replace the current draft?")) return
    const text = draft.trim()
    if (mode === "chat" && !text) return
    if (key.current.text !== text || key.current.session !== id)
      key.current = { text, session: id, id: crypto.randomUUID() }
    const result = await command(
      mode === "chat"
        ? {
            op: "chat",
            session: id,
            input: { message: text },
            idempotency_key: key.current.id,
          }
        : { op: "session", command: { op: mode, session: id } },
      { expected_version: version },
    )
    if (mode === "chat") {
      setDraft("")
      key.current.text = ""
    }
    setRun(result.generation_id)
    follow.current = true
    setAway(false)
    close(true)
    await load(id)
  }
  function action(title: string) {
    if (title === "Continue" || title === "Write as me" || title === "Regenerate")
      return act(() =>
        start(
          title === "Continue" ? "continue" : title === "Write as me" ? "impersonate" : "regenerate",
        ),
      )
    open(title)
  }
  async function select(at: string) {
    await command({
      op: "session",
      command: { op: "branch", session: id, at },
    })
    setSteps(undefined)
    await load(id)
  }
  async function earlier() {
    const root = scroll.current!,
      height = root.scrollHeight
    const older = await call<Page>(
      "sessions/" + id + "?version=" + chat?.version + "&before=" + encodeURIComponent(page!.before!),
    )
    setPage({ ...older, messages: [...older.messages, ...messages] })
    requestAnimationFrame(() => {
      root.scrollTop += root.scrollHeight - height
    })
  }
  async function decide(allow: boolean) {
    const path = "generations/" + run
    try {
      await call(path + "/approvals", { call_id: pending[0][0], allow })
    } finally {
      const s = await call(path)
      setPending(s.pending ?? [])
    }
  }
  function updateMedia(job: Data, append = false) {
    setPage(
      (p) =>
        p && {
          ...p,
          messages: p.messages.map((m) =>
            m.id === job.message_id && job.session_id === p.session.id
              ? {
                  ...m,
                  media:
                    append && !m.media.some((old) => old.id === job.id)
                      ? [...m.media, job]
                      : m.media.map((old) => (old.id === job.id ? job : old)),
                }
              : m,
          ),
        },
    )
  }
  function message(m: Message) {
    const self = m.role === "user",
      speaker = self ? persona : m.role === "system" ? "System" : name
    const i = m.alternatives.indexOf(m.id),
      latest = m === last,
      hidden = chat?.hidden.includes(m.id)
    return (
      <article key={m.id} className={m.role}>
        <Portrait name={speaker} user={self} card={cardFor(chat?.character_id)} />
        <div className="content">
          <div className="byline">
            <b>{speaker}</b>
            {self && <small>You</small>}
            {hidden && <small>Hidden from the prompt</small>}
            {(!latest || run) && (
              <button
                className="icon msg-menu"
                aria-label={"Actions for " + speaker}
                onClick={() => open("Message", { message: m })}
              >
                <Ellipsis />
              </button>
            )}
          </div>
          <Prose text={m.text} />
          {m.media?.map((job) => (
            <MediaResult
              key={job.id}
              job={job}
              setJob={updateMedia}
              regenerate={
                busy ||
                m.media.some(
                  (item) =>
                    item.modality === job.modality && ["queued", "running"].includes(item.status),
                )
                  ? undefined
                  : () =>
                      act(async () => {
                        const next = await command({
                          op: "media",
                          command: { op: "regenerate", id: job.id },
                        })
                        updateMedia(next, true)
                        flash("The media job is in the queue.")
                      })
              }
            />
          ))}
          {!run && latest && (
            <div className="reply-buttons">
              {m.alternatives.length > 1 && (
                <>
                  <button
                    className="icon"
                    aria-label="Previous alternative"
                    disabled={!i}
                    onClick={() => act(() => select(m.alternatives[i - 1]))}
                  >
                    <ChevronLeft />
                  </button>
                  <strong>
                    {i + 1} of {m.alternatives.length}
                  </strong>
                  <button
                    className="icon"
                    aria-label="Next alternative"
                    disabled={i === m.alternatives.length - 1}
                    onClick={() => act(() => select(m.alternatives[i + 1]))}
                  >
                    <ChevronRight />
                  </button>
                  <i />
                </>
              )}
              {(self || m.parent_id) && (
                <button onClick={() => action("Regenerate")}>
                  <RotateCw />
                  {self ? "Retry" : "Regenerate"}
                </button>
              )}
              <button
                className="icon"
                aria-label="Message actions"
                onClick={() => open("Message", { message: m })}
              >
                <Ellipsis />
              </button>
            </div>
          )}
        </div>
      </article>
    )
  }
  if (!home || offline)
    return (
      <div className="start">
        <Brand />
        {offline ? (
          <div role="alert">
            <FailureMessage error={offline} />
          </div>
        ) : (
          <p>Opening your chats…</p>
        )}
      </div>
    )
  const matches = shortcuts.filter(
    (x) => draft.startsWith("/") && x.toLowerCase().startsWith(draft.slice(1).toLowerCase()),
  )
  const canKeep =
    page?.last &&
    !run &&
    ["failed", "cancelled", "interrupted"].includes(page.last.status) &&
    page.last.draft &&
    !page.last.accepted_message &&
    page.last.mode === "reply"
  const alert = error && (
    <div role="alert" className="alert">
      <TriangleAlert />
      <div>
        <FailureMessage error={error} />
        <button
          onClick={() =>
            act(async () => {
              await refresh()
              close(true)
            })
          }
        >
          Refresh
        </button>
      </div>
      <button aria-label="Dismiss" className="icon" onClick={() => setError(undefined)}>
        <X />
      </button>
    </div>
  )
  function link(key: Destination) {
    const [label, Icon] = destinations[key]
    return (
      <button
        key={key}
        className={key}
        aria-current={destination === key ? "page" : undefined}
        onClick={() => visit(key)}
      >
        <Icon />
        {label}
      </button>
    )
  }
  const navigation = (
    <button className="icon hamburger" aria-label="Toggle navigation" onClick={() => setRail(!rail)}>
      {rail ? <PanelLeft /> : <Menu />}
    </button>
  )
  const panel = screen && (
    <Panel
      key={(destination ?? "") + screens.length + screen.title}
      {...{
        home,
        screen,
        chat,
        page,
        draft,
        open,
        close,
        refresh,
        command,
        act,
        start,
        select,
        flash,
        busy,
        alert,
      }}
      back={nested}
      navigation={fullPage ? navigation : undefined}
      covered={rail && fullPage}
    />
  )
  function chatActions(session?: string) {
    return (
      <button
        className="icon"
        aria-label={session ? "Chat actions" : "More actions"}
        popoverTarget="chat-actions"
        disabled={busy}
        onClick={(e) => {
          setMenuChat(session)
          const { top, bottom, right } = e.currentTarget.getBoundingClientRect()
          const above = top > innerHeight - bottom
          const style = menu.current!.style
          style.right = Math.max(8, innerWidth - right) + "px"
          style.top = above ? "auto" : bottom + 4 + "px"
          style.bottom = above ? innerHeight - top + 4 + "px" : "auto"
          style.maxHeight = Math.max(top, innerHeight - bottom) - 12 + "px"
        }}
      >
        <Ellipsis />
      </button>
    )
  }
  function item(title: string, Icon: typeof Wrench) {
    return (
      <button
        onClick={() => {
          menu.current?.hidePopover()
          if (menuChat && menuChat !== id) return act(() => choose(menuChat).then(() => open(title)))
          visit()
          open(title)
        }}
      >
        <Icon />
        {title}
      </button>
    )
  }
  function tool(label: string, Icon: typeof Wrench, compact = false) {
    const active = screen?.title === label
    return (
      <button
        type="button"
        aria-label={label}
        title={label}
        aria-pressed={active}
        disabled={busy || (label !== "Tools" && (!last || !!run))}
        onClick={() => (active ? close(true) : open(label))}
      >
        <Icon />
        {!compact && <span>{label}</span>}
      </button>
    )
  }
  return (
    <div
      className={
        "app " +
        (rail ? "toggle " : "") +
        (fullPage ? "page-open" : screen && !inline ? "panel-open" : "")
      }
    >
      {rail && (
        <button className="scrim" aria-label="Close navigation" onClick={() => setRail(false)} />
      )}
      <aside className="rail" inert={narrow && !!screen && !inline && !fullPage}>
        <Brand />
        {link("new")}
        {link("characters")}
        {link("models")}
        {link("library")}
        <div className="section">
          <b>Recent chats</b>
          <button
            className="icon"
            aria-label="Search chats"
            onClick={() => {
              setSearch(!search)
              setFilter("")
            }}
          >
            <Search />
          </button>
        </div>
        {search && (
          <input
            autoFocus
            placeholder="Find a chat"
            aria-label="Find a chat"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
          />
        )}
        <nav onScroll={() => menu.current?.hidePopover()}>
          {home.sessions
            .filter((c) =>
              ((c.title ?? "") + character(c.character_id)).toLowerCase().includes(filter.toLowerCase()),
            )
            .map((c) => (
              <div className={"recent " + (!fullPage && c.id === id ? "selected" : "")} key={c.id}>
                <button onClick={() => act(() => choose(c.id))}>
                  <Portrait name={character(c.character_id)} card={cardFor(c.character_id)} />
                  <span>
                    <b>{c.title || character(c.character_id)}</b>
                    <small>{c.title ? character(c.character_id) : c.model}</small>
                  </span>
                </button>
                {chatActions(c.id)}
              </div>
            ))}
          {home.sessions.length > 0 && home.sessions.length % 50 === 0 && (
            <button
              onClick={() =>
                act(async () => {
                  const data = await call<Home>("bootstrap?offset=" + home.sessions.length)
                  if (!data.sessions.length) flash("You reached the first chat.")
                  setHome({
                    ...home,
                    sessions: [...home.sessions, ...data.sessions],
                  })
                })
              }
            >
              Older chats
            </button>
          )}
          {!home.sessions.length && <p className="muted">Your chats will appear here.</p>}
        </nav>
        {link("settings")}
      </aside>
      <main inert={fullPage || (narrow && !!((screen && !inline) || rail))}>
        <header>
          {navigation}
          {chat ? (
            <>
              <div className="title">
                <h1>{chat.title || name}</h1>
                <small>
                  {name} · You play {persona}
                </small>
              </div>
              <button className="model" onClick={() => open("Model")}>
                <span>{chat.model}</span>
                <ChevronDown />
              </button>
            </>
          ) : (
            <div className="title">New chat</div>
          )}
          <button
            className="outline"
            aria-label="Chat settings"
            disabled={!chat}
            title={chat ? "Chat settings" : "Open a chat to change its settings."}
            onClick={() => open("Chat settings")}
          >
            <SlidersHorizontal />
            <span>Chat settings</span>
          </button>
          {chat && chatActions()}
        </header>
        {chat ? (
          <>
            <div
              ref={scroll}
              className="scroll"
              onScroll={(e) => {
                const el = e.currentTarget
                follow.current = el.scrollHeight - el.scrollTop - el.clientHeight < 65
                setAway(!follow.current)
              }}
            >
              <div className="transcript">
                {page?.before && <button onClick={() => act(earlier)}>Earlier messages</button>}
                {!messages.length && <p className="muted">Write the first message to {name}.</p>}
                {messages.map(message)}
                {steps && (
                  <details
                    className="activity"
                    open={verbose}
                    onToggle={(e) => setVerbose(e.currentTarget.open)}
                  >
                    <summary>
                      Activity · {steps.items.length} {steps.items.length === 1 ? "step" : "steps"}
                      {steps.partial && " · Partial"}
                    </summary>
                    <small>
                      {steps.updates} {steps.updates === 1 ? "update" : "updates"} received
                    </small>
                    {steps.items.map((s, i) => (
                      <pre key={i}>{s}</pre>
                    ))}
                  </details>
                )}
                {run && (!pending.length || reply) && (
                  <article className={writingAsUser ? "user" : "assistant"}>
                    <Portrait
                      name={writingAsUser ? persona : name}
                      user={writingAsUser}
                      card={cardFor(chat.character_id)}
                    />
                    <div className="content">
                      <div className="byline">
                        <b>{writingAsUser ? persona : name}</b>
                        {writingAsUser && <small>You</small>}
                      </div>
                      <Prose text={reply || "Thinking…"} />
                    </div>
                  </article>
                )}
                {canKeep && (
                  <div className="permission">
                    <b>Partial reply</b>
                    <Prose text={page!.last!.draft} />
                    <button
                      className="outline"
                      onClick={() =>
                        act(async () => {
                          await command({
                            op: "session",
                            command: {
                              op: "accept_draft",
                              session: id,
                              generation: page!.last!.id,
                            },
                          })
                          await load(id)
                        })
                      }
                    >
                      Keep partial reply
                    </button>
                  </div>
                )}
              </div>
            </div>
            <div className="dock">
              {away && (
                <button
                  className="latest"
                  onClick={() => {
                    scroll.current!.scrollTop = scroll.current!.scrollHeight
                  }}
                >
                  <ArrowDown />
                  Latest reply
                </button>
              )}
              {pending.length > 0 && (
                <div className="permission" role="region" aria-label="Tool approval">
                  <b>{approvalQuestion(name, pending[0][1])}</b>
                  <details>
                    <summary>Tool arguments</summary>
                    <pre>{pending[0][1]}</pre>
                  </details>
                  <small>{pending.length} pending · This decision applies to one call.</small>
                  <div className="row">
                    <button className="outline" onClick={() => act(() => decide(false))}>
                      Deny
                    </button>
                    <button className="primary" onClick={() => act(() => decide(true))}>
                      Allow once
                    </button>
                  </div>
                </div>
              )}
              {!screen && alert}
              {!inline && !run && matches.length > 0 && (
                <div className="slash">
                  {matches.map((s) => (
                    <button
                      key={s}
                      onClick={() => {
                        setDraft("")
                        action(s)
                      }}
                    >
                      {s}
                    </button>
                  ))}
                </div>
              )}
              <div className="composer">
                {inline ? (
                  panel
                ) : (
                  <form
                    id="chat-form"
                    onSubmit={(e) => {
                      e.preventDefault()
                      if (!run && matches.length) {
                        setDraft("")
                        action(matches[0])
                        return
                      }
                      if (!run) act(() => start("chat"))
                    }}
                  >
                    <textarea
                      rows={1}
                      aria-label="Message"
                      ref={composer}
                      value={draft}
                      onChange={(e) => setDraft(e.target.value)}
                      placeholder={
                        pending.length ? name + " needs your decision." : "Message " + name + "…"
                      }
                      onKeyDown={(e) => {
                        if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                          e.preventDefault()
                          e.currentTarget.form?.requestSubmit()
                        }
                      }}
                    />
                  </form>
                )}
                <div className="composer-bar" role="group" aria-label="Message actions">
                  {tool("Attach image", Paperclip, true)}
                  {tool("Tools", Wrench, true)}
                  {!inline && !run && (
                    <button
                      className="icon"
                      aria-label="Write as me"
                      title="Write as me"
                      disabled={busy}
                      onClick={() => action("Write as me")}
                    >
                      <PenLine />
                    </button>
                  )}
                  <i aria-hidden />
                  {tool("Image", ImageIcon)}
                  {tool("Video", Video)}
                  {inline ? null : run ? (
                    <button
                      key="stop"
                      className="stop"
                      type="button"
                      onClick={() => act(() => call("generations/" + run + "/cancel", {}))}
                    >
                      <Square size={14} fill="currentColor" />
                      Stop
                    </button>
                  ) : !draft.trim() && last?.role === "assistant" ? (
                    <button
                      key="continue"
                      type="button"
                      disabled={busy}
                      className="primary"
                      onClick={() => action("Continue")}
                    >
                      Continue
                      <ChevronRight />
                    </button>
                  ) : (
                    <button
                      key="send"
                      form="chat-form"
                      disabled={!draft.trim() || busy}
                      className="primary"
                    >
                      Send
                      <ArrowUp />
                    </button>
                  )}
                </div>
              </div>
            </div>
          </>
        ) : (
          <section className="welcome">
            <div className="start">
              <Brand />
              <h1>{ready ? "Who will you talk to?" : "Start your first chat"}</h1>
              <p>
                {!ready
                  ? connected
                    ? "Choose a chat model to begin."
                    : "Connect a model provider to begin. You can also use a local model."
                  : !home.cards.length
                    ? "Choose a character card or try the lighthouse keeper."
                    : !home.personas.length
                      ? "Give your character a name to call you."
                      : "Choose a character and a greeting."}
              </p>
              <button className="primary" onClick={() => open(next)}>
                {next}
                <ChevronRight />
              </button>
              {!screen && alert}
            </div>
          </section>
        )}
        <div className="sr" role="status">
          {run
            ? pending.length
              ? "A tool needs your approval."
              : "Reply in progress."
            : last?.role === "assistant"
              ? "The reply is ready."
              : ""}
        </div>
      </main>
      <div id="chat-actions" ref={menu} popover="auto" role="group" aria-label="Chat actions">
        {!menuChat && (
          <>
            {item("Memory", Brain)}
            {item("Inspect prompt", FileSearch)}
            <hr />
          </>
        )}
        {item("Rename", TextCursorInput)}
        {item("Export", Download)}
        <hr />
        {item("Delete chat", Trash2)}
      </div>
      {!inline && panel}
      {notice && (
        <div role="status" className="notice">
          <Check />
          {notice}
        </div>
      )}
    </div>
  )
}
createRoot(document.getElementById("root")!).render(<App />)
