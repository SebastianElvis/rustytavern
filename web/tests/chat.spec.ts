import { test, expect } from "@playwright/test"
import { execFileSync } from "node:child_process"
import { createServer } from "node:http"
import { mkdtempSync, readFileSync, rmSync, mkdirSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join, resolve } from "node:path"
test.use({ channel: process.env.CHROME_CHANNEL, viewport: { width: 1440, height: 900 } })
test("The CLI and the browser share a persistent chat", async ({ page }) => {
  const home = mkdtempSync(join(tmpdir(), "tavern-"))
  const cli = (...args: string[]) =>
    execFileSync("../target/debug/rustytavern-cli", ["--home", home, ...args], { encoding: "utf8" })
  const descriptor = () => JSON.parse(readFileSync(join(home, ".rustytavern-server.json"), "utf8"))
  const skill = join(home, "skills", "charts")
  mkdirSync(skill, { recursive: true })
  writeFileSync(
    join(skill, "SKILL.md"),
    "---\nname: charts\ndescription: Read a sea chart.\n---\nCheck the depth at low tide.",
  )
  let turn = 0
  const mock = createServer((req, res) => {
    req.resume()
    if (req.method === "GET") {
      res.writeHead(200, { "Content-Type": "application/json" })
      res.end(
        JSON.stringify({
          object: "list",
          data: [{ id: "Harbor", object: "model", created: 1, owned_by: "local" }],
        }),
      )
      return
    }
    res.writeHead(200, { "Content-Type": "text/event-stream" })
    const delta = (delta: unknown, finish_reason: string | null) =>
      "data: " + JSON.stringify({ choices: [{ index: 0, delta, finish_reason }] }) + "\n\n"
    turn++
    if (turn === 2) {
      res.end(
        delta(
          {
            tool_calls: [
              {
                index: 0,
                id: "map",
                type: "function",
                function: { name: "read_skill", arguments: JSON.stringify({ name: "charts" }) },
              },
            ],
          },
          null,
        ) +
          delta({}, "tool_calls") +
          "data: [DONE]\n\n",
      )
      return
    }
    if (turn === 3) {
      res.end(delta({ content: "The channel runs east." }, "stop") + "data: [DONE]\n\n")
      return
    }
    if (turn === 4) {
      res.write(delta({ content: "An unfinished reply" }, null))
      return
    }
    const answer =
      "*She lowers the lantern. A line of wet footprints leads to the water.*\n\n“Look at the tide marks on that door. Someone came in from the sea.”"
    res.end(
      "data: " +
        JSON.stringify({ choices: [{ index: 0, delta: { content: answer }, finish_reason: "stop" }] }) +
        "\n\ndata: [DONE]\n\n",
    )
  })
  await new Promise<void>((resolve) => mock.listen(0, "127.0.0.1", resolve))
  const button = (name: string) => page.getByRole("button", { name, exact: true })
  const field = (name: string) => page.getByLabel(name, { exact: true })
  const capture = async (name: string) => {
    if (name === "desktop" || name === "mobile") {
      const user = await page.locator("article.user .prose").first().boundingBox()
      const character = await page.locator("article.assistant .prose").last().boundingBox()
      expect(user!.x).toBeLessThan(character!.x)
      expect(user!.x + user!.width).toBeLessThan(character!.x + character!.width)
      await expect(field("Message")).toBeVisible()
    }
    if (process.env.CAPTURE) {
      mkdirSync("../.impeccable/review", { recursive: true })
      await page.mouse.move(0, 0)
      await page.screenshot({ path: "../.impeccable/review/" + name + ".png", fullPage: true })
    }
  }
  const errors: string[] = []
  page.on("pageerror", (e) => errors.push(e.message))
  try {
    cli("session", "list")
    const { port, token } = descriptor()
    const url = "http://127.0.0.1:" + port + "/api/v1/"
    const link = await fetch(url + "control/web", {
      method: "POST",
      body: "{}",
      headers: { "Content-Type": "application/json", Authorization: "Bearer " + token },
    })
    const fragment = (await link.json()).url
    await page.goto(fragment)
    await expect(button("Connect provider")).toBeVisible()
    expect(page.url().includes("#")).toBe(false)
    await capture("empty")
    await button("Connect provider").click()
    await page.getByRole("combobox", { name: "Provider type" }).selectOption("custom")
    await field("Endpoint").fill(
      "http://127.0.0.1:" + (mock.address() as { port: number }).port + "/chat",
    )
    await field("Default model").fill("Harbor")
    await button("Save provider").click()
    await button("Try Mira, the lighthouse keeper").click()
    await field("Your name").fill("Rowan")
    await field("Description").fill("Rowan draws charts of the coast.")
    await button("Create persona").last().click()
    await button("Start chat").click()
    await field("Message").fill("I thought the tower was empty. Who has the key?")
    const submitted = page.waitForResponse(
      (r) => r.url() === url + "commands" && r.request().postDataJSON()?.command?.op === "chat",
    )
    await button("Send").click()
    await expect(page.getByText(/She lowers the lantern/)).toBeVisible()
    await expect(button("Regenerate")).toBeVisible()
    const list = JSON.parse(cli("session", "list"))
    expect(list).toHaveLength(1)
    expect(descriptor().port).toBe(port)
    const submission = await submitted
    const body = submission.request().postDataJSON()
    const resend = async (data: unknown) =>
      page.request.post(url + "commands", {
        data,
        headers: { Authorization: submission.request().headers().authorization },
      })
    const duplicate = await resend(body)
    expect((await duplicate.json()).generation_id).toBe((await submission.json()).generation_id)
    expect(turn).toBe(1)
    const stale = await resend({
      ...body,
      command: { op: "session", command: { op: "rename", session: list[0].id, title: "Incorrect" } },
    })
    expect(stale.status()).toBe(409)
    cli("session", "rename", list[0].id, "The lighthouse")
    await page.reload()
    await expect(page.getByRole("heading", { name: "The lighthouse" })).toBeVisible()
    await capture("desktop")
    await button("Tools").click()
    await expect(page.getByText("MCP servers", { exact: true })).toBeVisible()
    await capture("tools")
    await expect(page.getByText("Read a sea chart.")).toBeVisible()
    await button("Close panel").click()
    await page.setViewportSize({ width: 390, height: 844 })
    await capture("mobile")
    await button("Chat settings").click()
    await expect(page.getByRole("heading", { name: "Chat settings" })).toBeVisible()
    await page.keyboard.press("Escape")
    await button("Toggle navigation").click()
    await expect(button("Library")).toBeVisible()
    await page.keyboard.press("Escape")
    await page.setViewportSize({ width: 1440, height: 900 })
    await button("Harbor").click()
    await button("Discover models").click()
    await expect(page.getByText("1 advertised model")).toBeVisible()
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
    await button("Previous alternative").click()
    await expect(page.getByText(/She lowers the lantern/)).toBeVisible()
    await button("Next alternative").click()
    await expect(page.getByText("The channel runs east.", { exact: true })).toBeVisible()
    await field("Message").fill("Where do we go next?")
    await button("Send").click()
    await expect(page.getByText("An unfinished reply")).toBeVisible()
    await button("Stop").click()
    await button("Keep partial reply").click()
    await expect(button("Keep partial reply")).toHaveCount(0)
    await button("More actions").click()
    await button("Export").click()
    const download = page.waitForEvent("download")
    await button("Export chat").click()
    const saved = JSON.parse(readFileSync(await (await download).path(), "utf8"))
    expect(JSON.stringify(saved)).toContain("An unfinished reply")
    await button("Close panel").click()
    await button("Settings").click()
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
    await button("Tools").click()
    await page.getByRole("button", { name: /echo.*Off/ }).click()
    await button("Test connection").click()
    await expect(page.getByText(/echo__say/)).toBeVisible()
    expect(turn).toBe(4)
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
