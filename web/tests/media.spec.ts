import { test, expect } from "@playwright/test"
import { execFile, execFileSync } from "node:child_process"
import { promisify } from "node:util"
import { createServer } from "node:http"
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"

test.use({ channel: process.env.CHROME_CHANNEL })
test("The browser and CLI share media across restarts", async ({ page }) => {
  test.setTimeout(150000)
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
  const descriptions: string[] = []
  const constraints =
    "Single full-frame illustration. No text, lettering, captions, speech bubbles, borders or panels."
  const scene = [
    "Scene: A quiet dock at dusk.",
    "Style: India ink with fine lines.",
    "Character: The sailor leans left and holds a lamp out to the right.",
    "User: A hand reaches in from the right to take the lamp.",
    "Framing: First-person view at eye level.",
  ].join("\n")
  const edits: Buffer[] = []
  let ready = false
  let editModels = false
  let finishImage!: () => void
  const imageReady = new Promise<void>((resolve) => (finishImage = resolve))
  const mock = createServer(async (req, res) => {
    const chunks = []
    for await (const chunk of req) chunks.push(chunk)
    const url = req.url?.split("?")[0]
    const send = (data: unknown) => res.end(JSON.stringify(data))
    if (url === "/models")
      return send({ data: [{ id: "gpt-image-1" }, { id: "sora-2" }, { id: "chat" }] })
    if (url === "/v1beta/models")
      return send({ models: [{ name: "models/gemini-image" }, { name: "models/veo-test" }] })
    if (editModels && url === "/images/models")
      return send({
        data: [
          { id: "paint", operations: ["generate"] },
          { id: "qwen-image-3-uncensored", operations: ["generate"] },
          { id: "other-editor", operations: ["edit"] },
          { id: "qwen-image-3-edit", operations: ["edit"] },
        ],
      })
    if (url === "/images/edits") {
      edits.push(Buffer.concat(chunks))
      return send({ data: [{ b64_json: png }] })
    }
    if (url === "/images/models")
      return send({
        data: [
          { id: "paint", operations: ["generate"], supported_parameters: { seed: { type: "boolean" } } },
        ],
      })
    if (url === "/videos/models")
      return send({
        data: ["motion", "pan"].map((id) => ({
          id,
          supported_frame_images: ["first_frame"],
          supported_durations: [1],
        })),
      })
    if (url === "/videos" && req.headers["content-type"]?.startsWith("multipart/"))
      return send({ id: "clip" })
    if (url === "/images" && JSON.parse(Buffer.concat(chunks).toString()).seed === 9) {
      res.writeHead(400)
      return send({ error: { message: "Prompt too long. fixture-value" } })
    }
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
    if (url === "/images/generations" || url === "/v1/images/generations")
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
        candidates: [{ content: { parts: [{ inlineData: { mimeType: "image/png", data: png } }] } }],
      })
    if (url === "/v1beta/models/veo-test:predictLongRunning") return send({ name: "operations/video" })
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
    if (url === "/fal-ai/flux/requests/art") return send({ images: [{ url: endpoint + "/file.png" }] })
    if (url === "/file.png" || url === "/view") return res.end(image)
    if (url === "/upload/image")
      return send({
        name: Buffer.concat(chunks)
          .toString()
          .match(/filename="([^"]+)"/)?.[1],
      })
    if (url === "/prompt") {
      const graph = JSON.parse(Buffer.concat(chunks).toString()).prompt
      if (graph["1"].inputs.seed === 77 && graph["1"].inputs.text.includes(scene))
        return send({ prompt_id: "local" })
    }
    if (url === "/history/local")
      return send({
        local: { outputs: { "1": { images: [{ filename: "file.png", type: "output" }] } } },
      })
    if (url === "/chat/completions") {
      const request = Buffer.concat(chunks).toString()
      descriptions.push(request)
      const content = request.includes("continuous shot")
        ? "A quiet dock. The sailor passes the lamp to a hand that closes around the handle."
        : request.includes("Missing pose")
          ? scene.replace(/User:.*/, "User:")
          : scene
      return send({
        id: "reply",
        object: "chat.completion",
        model: "test",
        created: 1,
        choices: [
          {
            index: 0,
            message: { role: "assistant", content },
            finish_reason: "stop",
          },
        ],
      })
    }
    res.writeHead(404).end()
  })
  await new Promise<void>((resolve) => mock.listen(0, "127.0.0.1", resolve))
  const endpoint = "http://127.0.0.1:" + (mock.address() as { port: number }).port
  const button = (name: string) => page.getByRole("button", { name, exact: true })
  const connect = async () => {
    // The first session command initializes the runtime after each daemon restart.
    cli("session", "list")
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
    const card = cli("card", "import", "../crates/tavern/tests/fixtures/synthetic/dual.png")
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
    await button("Models").click()
    await button("Image model").click()
    await button("Load models").click()
    await expect(page.getByText("1 advertised model")).toBeVisible()
    await expect(page.getByRole("combobox", { name: "Model", exact: true })).toHaveValue("paint")
    await page.getByRole("combobox", { name: "Profile", exact: true }).selectOption("")
    await page.getByLabel("Profile name").fill("sketch")
    await page.getByLabel("Enter a model ID manually").check()
    await page.getByLabel("Model ID", { exact: true }).fill("pencil")
    await button("Save defaults").click()
    await expect(button("Image model")).toContainText("pencil")
    await button("Return to chat").click()
    expect(cli("config", "show").media.default_image_profile).toBe("sketch")
    await button("Chat settings").click()
    await expect(button("Image model")).toContainText("App default · pencil")
    await button("Image model").click()
    await page.getByRole("combobox", { name: "Image model" }).selectOption("art")
    await button("Apply to this chat").click({ timeout: 5000 })
    await expect(button("Chat settings")).toBeVisible()
    await button("Chat settings").click()
    await expect(button("Image model")).toContainText("paint")
    await button("Return to chat").click()
    await button("Models").click()
    await button("Video model").click()
    await button("Load models").click()
    await expect(page.getByText("2 advertised models")).toBeVisible()
    await expect(page.getByRole("combobox", { name: "Model", exact: true })).toHaveValue("motion")
    await button("Save defaults").click()
    await expect(button("Video model")).toContainText("motion")
    await button("Return to chat").click()
    expect(cli("config", "show").media.profiles.film.duration_seconds).toBe(1)
    await page.getByLabel("Message", { exact: true }).fill("Draft text")
    await button("Image").click()
    await page.getByLabel("Scene description").fill("She lights the lamp.")
    if (process.env.CAPTURE_DIR)
      await page.screenshot({ path: join(process.env.CAPTURE_DIR, "image-compose.png") })
    await button("Generate prompt").click()
    const reviewed = page.getByRole("textbox", { name: "Scene description", exact: true })
    await expect(reviewed).toHaveValue(scene + "\n" + constraints)
    const fits = () => reviewed.evaluate((box) => box.scrollHeight <= box.clientHeight + 1)
    expect(await fits()).toBe(true)
    await expect(button("Generate image")).toBeInViewport({ ratio: 1 })
    expect(descriptions).toHaveLength(1)
    expect(descriptions[0]).toContain("Hello, Alex.")
    expect(descriptions[0]).toContain("She lights the lamp.")
    const context = JSON.parse(descriptions[0]).messages.at(-1).content
    expect(context).toContain("Character — Lumen\nUser — Alex")
    expect(context).toContain("Style — India ink")
    expect(context).toContain("Character appearance — Green eyes")
    expect(descriptions[0]).toMatch(/Scene:.*Style:.*Character:.*User:.*Framing:/)
    expect(descriptions[0]).toContain("what the character does")
    expect(descriptions[0]).toContain("what the user does")
    const model = page.getByRole("combobox", { name: "Model", exact: true })
    await expect(model).toHaveValue("local:paint")
    await expect(page.getByLabel("Profile", { exact: true })).toHaveCount(0)
    expect(descriptions[0]).not.toContain("Reference:")
    if (process.env.CAPTURE_DIR)
      await page.screenshot({ path: join(process.env.CAPTURE_DIR, "review-visual.png") })
    await reviewed.fill(scene.repeat(3))
    expect(await fits()).toBe(true)
    await expect(button("Generate image")).toBeInViewport({ ratio: 1 })
    await reviewed.fill("A quiet dock in the rain. No text.")
    expect(submissions).toHaveLength(0)
    await button("Generate image").click()
    const imageProgress = page.getByRole("progressbar", { name: "Generating image" })
    await expect(imageProgress).toBeVisible()
    expect(await imageProgress.getAttribute("aria-valuenow")).toBeNull()
    await expect(button("Cancel")).toBeVisible()
    finishImage()
    await expect(page.locator(".media img")).toBeVisible()
    await expect(imageProgress).toHaveCount(0)
    expect(descriptions).toHaveLength(1)
    expect(submissions[0].prompt).toBe("A quiet dock in the rain. No text.\nAvoid: watermark")
    expect(submissions[0].prompt).not.toContain("Hello, Alex.")
    const job = list()[0]
    expect(job.asset.mime).toBe("image/png")
    const output = join(home, "result.png")
    cli("media", "export", job.id, "--output", output)
    expect(readFileSync(output)).toEqual(image)
    const cancelled = cli("media", "generate", id, "image")
    expect(cli("media", "cancel", cancelled.id).status).toBe("cancelled")
    await expect(page.getByLabel("Message", { exact: true })).toHaveValue("Draft text")
    await button("Video").click()
    await expect(page.getByLabel("Reference image")).toHaveValue("portrait")
    await page.getByLabel("Reference image").selectOption({ label: "Image 1 · paint" })
    const motion = page.getByRole("textbox", { name: "Motion and camera", exact: true })
    await motion.fill("Pan left.")
    await button("Generate prompt").click()
    await expect(motion).toHaveValue(/A quiet dock.*continuous shot.*No text/)
    expect(descriptions.at(-1)).toMatch(/continuous shot.*Pan left.*Hello, Alex\./s)
    expect(descriptions.at(-1)).toContain("what the character and the user each do")
    expect(descriptions.at(-1)).toContain("Character — Lumen")
    expect(descriptions.at(-1)).toContain("User — Alex")
    await motion.fill("Pan left across the dock.")
    await button("Generate video").click()
    const videoProgress = page.getByRole("progressbar", { name: "Generating video" })
    await expect(videoProgress).toHaveAttribute("aria-valuenow", "25")
    await expect(page.locator(".media-meter")).toHaveText("25%")
    const clip = list().find((j: any) => j.modality === "video")
    await expect.poll(() => cli("media", "status", clip.id).progress).toBe(25)
    expect(submissions.at(-1).frame_images[0].image_url.url).toContain("data:image/png;base64,")
    expect(submissions.at(-1).prompt).toBe("Pan left across the dock.\nAvoid: watermark")
    expect(descriptions).toHaveLength(2)
    cli("stop")
    ready = true
    await expect.poll(() => cli("media", "status", clip.id).status, { timeout: 10000 }).toBe("completed")
    expect(submissions.filter((s) => s.model === "motion")).toHaveLength(1)
    await connect()
    await page.getByText("Lumen", { exact: false }).first().click()
    await expect(page.locator(".media video")).toBeVisible()
    await button("Regenerate image").first().click()
    await expect(reviewed).toHaveValue(job.prompt)
    await expect(model).toHaveValue("local:paint")
    await expect(page.getByLabel("Avoid")).toHaveValue(job.negative_prompt)
    await button("Close panel").click()
    expect(list()).toHaveLength(3)
    await button("Regenerate image").first().click()
    await button("Generate image").click()
    await expect(page.locator(".media img")).toHaveCount(2)
    const secondImage = list().at(-1)
    expect(secondImage.id).not.toBe(job.id)
    expect(secondImage.prompt).toBe(job.prompt)
    expect(secondImage.negative_prompt).toBe(job.negative_prompt)
    expect(secondImage.message_id).toBe(job.message_id)
    await button("Regenerate video").click()
    await expect(motion).toHaveValue(clip.prompt)
    await expect(model).toHaveValue("local:motion")
    await model.selectOption("local:pan")
    await expect(page.getByLabel("Reference image")).toHaveValue(job.id)
    await motion.fill("The sailor passes the lamp.")
    await button("Generate video").click()
    await expect(page.locator(".media video")).toHaveCount(2)
    expect(list().at(-1).source).toBe(job.id)
    expect(submissions.at(-1).model).toBe("pan")
    expect(list().at(-1).profile).toBe(clip.profile)
    expect(submissions.at(-1).prompt).toBe("The sailor passes the lamp.\nAvoid: watermark")
    expect(descriptions).toHaveLength(2)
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
    const longRequest = "灯".repeat(1340)
    const preview = cli("media", "generate", id, "image", "--preview", "--prompt", longRequest)
    expect(preview.prompt).toContain(longRequest)
    expect(Array.from(preview.prompt + "\nAvoid: " + preview.negative_prompt)).toHaveLength(1500)
    const badRequest = cli("media", "generate", id, "image", "--seed", "9")
    await expect
      .poll(() => cli("media", "status", badRequest.id).error?.message)
      .toContain("Shorten the prompt")
    expect(JSON.stringify(cli("media", "status", badRequest.id))).not.toContain("fixture-value")
    const config = join(home, "config.toml")
    cli("stop")
    editModels = true
    const adapters = {
      openuncensored: "paint",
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
[media.profiles.qwen]
modality="image"
provider="openuncensored"
model="qwen-image-3-uncensored"
[media.profiles.animate]
modality="video"
provider="openuncensored"
model="motion"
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
    for (const [profile, model] of [
      ["openuncensored", "paint"],
      ["animate", "motion"],
    ]) {
      const { stdout } = await promisify(execFile)("../target/debug/rustytavern-cli", [
        "--home",
        home,
        "media",
        "models",
        profile,
      ])
      expect(JSON.parse(stdout).data[0].id).toBe(model)
    }
    await connect()
    await button("Image").click()
    await model.selectOption("openuncensored:qwen-image-3-uncensored")
    await expect(page.getByText(/This model accepts text only/)).toBeVisible()
    await expect(page.getByLabel("Reference image")).toHaveCount(0)
    await expect(page.getByLabel("Reference model")).toHaveCount(0)
    await model.selectOption("openuncensored:qwen-image-3-edit")
    await expect(page.getByLabel("Reference image")).toHaveValue("portrait")
    await expect(page.getByRole("option", { name: "No reference" })).toHaveCount(0)
    const before = descriptions.length
    await button("Generate prompt").click()
    await expect(reviewed).toHaveValue(/^Reference: Match the reference portrait.*\nScene: A quiet dock/)
    expect(descriptions.at(-1)).toContain("portrait")
    expect(await fits()).toBe(true)
    await expect(button("Generate image")).toBeInViewport({ ratio: 1 })
    if (process.env.CAPTURE_DIR)
      await page.screenshot({ path: join(process.env.CAPTURE_DIR, "portrait.png") })
    await reviewed.fill("The sailor raises a lantern. No text.")
    await button("Generate image").click()
    await expect.poll(() => edits.length).toBe(1)
    expect(descriptions.length).toBe(before + 1)
    expect(edits[0].toString()).toContain("qwen-image-3-edit")
    expect(edits[0].toString()).toContain("The sailor raises a lantern. No text.")
    expect(edits[0].includes(image.subarray(0, 8))).toBe(true)
    expect(edits[0].toString()).not.toMatch(/ccv3|chara\x00|Hello, Alex/)
    expect(cli("config", "show").media.profiles.qwen.model).toBe("qwen-image-3-uncensored")
    await page
      .locator("figure")
      .filter({ has: page.getByAltText("The sailor raises a lantern. No text.") })
      .getByRole("button", { name: "Regenerate image" })
      .click({ timeout: 6000 })
    await expect(model).toHaveValue("openuncensored:qwen-image-3-edit")
    await expect(reviewed).toHaveValue("The sailor raises a lantern. No text.")
    await model.selectOption("openuncensored:other-editor")
    await expect(reviewed).toHaveValue("The sailor raises a lantern. No text.")
    await expect(page.getByLabel("Reference image")).toHaveValue("portrait")
    await reviewed.fill("The sailor lowers the lamp.")
    await button("Generate image").click()
    await expect.poll(() => edits.length).toBe(2)
    expect(edits[1].toString()).toContain("other-editor")
    expect(edits[1].toString()).toContain("The sailor lowers the lamp.")
    expect(descriptions.length).toBe(before + 1)
    await button("Image").click()
    await model.selectOption("openuncensored:qwen-image-3-uncensored")
    await model.selectOption("openuncensored:qwen-image-3-edit")
    const useUpload = async () => {
      const chosen = page.waitForEvent("filechooser")
      await button("Upload reference").click()
      await (await chosen).setFiles({ name: "sail.png", mimeType: "image/png", buffer: image })
      await expect(page.getByLabel("Reference image")).toHaveValue("upload")
      await expect(page.getByAltText("Uploaded reference")).toBeVisible()
    }
    await useUpload()
    await button("Generate prompt").click()
    await expect(reviewed).toHaveValue(/^Reference: Keep the subjects/)
    await page.getByLabel("Reference image").selectOption("portrait")
    await expect(reviewed).toHaveValue("")
    await page.getByLabel("Reference image").selectOption("upload")
    await reviewed.fill("A blue boat.")
    await button("Generate image").click()
    await expect.poll(() => edits.length).toBe(3)
    expect(descriptions.length).toBe(before + 3)
    expect(descriptions.at(-1)).toContain("A blue boat.")
    expect(edits[2].toString()).toContain("Reference: Keep the subjects")
    expect(edits[2].toString()).toContain(scene)
    expect(edits[2].toString()).not.toContain("reference portrait")
    expect(edits[2].toString()).not.toMatch(/Hello, Alex|A blue boat/)
    expect(edits[2].includes(image)).toBe(true)
    await button("Video").click()
    await model.selectOption("openuncensored:motion")
    await expect(page.getByLabel("Reference image")).toHaveValue("portrait")
    await expect(page.locator(".reference img")).toBeVisible()
    await expect(page.getByRole("option", { name: "No reference" })).toHaveCount(0)
    await useUpload()
    await motion.fill("A sail moves in the wind.")
    if (process.env.CAPTURE_DIR)
      await page.screenshot({ path: join(process.env.CAPTURE_DIR, "video-upload.png") })
    await button("Generate video").click()
    await expect.poll(() => submissions.at(-1)?.image).toBe("data:image/png;base64," + png)
    expect(submissions.at(-1).prompt).toMatch(/A quiet dock.*continuous shot/)
    expect(descriptions.at(-1)).toContain("A sail moves in the wind.")
    expect(descriptions.length).toBe(before + 4)
    editModels = false
    const mismatch = cli(
      "media",
      "generate",
      id,
      "image",
      "--profile",
      "openuncensored",
      "--source",
      job.id,
    )
    await expect
      .poll(() => cli("media", "status", mismatch.id).error?.message)
      .toContain("accepts text only")
    const queue = Object.keys(adapters)
      .concat(["sora", "veo", "animate"])
      .map((name) => {
        const kind = ["sora", "veo", "animate"].includes(name) ? "video" : "image"
        const args =
          name === "openuncensored"
            ? ["--source", "", "--no-context", "--prompt", "A brass lantern."]
            : name === "animate"
              ? ["--source", job.id]
              : name === "comfyui"
                ? ["--source", job.id, "--seed", "77"]
                : []
        return cli("media", "generate", id, kind, "--profile", name, ...args).id
      })
    await expect
      .poll(
        () =>
          list().filter((j: any) => queue.includes(j.id) && ["running", "queued"].includes(j.status)),
        { timeout: 15000 },
      )
      .toHaveLength(0)
    expect(
      list()
        .filter((j: any) => queue.includes(j.id) && j.status !== "completed")
        .map((j: any) => [j.profile, j.error]),
    ).toEqual([])
    cli("stop")
    writeFileSync(
      config,
      `default_provider="router"
[providers.router]
kind="openrouter"
model="test"
endpoint="${endpoint}"
api_key="fixture-value"
[media.providers.local]
kind="openrouter"
provider_ref="router"
allow_loopback=true
[media.providers.openai]
kind="openai"
endpoint="${endpoint}"
allow_loopback=true
api_key="fixture-value"
[media.providers.gemini]
kind="gemini"
endpoint="${endpoint}"
allow_loopback=true
api_key="fixture-value"
`,
    )
    await connect()
    await page.route("**/api/v1/settings", (route) => {
      const query = route.request().postDataJSON()?.media_catalog
      if (query?.provider === "router") return route.fulfill({ json: { data: [] } })
      if (query?.provider_ref === "OU" || query?.provider === "chat-OU")
        return route.fulfill({
          json: { data: [{ id: query.kind + "-example", operations: ["generate"] }] },
        })
      return route.continue()
    })
    await page.setViewportSize({ width: 1024, height: 760 })
    await button("Models").click()
    for (const kind of ["image", "video"]) {
      const label = kind === "image" ? "Image model" : "Video model"
      await button(label).click()
      const provider = page.getByRole("combobox", { name: "Provider", exact: true })
      if (kind === "image") {
        await button("Connect provider").click()
        await page.getByLabel("API or platform").selectOption("openuncensored")
        await expect(page.getByLabel("Default model")).toHaveCount(0)
        await page.getByLabel("Provider name").fill("OU")
        await page.getByLabel("API key").fill("fixture-value")
        await button("Save provider").click()
        await expect(provider).toHaveValue("chat:OU")
        expect(cli("config", "show").providers.OU.model).toBe("")
      }
      await expect(provider.locator("option")).toContainText([
        ...(kind === "video" ? ["OU · OpenUncensored"] : []),
        "Gemini",
        "OpenRouter",
        "OpenAI",
        ...(kind === "image" ? ["OU · OpenUncensored"] : []),
      ])
      const picker = page.getByRole("combobox", { name: "Model", exact: true })
      for (const [source, id] of [
        ["gemini", kind === "image" ? "gemini-image" : "veo-test"],
        ["openai", kind === "image" ? "gpt-image-1" : "sora-2"],
        ["local", kind === "image" ? "paint" : "motion"],
      ]) {
        await provider.selectOption("media:" + source)
        const count = id === "motion" ? "2 advertised models" : "1 advertised model"
        await expect(page.getByText(count)).toBeVisible()
        await picker.click()
        await page.getByRole("option", { name: id, exact: true }).click()
        await expect(picker).toHaveValue(id)
      }
      await provider.selectOption(kind === "image" ? "chat:OU" : "media:chat-OU")
      await expect(page.getByText("1 advertised model")).toBeVisible()
      await picker.click()
      await page.getByRole("option", { name: kind + "-example" }).click()
      if (process.env.CAPTURE_DIR)
        await page.screenshot({ path: join(process.env.CAPTURE_DIR, kind + "-picker.png") })
      await button("Save defaults").click()
      await expect(button(label)).toContainText(kind + "-example")
    }
    const defaults = cli("config", "show")
    expect(defaults.default_provider).toBe("router")
    expect(defaults.providers.router.model).toBe("test")
    expect(defaults.media.providers["chat-OU"].provider_ref).toBe("OU")
    expect(defaults.media.providers["chat-OU"].api_key).toBeUndefined()
    expect(defaults.media.profiles.image.model).toBe("image-example")
    expect(defaults.media.profiles.video.model).toBe("video-example")
    await button("Return to chat").click()
    await button("Image").click()
    await expect(page.getByText(/This model accepts text only/)).toBeVisible()
    await expect(page.getByLabel("Reference image")).toHaveCount(0)
    await reviewed.fill("Missing pose")
    await button("Generate prompt").click()
    await expect(page.getByRole("alert")).toContainText("The chat model omitted the 'User:' line.")
    await button("Dismiss").click()
    await reviewed.fill("")
    await button("Generate prompt").click()
    await expect(reviewed).toHaveValue(scene + "\n" + constraints)
    await page.getByText("Generation options").click()
    await page.getByLabel("Include chat context").uncheck()
    await page.getByLabel("Scene description").fill("A brass lantern.")
    await button("Review prompt").click()
    await expect(page.locator(".result pre")).toHaveText("image-example\n\nA brass lantern.")
    await expect(page.locator(".result")).not.toContainText("Reference ·")
    await page.setViewportSize({ width: 390, height: 844 })
    for (const kind of ["image", "video"]) {
      cli("stop")
      writeFileSync(
        config,
        '[providers.router]\nkind="openrouter"\nmodel="test"\napi_key="fixture-value"\n',
      )
      const setup = cli("media", "setup", "router", "--only", kind)
      expect(Object.keys(setup.profiles)).toEqual([kind])
      await connect()
      await expect(page.getByRole("heading", { name: "Lumen" })).toBeVisible()
      await button(kind === "image" ? "Image" : "Video").click()
      await expect(button("Generate " + kind)).toBeVisible()
      await expect(page.getByLabel("Output")).toHaveCount(0)
      await expect(button("Generate " + kind)).toBeInViewport({ ratio: 1 })
      if (process.env.CAPTURE_DIR)
        await page.screenshot({ path: join(process.env.CAPTURE_DIR, kind + "-small.png") })
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390)
    }
  } finally {
    cli("stop")
    mock.close()
    rmSync(home, { recursive: true, force: true })
  }
})
