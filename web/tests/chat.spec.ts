import { test, expect } from "@playwright/test"
import { execFileSync } from "node:child_process"
import { createServer } from "node:http"
import { mkdtempSync, readFileSync, rmSync, mkdirSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join, resolve } from "node:path"
test.use({
  channel: process.env.CHROME_CHANNEL,
  viewport: { width: 1440, height: 900 },
})
test("The CLI and the browser share a persistent chat", async ({ page }) => {
  test.setTimeout(150000)
  const home = mkdtempSync(join(tmpdir(), "tavern-"))
  const cli = (...args: string[]) =>
    execFileSync("../target/debug/rustytavern-cli", ["--home", home, ...args], {
      encoding: "utf8",
    })
  const descriptor = () => JSON.parse(readFileSync(join(home, ".rustytavern-server.json"), "utf8"))
  const skill = join(home, "skills", "charts")
  mkdirSync(skill, { recursive: true })
  writeFileSync(
    join(skill, "SKILL.md"),
    "---\nname: charts\ndescription: Read a sea chart.\n---\nCheck the depth at low tide.",
  )
  let turn = 0
  const catalogs: string[] = []
  let indexed = 0
  const mock = createServer((req, res) => {
    if (req.url === "/embeddings") {
      let body = ""
      req.on("data", (chunk) => (body += chunk))
      req.on("end", () => {
        const input = JSON.parse(body).input
        indexed += input.length
        const data = input.map((_: string, index: number) => ({
          index, embedding: index === 1 ? [0, 1] : [1, 0],
        }))
        res.end(JSON.stringify({ data: data.reverse() }))
      })
      return
    }
    req.resume()
    if (req.method === "GET") {
      catalogs.push(req.url!)
      if (req.url === "/bad/models") {
        res.writeHead(401).end()
        return
      }
      res.writeHead(200, { "Content-Type": "application/json" })
      res.end(
        JSON.stringify({
          object: "list",
          data: ["Harbor", "Beacon"].map((id) => ({
            id,
            object: "model",
            created: 1,
            owned_by: "local",
          })),
        }),
      )
      return
    }
    res.writeHead(200, { "Content-Type": "text/event-stream" })
    const delta = (delta: unknown, finish_reason: string | null) =>
      "data: " + JSON.stringify({ choices: [{ index: 0, delta, finish_reason }] }) + "\n\n"
    turn++
    if (turn === 2) {
      const tool = { name: "read_skill", arguments: JSON.stringify({ name: "charts" }) }
      const tool_calls = [{ index: 0, id: "map", type: "function", function: tool }]
      res.end(delta({ tool_calls }, null) + delta({}, "tool_calls") + "data: [DONE]\n\n")
      return
    }
    if (turn === 3) {
      res.end(delta({ content: "The channel runs east." }, "stop") + "data: [DONE]\n\n")
      return
    }
    if (turn === 5) {
      res.end(delta({ content: "The lamp flickers." }, "stop") + "data: [DONE]\n\n")
      return
    }
    if (turn === 4) {
      const content =
        '==An unfinished reply==\n\n"Here."*She points east.*\n\n**Route**\n\n```js\nconst route = 1\n```'
      res.write(delta({ content }, null))
      return
    }
    const content =
      "*She lowers the lantern. A line of wet footprints leads to the water.*\n\n“Look at the tide marks on that door. Someone came in from the sea.”"
    for (let i = 0; i < 80; i++) res.write(delta({ reasoning_content: i + " " }, null))
    res.end(delta({ content }, "stop") + "data: [DONE]\n\n")
  })
  await new Promise<void>((resolve) => mock.listen(0, "127.0.0.1", resolve))
  const button = (name: string) => page.getByRole("button", { name, exact: true })
  const field = (name: string) => page.getByLabel(name, { exact: true })
  const capture = async (name: string) => {
    if (name === "desktop" || name === "mobile") {
      const user = await page.locator("article.user .prose").first().boundingBox()
      const character = await page.locator("article.assistant .prose").last().boundingBox()
      expect(user!.x).toBeGreaterThan(character!.x)
      expect(user!.x + user!.width).toBeGreaterThan(character!.x + character!.width)
      await expect(field("Message")).toBeVisible()
    }
    if (process.env.CAPTURE) {
      const dir = process.env.CAPTURE_DIR || "../.impeccable/review"
      mkdirSync(dir, { recursive: true })
      await page.mouse.move(0, 0)
      await page.screenshot({
        path: join(dir, name + ".png"),
        fullPage: true,
      })
    }
  }
  const errors: string[] = []
  page.on("pageerror", (e) => errors.push(e.message))
  try {
    cli("session", "list")
    const { port } = descriptor()
    const url = "http://127.0.0.1:" + port + "/api/v1/"
    await page.goto("http://127.0.0.1:" + port + "/")
    await expect(button("Connect provider")).toBeVisible()
    expect(page.url().includes("#")).toBe(false)
    await capture("empty")
    await expect(button("App settings")).toHaveCount(1)
    await expect(button("Chat settings")).toBeDisabled()
    await button("Models").click()
    await expect(page.getByRole("heading", { name: "Models", exact: true })).toBeVisible()
    await expect(page.getByRole("main", { name: "Models" })).toBeVisible()
    await expect(button("Image model")).toBeVisible()
    await expect(button("Video model")).toBeVisible()
    await button("Library").click()
    await page.goBack()
    await expect(page.getByRole("heading", { name: "Models", exact: true })).toBeVisible()
    await button("Return to chat").click()
    await button("Connect provider").click()
    const api = page.getByRole("combobox", { name: "API or platform" })
    await expect(api.locator("optgroup")).toHaveCount(2)
    await api.selectOption({ label: "Anthropic-compatible (Messages)" })
    await expect(field("Endpoint (optional)")).toBeVisible()
    await expect(page.getByText(/api.anthropic.com/)).toBeVisible()
    await api.selectOption("openuncensored")
    await expect(page.getByText("https://api.openuncensored.com/v1")).toBeVisible()
    await api.selectOption({ label: "OpenAI-compatible (Chat Completions)" })
    await expect(field("Provider name")).toHaveValue("openai-compatible")
    await field("Provider name").fill("custom")
    const root = "http://127.0.0.1:" + (mock.address() as { port: number }).port
    await field("Endpoint").fill(root + "/bad/chat/completions")
    await button("Test connection").click()
    await expect(page.getByText(/HTTP 401/)).toBeVisible()
    await page.getByText("Show details").click()
    await expect(page.getByText(/provider_auth/)).toBeVisible()
    await expect(page.getByText(/The provider rejected/)).toBeVisible()
    await capture("error-details")
    await field("Endpoint").fill(root + "/chat")
    await button("Test connection").click()
    await expect(page.getByText("The connection works.")).toBeVisible()
    await expect(page.getByLabel("Default model")).toHaveCount(0)
    expect(catalogs).toEqual(["/bad/models", "/models"])
    expect(turn).toBe(0)
    expect(JSON.parse(cli("config", "show")).providers ?? {}).toEqual({})
    await capture("profile")
    await page.getByText("Limits and generation options").click()
    await page.getByRole("textbox", { name: "Sampling, reasoning and cache (JSON)" }).fill("{")
    await button("Save provider").click()
    await page.getByText("Show details").click()
    await expect(page.getByText(/Check line 1, column/)).toBeVisible()
    await page.getByRole("textbox", { name: "Sampling, reasoning and cache (JSON)" }).fill("{}")
    await button("Save provider").click()
    await expect(page.getByText("2 advertised models")).toBeVisible()
    const connection = JSON.parse(cli("config", "show"))
    expect(connection.providers.custom.model).toBe("")
    expect(connection.default_provider).toBeFalsy()
    await page.setViewportSize({ width: 390, height: 844 })
    const picker = page.getByRole("combobox", {
      name: "Model",
      exact: true,
    })
    await picker.fill("unknown")
    await expect(page.getByText("No model matches your search.")).toBeVisible()
    await picker.press("Escape")
    await expect(picker).toHaveValue("")
    await picker.click()
    await capture("profile-small")
    await page.getByRole("option", { name: "Harbor" }).click()
    await page.setViewportSize({ width: 1440, height: 900 })
    await button("Save defaults").click()
    await button("Try Mira, the lighthouse keeper").click()
    await field("Your name").fill("Rowan")
    await field("Description").fill("Rowan draws charts of the coast.")
    await button("Create persona").last().click()
    await expect(page.getByRole("combobox", { name: "Model", exact: true })).toHaveValue("Harbor")
    await expect(page.getByText("2 advertised models")).toBeVisible()
    await button("Start chat").click()
    await field("Message").fill("I thought the tower was empty. Who has the key?")
    const submitted = page.waitForResponse(
      (r) => r.url() === url + "commands" && r.request().postDataJSON()?.command?.op === "chat",
    )
    await button("Send").click()
    await expect(page.getByText(/She lowers the lantern/)).toBeVisible()
    await expect(button("Regenerate")).toBeVisible()
    await expect(button("Continue")).toBeEnabled()
    const activity = page.locator(".activity")
    await expect(activity.locator("summary")).toHaveText("Activity · 1 step")
    await activity.locator("summary").click()
    await expect(activity.locator("small")).toHaveText("80 updates received")
    await expect(activity.locator("pre")).toHaveText(/^Thinking · 0 1 .*78 79 /)
    const list = JSON.parse(cli("session", "list"))
    expect(list).toHaveLength(1)
    expect(descriptor().port).toBe(port)
    const submission = await submitted
    const body = submission.request().postDataJSON()
    const resend = async (data: unknown) =>
      page.request.post(url + "commands", { data, headers: { "Sec-Fetch-Site": "same-origin" } })
    const duplicate = await resend(body)
    expect((await duplicate.json()).generation_id).toBe((await submission.json()).generation_id)
    expect(turn).toBe(1)
    const stale = await resend({
      ...body,
      command: {
        op: "session",
        command: { op: "rename", session: list[0].id, title: "Incorrect" },
      },
    })
    expect(stale.status()).toBe(409)
    cli("session", "rename", list[0].id, "The lighthouse")
    await page.reload()
    await expect(page.getByRole("heading", { name: "The lighthouse" })).toBeVisible()
    const tab = await page.context().newPage()
    await tab.goto("http://127.0.0.1:" + port + "/")
    await expect(tab.getByRole("heading", { name: "The lighthouse" })).toBeVisible()
    await tab.close()
    await capture("desktop")
    await button("Tools").click()
    await expect(page.getByText("MCP servers", { exact: true })).toBeVisible()
    await capture("tools")
    await expect(page.getByText("Read a sea chart.")).toBeVisible()
    await button("Close panel").click()
    await page.setViewportSize({ width: 390, height: 844 })
    await capture("mobile")
    await button("More actions").click()
    const actions = page.getByRole("group", { name: "Chat actions" })
    await expect(actions.getByRole("button")).toHaveText([
      "Memory",
      "Inspect prompt",
      "Rename",
      "Export",
      "Delete chat",
    ])
    await expect(button("Write as me")).toBeVisible()
    await actions.getByRole("button", { name: "Memory" }).click()
    await expect(button("Memory settings")).toBeEnabled()
    await button("Close panel").click()
    await expect(actions).toBeHidden()
    await page.setViewportSize({ width: 320, height: 640 })
    await expect(button("Continue")).toHaveCSS("height", "40px")
    await page.setViewportSize({ width: 390, height: 844 })
    await button("Chat settings").click()
    await expect(page.getByRole("heading", { name: "Chat settings" })).toBeVisible()
    await capture("chat-settings")
    await button("Memory").click()
    await page.getByRole("textbox", {name: "Summary of this branch"}).fill("The lamp is lit.")
    await field("Chat facts · One per line").fill("Alex likes tea.")
    await button("Save memory").click()
    await expect(button("Memory settings")).toBeEnabled()
    await button("Memory settings").click()
    await field("Memory interval").fill("0")
    await field("Word interval").fill("2000")
    await field("Pause automatic summaries").check()
    await page.getByText("Summary placement", { exact: true }).click()
    await page.getByRole("combobox", { name: "Summary position" }).selectOption("depth")
    await field("Summary depth").fill("1")
    await field("Recall relevant messages").check()
    await capture("memory-settings")
    await button("Save memory settings").click()
    await expect(page.getByText("Manual", { exact: true })).toBeVisible()
    const memory = JSON.parse(cli("memory", "show", list[0].id))
    expect(memory.settings.word_interval).toBe(2000)
    expect(memory.interval).toBe(0)
    expect(memory.settings.position).toBe("depth")
    expect(memory.memory.facts).toEqual(["Alex likes tea."])
    await page.getByRole("textbox", {name: "Summary of this branch"}).fill("The lamp is dark.")
    await button("Save memory").click()
    await button("Restore previous").click()
    await expect(page.getByRole("textbox", {name: "Summary of this branch"})).toHaveValue("The lamp is lit.")
    await capture("memory")
    await button("Memory settings").click()
    await field("Embedding model (optional)").fill("test-embeddings")
    await page.getByText("Retrieval settings", { exact: true }).click()
    await field("Query messages").fill("1")
    await field("Recent messages to protect").fill("1")
    await button("Save memory settings").click()
    await button("Index chat").click()
    await expect(page.getByText("3 of 3 chunks indexed")).toBeVisible()
    expect(indexed).toBe(3)
    await button("Index chat").click()
    await expect(button("Remove stored vectors")).toBeEnabled()
    expect(indexed).toBe(3)
    const inspection = JSON.parse(cli("prompt", "inspect", list[0].id, "--message", "Fog"))
    expect(inspection.sections.find((s: any) => s.id === "plugin:memory:recall").text).toContain("Mira:")
    page.once("dialog", (d) => d.accept())
    await button("Remove stored vectors").click()
    await expect(page.getByText("0 of 3 chunks indexed")).toBeVisible()
    await button("Memory settings").click()
    await field("Recall relevant messages").uncheck()
    await button("Save memory settings").click()
    await expect(button("Memory settings")).toBeVisible()
    await button("Back").click()
    await button("Toggle navigation").click()
    await button("Library").click()
    await expect(button("Create persona")).toBeVisible()
    await expect(field("Message")).toBeHidden()
    await page.keyboard.press("Escape")
    await button("Toggle navigation").click()
    await expect(button("Library")).toBeVisible()
    await button("Chat actions").click()
    await expect(actions.getByRole("button")).toHaveText(["Rename", "Export", "Delete chat"])
    await page.keyboard.press("Escape")
    await expect(button("Library")).toBeVisible()
    await page.keyboard.press("Escape")
    await page.setViewportSize({ width: 1440, height: 900 })
    await field("Message").fill("A draft")
    await button("Models").click()
    await capture("model-index")
    await button("Chat model").click()
    await expect(page.getByText("2 advertised models")).toBeVisible()
    await expect(button("Save defaults")).toBeVisible()
    const model = page.getByRole("combobox", { name: "Model", exact: true })
    await model.fill("bea")
    await expect(page.getByRole("listbox").getByRole("option")).toHaveText(["Beacon"])
    await capture("search")
    await model.press("Enter")
    await expect(model).toHaveValue("Beacon")
    await capture("models")
    await button("Save defaults").click()
    await expect(button("Chat model")).toContainText("Beacon")
    await button("Return to chat").click()
    expect(JSON.parse(cli("config", "show")).providers.custom.model).toBe("Beacon")
    await expect(field("Message")).toHaveValue("A draft")
    await field("Message").clear()
    await button("Harbor").click()
    await expect(page.getByText("2 advertised models")).toBeVisible()
    await button("Load models").click()
    await expect(page.getByText("2 advertised models")).toBeVisible()
    await button("Close panel").click()
    await button("Tools").click()
    await page.getByRole("button", { name: /Tool approval/ }).click()
    await page.getByLabel(/Ask before these tools/).fill("*")
    await button("Apply to this chat").click()
    await expect(button("Close panel")).toHaveCount(0)
    await button("Regenerate").click()
    await expect(button("Allow once")).toBeVisible()
    await page.reload()
    await expect(button("Allow once")).toBeVisible()
    await expect(page.getByText("Can Mira read the charts skill?")).toBeVisible()
    await capture("approval")
    await button("Allow once").click()
    await expect(page.getByText("The channel runs east.", { exact: true })).toBeVisible()
    await expect(activity.locator("summary")).toHaveText("Activity · 1 step")
    await expect(activity.locator("small")).toHaveText("2 updates received")
    await expect(activity.locator("pre")).toContainText("Check the depth at low tide.")
    await button("Previous alternative").click()
    await expect(page.getByText(/She lowers the lantern/)).toBeVisible()
    await button("Next alternative").click()
    await expect(page.getByText("The channel runs east.", { exact: true })).toBeVisible()
    await field("Message").fill("Where do we go next?")
    await button("Send").click()
    await expect(page.locator("article mark")).toHaveText("An unfinished reply")
    await expect(page.locator("article .hljs-keyword")).toHaveText("const")
    await expect(page.locator("article").last().locator(".dialogue")).toHaveText('"Here."')
    await expect(page.locator("article").last().locator("em")).toHaveText("She points east.")
    await capture("live")
    await button("Stop").click()
    await expect(page.locator(".permission mark")).toHaveText("An unfinished reply")
    await expect(button("Continue")).toHaveCount(0)
    await button("Keep partial reply").click()
    await expect(button("Keep partial reply")).toHaveCount(0)
    await expect(page.locator("article mark")).toHaveText("An unfinished reply")
    await button("More actions").click()
    await button("Export").click()
    const download = page.waitForEvent("download")
    await button("Export chat").click()
    const saved = JSON.parse(readFileSync(await (await download).path(), "utf8"))
    expect(JSON.stringify(saved)).toContain("An unfinished reply")
    await button("Close panel").click()
    await button("App settings").click()
    await capture("settings")
    await page.getByRole("searchbox").fill("spacing")
    await expect(button("Manage tools")).toHaveCount(0)
    await button("Appearance").click()
    await field("Transcript size").fill("25")
    await expect(page.locator(".sample")).toHaveCSS("font-size", "25px")
    await button("Back").click()
    await button("Prompt and memory").click()
    await page.getByText("Instructions", { exact: true }).click()
    await expect(page.getByRole("textbox", { name: "Main instruction" })).toBeVisible()
    await capture("prompt")
    await page.getByText("Memory settings", { exact: true }).click()
    await field("Memory interval").fill("12")
    await field("Word interval").fill("600")
    await button("Save defaults").click()
    await expect(button("Return to chat")).toHaveCount(0)
    await button("App settings").click()
    expect(JSON.parse(cli("memory", "show", list[0].id)).interval).toBe(0)
    await button("Prompt and memory").click()
    await page.getByText("Memory settings", { exact: true }).click()
    await expect(field("Memory interval")).toHaveValue("12")
    await expect(field("Word interval")).toHaveValue("600")
    await button("Back").click()
    await button("Manage tools").click()
    await button("Add MCP server").click()
    await field("Server name").fill("echo")
    await page.getByRole("combobox", { name: "Transport" }).selectOption("Local process")
    await field("Executable").fill("python3")
    await page
      .getByLabel(/Arguments · One per line/)
      .fill(resolve("../crates/cli/tests/fixtures/mcp_echo.py"))
    await button("Request approval").click()
    const approval = page.getByText(/rtcli authorize/)
    await expect(approval).toBeVisible()
    const code = (await approval.innerText()).split("rtcli authorize ")[1].trim()
    execFileSync("../target/debug/rustytavern-cli", ["--home", home, "authorize", code], {
      input: "yes\n",
      stdio: "pipe",
    })
    await page.reload()
    await expect(page.getByRole("main", { name: "App settings" })).toBeVisible()
    await button("Return to chat").click()
    await button("Tools").click()
    await page.getByRole("button", { name: /echo.*Off/ }).click()
    await button("Test connection").click()
    await expect(page.getByText(/echo__say/)).toBeVisible()
    expect(turn).toBe(4)
    await button("Close panel").click()
    await button("Characters").click()
    await page.getByRole("button", { name: /^Mira/ }).first().click()
    await button("Edit character").click()
    await expect(field("Character name")).toHaveValue("Mira")
    await field("Character name").fill("Mira II")
    await page
      .getByRole("textbox", { name: "Description", exact: true })
      .fill("# Lighthouse\n## Appearance\n- **Coat:** Yellow\n- **Hat:** Blue")
    await page.getByText(/^Alternate greetings/).click()
    await button("Add greeting").click()
    await field("Greeting 3").fill("Welcome back, {{user}}.")
    await page.getByText("Card details", { exact: true }).click()
    await field("Tags (comma-separated)").fill("coast, harbor")
    await page.getByText("Character note", { exact: true }).click()
    await field("Note").fill("Remember the weather.")
    await capture("edit")
    await button("Save changes").click()
    await expect(button("Return to chat")).toHaveCount(0)
    const updated = JSON.parse(cli("card", "list", "--json"))
    expect(updated).toHaveLength(1)
    expect(updated[0].document.data.name).toBe("Mira II")
    expect(updated[0].id).not.toEqual(list[0].character_id)
    expect(updated[0].document.data.alternate_greetings[1]).toBe("Welcome back, {{user}}.")
    expect(updated[0].document.data.tags).toEqual(["coast", "harbor"])
    expect(updated[0].document.data.extensions.depth_prompt.prompt).toBe("Remember the weather.")
    await button("Characters").click()
    await page.getByRole("button", { name: /^Mira II/ }).click()
    await expect(page.getByRole("heading", { name: "Appearance" })).toBeVisible()
    await expect(page.locator(".panel li strong")).toHaveText(["Coat:", "Hat:"])
    await capture("markdown")
    await button("Remove character").click()
    await button("Cancel").click()
    await button("Remove character").click()
    await button("Confirm removal").click()
    await expect(button("Return to chat")).toHaveCount(0)
    expect(JSON.parse(cli("card", "list", "--json"))).toEqual([])
    expect(JSON.parse(cli("card", "inspect", list[0].character_id, "--json")).document.data.name).toBe(
      "Mira",
    )
    await expect(page.getByText("An unfinished reply", { exact: true })).toBeVisible()
    const card = updated[0].document
    card.data.character_book = {
      name: "Coastal waters",
      entries: [{ keys: ["tide"], content: "The tide rises." }],
    }
    await button("Characters").click()
    await page.getByRole("button", { name: /^Import character/ }).click()
    await page.locator('input[type="file"]').setInputFiles({
      name: "coast.json",
      mimeType: "application/json",
      buffer: Buffer.from(JSON.stringify(card)),
    })
    await button("Preview").click()
    await expect(page.getByRole("heading", { name: "Appearance" })).toBeVisible()
    await button("Import character").click()
    await expect(page.getByText("Mira II includes 1 entry from Coastal waters.")).toBeVisible()
    await button("Start chat").click()
    await expect(button("Continue")).toBeEnabled()
    const coast = JSON.parse(cli("session", "list")).find((s: any) => s.id !== list[0].id)
    expect(cli("prompt", "inspect", coast.id, "--message", "High tide")).toContain("The tide rises.")
    await field("Message").fill("Hi")
    await expect(button("Send")).toBeEnabled()
    await field("Message").fill("  ")
    await field("Message").press("Enter")
    await button("Continue").click()
    await expect(button("Previous alternative")).toBeEnabled()
    await expect(page.locator("article")).toHaveCount(1)
    await expect(page.locator("article")).toContainText("The lamp flickers.")
    await button("Previous alternative").click()
    await expect(page.locator("article")).not.toContainText("The lamp flickers.")
    expect(turn).toBe(5)
    await button("Chat settings").click()
    await expect(button("Worldbooks")).toContainText("1 selected")
    await button("Worldbooks").click()
    await expect(field("Use Coastal waters")).toBeChecked()
    await expect(field("Use Coastal waters")).toBeDisabled()
    await capture("books")
    await button("Return to chat").click()
    await button("Library").click()
    await page.getByRole("button", { name: /^Worldbook library/ }).click()
    await expect(page.getByRole("button", { name: /Coastal waters.*1 entry/ })).toBeVisible()
    expect(errors).toEqual([])
  } finally {
    mock.close()
    try {
      cli("stop")
    } finally {
      rmSync(home, { force: true, recursive: true })
    }
  }
})
