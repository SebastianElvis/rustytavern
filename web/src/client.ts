import type { components } from "./api"
export type Request = components["schemas"]["Request"]
export type Command = Request["command"]
export type Data = Record<string, any>
export type Card = {
  id: string
  name: string
  description: string
  embedded_book?: string
  first_mes: string
  alternates?: string[]
  format: string
  portrait?: boolean
  diagnostics: Data[]
}
export type Item = { id: string; name: string; description?: string }
export type Summary = {
  id: string
  title?: string
  model: string
  character_id: string
  version: number
}
export type Chat = Summary & {
  provider: string
  persona_id: string
  head: string
  hidden: string[]
  worldbook_ids: string[]
  options: Data
  revision: number
}
export type Message = {
  media: Data[]
  id: string
  parent_id: string
  role: string
  text: string
  alternatives: string[]
  generation_id?: string
}
export type Page = { session: Chat; messages: Message[]; before?: string; last?: Data }
export type Home = {
  config: Data
  tag: string
  cards: Card[]
  removed_cards: Pick<Card, "id" | "name" | "format">[]
  personas: Item[]
  books: (Item & {count: number})[]
  sessions: Summary[]
  installed: Data[]
}
export type Failure = { message: string; code?: string; detail?: string; status?: number }
const api = "/api/v1/"
export function active(g?: Data) {
  return g?.status === "prepared" || g?.status === "streaming"
}
export async function request(path: string, body?: unknown, signal?: AbortSignal) {
  const token = sessionStorage.getItem("access")
  const r = await fetch(api + path, {
    signal,
    method: body === undefined ? "GET" : "POST",
    headers: {
      "Content-Type": "application/json",
      ...(token ? { Authorization: "Bearer " + token } : {}),
    },
    body: JSON.stringify(body),
  })
  if (!r.ok) {
    if (r.status === 401) {
      sessionStorage.removeItem("access")
      throw Error("Open this chat again with rtcli web.")
    }
    const data = await r.json().catch(() => null)
    const failure = new Error(data?.message ?? "The server could not complete the request.")
    throw Object.assign(failure, { code: data?.code, detail: data?.detail, status: r.status })
  }
  return r
}
export async function call<T = Data>(path: string, data?: unknown, signal?: AbortSignal): Promise<T> {
  return (await request(path, data, signal)).json()
}
export async function connect() {
  if (location.hash) {
    const code = location.hash.slice(1)
    history.replaceState(null, "", "/")
    const pair = await call("pair", { code })
    sessionStorage.setItem("access", pair.token)
  }
  return call<Home>("bootstrap")
}
export async function events(path: string, onEvent: (v: Data) => void, signal: AbortSignal) {
  const r = await request(path + "/events", undefined, signal)
  const reader = r.body!.pipeThrough(new TextDecoderStream()).getReader()
  let buf = ""
  try {
    while (true) {
      const { done, value } = await reader.read()
      if (done) return
      buf += value
      const lines = buf.split("\n")
      buf = lines.pop()!
      for (const line of lines) if (line.startsWith("data:")) onEvent(JSON.parse(line.slice(5)))
    }
  } finally {
    await reader.cancel()
  }
}
export async function upload(file: Blob): Promise<string> {
  if (file.size > 32 * 1024 * 1024) throw Error("Choose a file under 32 MiB.")
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(String(reader.result).split(",")[1])
    reader.onerror = () => reject(Error("The browser could not read the file."))
    reader.readAsDataURL(file)
  })
}
export function download(data: Data, name: string) {
  const bytes = Uint8Array.from(atob(data.download), (c) => c.charCodeAt(0))
  const url = URL.createObjectURL(new Blob([bytes]))
  const a = document.createElement("a")
  a.href = url
  a.download = name
  a.click()
  setTimeout(() => URL.revokeObjectURL(url), 10000)
}
