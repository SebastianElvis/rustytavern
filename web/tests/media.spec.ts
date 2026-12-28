import { test, expect } from "@playwright/test"
import { execFileSync } from "node:child_process"
import { createServer } from "node:http"
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"

test.use({ channel: process.env.CHROME_CHANNEL })
test("The browser and CLI share media across restarts", async ({ page }) => {
  test.setTimeout(60000)
  const home = mkdtempSync(join(tmpdir(), "rt-media-"))
  const cli = (...args: string[]) =>
    JSON.parse(
      execFileSync("../target/debug/rustytavern-cli", ["--home", home, ...args], {
        encoding: "utf8",
      }),
    )
  const image = readFileSync("../crates/tavern/tests/fixtures/synthetic/no-card.png")
  const video = execFileSync("ffmpeg", [
    "-loglevel",
    "error",
    "-f",
    "lavfi",
    "-i",
    "color=blue:s=32x32:d=1",
    "-c:v",
    "libx264",
    "-movflags",
    "frag_keyframe+empty_moov",
    "-f",
    "mp4",
    "pipe:1",
  ])
  const png = image.toString("base64")
  const zip = execFileSync(
    "python3",
    [
      "-c",
      "import io,sys,zipfile; b=io.BytesIO(); z=zipfile.ZipFile(b,'w'); z.writestr('result.png',sys.stdin.buffer.read()); z.close(); sys.stdout.buffer.write(b.getvalue())",
    ],
    { input: image },
  )
  const submissions: any[] = []
  let ready = false
  let finishImage!: () => void
  const imageReady = new Promise<void>((resolve) => (finishImage = resolve))
  const mock = createServer(async (req, res) => {
    const chunks = []
    for await (const chunk of req) chunks.push(chunk)
    const url = req.url?.split("?")[0]
    const send = (data: unknown) => res.end(JSON.stringify(data))
    if (url === "/images/models")
      return send({ data: [{ id: "paint", supported_parameters: { seed: { type: "boolean" } } }] })
    if (url === "/videos/models")
      return send({
        data: [{ id: "motion", supported_frame_images: ["first_frame"], supported_durations: [1] }],
      })
    if (url === "/videos" && req.headers["content-type"]?.startsWith("multipart/"))
      return send({ id: "clip" })
    if (url === "/images" || url === "/videos") {
      submissions.push(JSON.parse(Buffer.concat(chunks).toString()))
      if (url === "/images") {
        await imageReady
        return send({ data: [{ b64_json: image.toString("base64") }] })
      }
      return send({ id: "clip" })
    }
    if (url === "/videos/clip")
      return send(ready ? { status: "completed" } : { status: "in_progress", progress: 25 })
    if (url === "/videos/clip/content") return res.end(video)
    if (
      url === "/images/generations" ||
      url === "/v1/images/generations" ||
      url === "/images/edits"
    )
      return send({ data: [{ b64_json: png }] })
    if (url === "/image_generation")
      return send({
        base_resp: { status_code: 0, status_msg: "success" },
        data: { image_base64: [png] },
      })
    if (url === "/image/generate" || url === "/sdapi/v1/txt2img") return send({ images: [png] })
    if (url === "/ai/generate-image") return res.end(zip)
    if (url === "/v1beta/models/gemini-image:generateContent")
      return send({
        candidates: [
          { content: { parts: [{ inlineData: { mimeType: "image/png", data: png } }] } },
        ],
      })
    if (url === "/v1beta/models/veo-test:predictLongRunning")
      return send({ name: "operations/video" })
    if (url === "/v1beta/operations/video")
      return send({
        done: true,
        response: {
          generateVideoResponse: { generatedSamples: [{ video: { uri: endpoint + "/file.mp4" } }] },
        },
      })
    if (url === "/file.mp4") return res.end(video)
    if (url === "/fal-ai/flux/dev") return send({ request_id: "art" })
    if (url === "/fal-ai/flux/requests/art/status") return send({ status: "COMPLETED" })
    if (url === "/fal-ai/flux/requests/art")
      return send({ images: [{ url: endpoint + "/file.png" }] })
    if (url === "/file.png" || url === "/view") return res.end(image)
    if (url === "/upload/image")
      return send({
        name: Buffer.concat(chunks)
          .toString()
          .match(/filename="([^"]+)"/)?.[1],
      })
    if (url === "/prompt") {
      const graph = JSON.parse(Buffer.concat(chunks).toString()).prompt
      if (graph["1"].inputs.seed === 77 && graph["1"].inputs.text === "A quiet dock.")
        return send({ prompt_id: "local" })
    }
    if (url === "/history/local")
      return send({
        local: { outputs: { "1": { images: [{ filename: "file.png", type: "output" }] } } },
      })
    if (url === "/chat/completions")
      return send({
        id: "reply",
        object: "chat.completion",
        model: "test",
        created: 1,
        choices: [
          {
            index: 0,
            message: { role: "assistant", content: "A quiet dock." },
            finish_reason: "stop",
          },
        ],
      })
    res.writeHead(404).end()
  })
  await new Promise<void>((resolve) => mock.listen(0, "127.0.0.1", resolve))
  const endpoint = "http://127.0.0.1:" + (mock.address() as { port: number }).port
  const button = (name: string) => page.getByRole("button", { name, exact: true })
  const connect = async () => {
    const { port, token } = JSON.parse(readFileSync(join(home, ".rustytavern-server.json"), "utf8"))
    const res = await fetch("http://127.0.0.1:" + port + "/api/v1/control/web", {
      method: "POST",
      body: "{}",
      headers: { "Content-Type": "application/json", Authorization: "Bearer " + token },
    })
    await page.goto((await res.json()).url)
  }
  try {
    writeFileSync(
      join(home, "config.toml"),
      `
[providers.local]
kind="custom"
model="test"
endpoint="${endpoint}/chat/completions"
[media]
default_image_profile="art"
default_video_profile="film"
[media.providers.local]
kind="openrouter"
endpoint="${endpoint}"
allow_loopback=true
api_key="fixture-value"
[media.profiles.art]
provider="local"
modality="image"
model="paint"
[media.profiles.film]
provider="local"
modality="video"
model="motion"
duration_seconds=1
[media.styles.ink]
positive_prefix="India ink"
negative_prompt="watermark"
`,
    )
    const card = cli("card", "import", "../crates/tavern/tests/fixtures/synthetic/card-v3.json")
    const persona = cli("persona", "create", "--name", "Alex", "--description", "A sailor.")
    const { id } = cli(
      "session",
      "new",
      "--character",
      card.id,
      "--persona",
      persona.id,
      "--provider",
      "local",
    )
    const list = () => cli("media", "list", id)
    cli("media", "character", card.id, "--appearance", "Green eyes")
    cli("session", "set", id, "media.default_style", '"ink"')
    await connect()
    await page.getByText("Lumen", { exact: false }).first().click()
    await button("Media").click()
    await page.getByLabel("What should the scene show?").fill("She lights the lamp.")
    await button("Review prompt").click()
    await expect(page.locator(".result")).toContainText("Hello, Alex.")
    expect(submissions).toHaveLength(0)
    await button("Generate image").click()
    const imageProgress = page.getByRole("progressbar", { name: "Generating image" })
    await expect(imageProgress).toBeVisible()
    expect(await imageProgress.getAttribute("aria-valuenow")).toBeNull()
    await expect(button("Cancel")).toBeVisible()
    finishImage()
    await expect(page.locator(".media img")).toBeVisible()
    await expect(imageProgress).toHaveCount(0)
    expect(submissions[0].prompt).toContain("India ink, Green eyes")
    expect(submissions[0].prompt).toContain("She lights the lamp.")
    const job = list()[0]
    expect(job.asset.mime).toBe("image/png")
    const output = join(home, "result.png")
    cli("media", "export", job.id, "--output", output)
    expect(readFileSync(output)).toEqual(image)
    const cancelled = cli("media", "generate", id, "image")
    expect(cli("media", "cancel", cancelled.id).status).toBe("cancelled")
    await button("Media").click()
    await page.getByLabel("Output").selectOption("video")
    await page.getByLabel("Reference image").selectOption({ label: "Image 1 · paint" })
    await page.getByLabel("What should the scene show?").fill("Pan left.")
    await button("Generate video").click()
    const videoProgress = page.getByRole("progressbar", { name: "Generating video" })
    await expect(videoProgress).toHaveAttribute("aria-valuenow", "25")
    await expect(page.locator(".media-meter")).toHaveText("25%")
    const clip = list().find((j: any) => j.modality === "video")
    await expect.poll(() => cli("media", "status", clip.id).progress).toBe(25)
    expect(submissions.at(-1).frame_images[0].image_url.url).toContain("data:image/png;base64,")
    expect(submissions.at(-1).prompt).toMatch(/continuous action.*Pan left\..*Hello, Alex\./s)
    cli("stop")
    ready = true
    await expect
      .poll(() => cli("media", "status", clip.id).status, { timeout: 10000 })
      .toBe("completed")
    expect(submissions.filter((s) => s.model === "motion")).toHaveLength(1)
    await connect()
    await page.getByText("Lumen", { exact: false }).first().click()
    await expect(page.locator(".media video")).toBeVisible()
    expect(JSON.stringify(cli("config", "show"))).not.toContain("fixture-value")
    expect(JSON.stringify(list())).not.toContain("fixture-value")
    await page.setViewportSize({ width: 390, height: 844 })
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390)
    const archive = join(home, "session.json")
    cli("session", "export", id, "--output", archive)
    const saved = JSON.parse(readFileSync(archive, "utf8"))
    expect(saved.schema_version).toBe(5)
    expect(saved.media.map((m: any) => m.id)).toContain(clip.id)
    const fork = cli("session", "fork", id, "--at", job.message_id)
    expect(cli("media", "list", fork.id)[0].asset.sha256).toBe(job.asset.sha256)
    const imported = cli("media", "import", id, output)
    expect(imported.asset.sha256).toBe(job.asset.sha256)
    expect(cli("media", "share", imported.id).send_to_model).toBe(true)
    expect(cli("media", "share", imported.id, "--off").send_to_model).toBe(false)
    const rejected = cli("media", "generate", id, "image", "--source", job.id)
    await expect.poll(() => cli("media", "status", rejected.id).status).toBe("failed")
    expect(submissions.filter((s) => s.input_references)).toHaveLength(0)
    const config = join(home, "config.toml")
    const adapters = {
      openai: "gpt-image-1",
      gemini: "gemini-image",
      xai: "grok-imagine-image",
      venice: "test",
      minimax: "image-01",
      novelai: "nai-diffusion-3",
      fal: "fal-ai/flux/dev",
      a1111: "test",
      comfyui: "test",
    }
    const tables = Object.entries(adapters)
      .map(
        ([kind, model]) => `
[media.providers.${kind}]
kind="${kind}"
endpoint="${endpoint}"
allow_loopback=true
api_key="fixture-value"
[media.profiles.${kind}]
modality="image"
provider="${kind}"
model="${model}"
${kind === "comfyui" ? 'workflow="graph"' : ""}
`,
      )
      .join("")
    mkdirSync(join(home, "workflows"))
    writeFileSync(
      join(home, "workflows", "graph.json"),
      JSON.stringify({
        "1": { inputs: { text: "{{prompt}}", seed: "{{seed}}", image: "{{input_image}}" } },
      }),
    )
    writeFileSync(
      config,
      readFileSync(config, "utf8") +
        tables +
        `
[media.profiles.sora]
modality="video"
provider="openai"
model="sora-2"
[media.profiles.veo]
modality="video"
provider="gemini"
model="veo-test"
[media.workflows.graph]
path="graph.json"
[media.prompt_craft]
enabled=true
`,
    )
    const queue = Object.keys(adapters)
      .concat(["sora", "veo"])
      .map((name) => {
        const kind = ["sora", "veo"].includes(name) ? "video" : "image"
        const args = name === "comfyui" ? ["--source", job.id, "--seed", "77"] : []
        return cli("media", "generate", id, kind, "--profile", name, ...args).id
      })
    await expect
      .poll(
        () =>
          list().filter(
            (j: any) => queue.includes(j.id) && ["running", "queued"].includes(j.status),
          ),
        { timeout: 15000 },
      )
      .toHaveLength(0)
    expect(
      list()
        .filter((j: any) => queue.includes(j.id) && j.status !== "completed")
        .map((j: any) => [j.profile, j.error]),
    ).toEqual([])
    for (const kind of ["image", "video"]) {
      cli("stop")
      writeFileSync(config, '[providers.router]\nkind="openrouter"\nmodel="test"\napi_key="fixture-value"\n')
      const setup = cli("media", "setup", "router", "--only", kind)
      expect(Object.keys(setup.profiles)).toEqual([kind])
      await connect()
      await expect(page.getByRole("heading", { name: "Lumen" })).toBeVisible()
      await button("Media").click()
      await expect(page.getByLabel("Output")).toHaveValue(kind)
      await expect(page.getByLabel("Output").locator("option")).toHaveCount(1)
    }
  } finally {
    cli("stop")
    mock.close()
    rmSync(home, { recursive: true, force: true })
  }
})
