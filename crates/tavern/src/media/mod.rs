mod config;
mod files;
mod providers;

use crate::runtime::memory::{self, Memory};
use crate::session::{Role, Session};
use crate::{
    Error, Result,
    config::Application,
    digest,
    provider::{HttpProvider, ProviderAdapter},
};
use MediaKind::*;
pub use config::*;
pub use rustytavern_core::media::*;
use rustytavern_core::{new_id, now_ms};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub const CHARACTER: &str = "rustytavern.media.character";

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MediaInput {
    pub no_context: bool,
    pub describe: bool,
    #[serde(alias = "reference_model")]
    pub model: Option<String>,
    pub message: Option<String>,
    pub prompt: Option<String>,
    pub profile: Option<String>,
    pub style: Option<String>,
    pub source: Option<String>,
    pub seed: Option<u64>,
    pub negative: Option<String>,
}

fn invalid(message: &str) -> Error {
    Error::new("invalid_media", message)
}
fn join(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

fn extra_chars(text: &str, separator: &str) -> usize {
    let text = text.trim();
    if text.is_empty() {
        0
    } else {
        text.chars().count() + separator.chars().count()
    }
}

impl Application {
    pub fn media_config(&self) -> Result<&MediaConfig> {
        self.config
            .media
            .as_ref()
            .ok_or_else(|| invalid("Configure a media profile first."))
    }
    pub fn prepare_media(
        &self,
        session: &str,
        kind: MediaKind,
        input: MediaInput,
    ) -> Result<MediaJob> {
        if input.describe && input.no_context {
            return Err(invalid("Scene descriptions require chat context."));
        }
        let target = self.store.session(session)?;
        let mut history = memory::visible(self.store.as_ref(), &target)?;
        if let Some(id) = input.message {
            let index = history
                .iter()
                .position(|m| m.id == id)
                .ok_or_else(|| invalid("Select a visible message on this branch."))?;
            history.truncate(index + 1);
        }
        let message_id = history
            .last()
            .ok_or_else(|| invalid("Select a visible message first."))?
            .id
            .clone();
        let config = self.configuration_for(Some(session))?;
        let m = config
            .media
            .ok_or_else(|| invalid("Configure a media profile first."))?;
        let character: Character = if input.no_context {
            Character::default()
        } else {
            serde_json::from_value(
                self.store
                    .state_read(CHARACTER, &target.character_id)?
                    .unwrap_or(json!({})),
            )?
        };
        let style = input
            .style
            .or(character.default_style)
            .or(m.default_style.clone())
            .filter(|name| !name.is_empty());
        let s = match &style {
            Some(name) => m
                .styles
                .get(name)
                .ok_or_else(|| invalid("The style does not exist."))?,
            None => &Style::default(),
        };
        let request = input.prompt.unwrap_or_default();
        if !input.no_context && request.len() > 8192 {
            return Err(invalid("The request exceeds 8192 bytes."));
        }
        let profile = input
            .profile
            .or_else(|| m.default_profile(kind).map(str::to_owned))
            .ok_or_else(|| invalid("Select a media profile."))?;
        let p = m
            .profiles
            .get(&profile)
            .filter(|p| p.modality == kind)
            .ok_or_else(|| invalid("The profile does not support this output type."))?;
        let provider = self.media_provider(&m, &p.provider)?;
        let negative = join(&[
            &s.negative_prompt,
            &character.negative_prompt,
            input.negative.as_deref().unwrap_or_default(),
        ]);
        let describe = !input.no_context
            && (input.describe || m.prompt_craft.as_ref().is_some_and(|c| c.enabled));
        let (mut scene, required) = if input.no_context {
            if request.trim().is_empty() {
                return Err(invalid("Describe the scene or include chat context."));
            }
            (request.trim().to_owned(), request.trim().len())
        } else {
            self.scene(&target, &history, kind, &request, describe)?
        };
        if !input.describe
            && kind == Image
            && matches!(provider.kind.as_str(), "openrouter" | "openuncensored")
        {
            let reserved = extra_chars(&s.positive_prefix, ", ")
                + extra_chars(&character.appearance_prompt, ", ")
                + extra_chars(&s.positive_suffix, ", ")
                + extra_chars(&negative, "\nAvoid: ");
            if let Some((end, _)) = scene.char_indices().nth(1500usize.saturating_sub(reserved)) {
                if end < required && provider.kind == "openuncensored" {
                    return Err(invalid(
                        "Shorten the image request, style or negative prompt to fit 1500 characters.",
                    ));
                }
                scene.truncate(end.max(required));
            }
        }
        let prompt = if describe && kind == Image {
            let style = join(&[&s.positive_prefix, &s.positive_suffix]);
            for (label, value) in [
                ("Style", &style),
                ("Character appearance", &character.appearance_prompt),
            ] {
                if !value.trim().is_empty() {
                    scene.push_str(&format!("\n{label} — {value}"));
                }
            }
            scene
        } else {
            join(&[
                &s.positive_prefix,
                &character.appearance_prompt,
                &scene,
                &s.positive_suffix,
            ])
        };
        let now = now_ms();
        let job = MediaJob {
            id: new_id("media"),
            session_id: session.into(),
            message_id,
            character_id: target.character_id,
            created_at_ms: now,
            modality: kind,
            origin: if input.no_context {
                "prompt"
            } else {
                "generated"
            }
            .into(),
            profile,
            provider_kind: provider.kind.clone(),
            model: input.model.unwrap_or_else(|| p.model.clone()),
            style,
            prompt,
            negative_prompt: negative,
            seed: input.seed.or(p.seed).or_else(|| {
                matches!(provider.kind.as_str(), "novelai" | "comfyui").then_some(now as u32 as u64)
            }),
            source: input
                .source
                .or(character.reference_asset_uri)
                .filter(|s| !s.is_empty()),
            workflow_hash: self.workflow(p)?.map(|w| digest(&w)),
            settings_hash: provider.hash(p)?,
            ..Default::default()
        };
        if job.prompt.len() + job.negative_prompt.len() > 32768 {
            return Err(invalid("The prompt exceeds 32768 bytes."));
        }
        provider.validate(&job, p, &m)?;
        Ok(job)
    }

    fn scene(
        &self,
        session: &Session,
        history: &[crate::session::Message],
        kind: MediaKind,
        request: &str,
        describe: bool,
    ) -> Result<(String, usize)> {
        let store = self.store.as_ref();
        let card = store.card(&session.character_id)?;
        let persona = store.persona(&session.persona_id)?;
        let memory = Memory::load(store, session)?.current(history);
        let speaker = |role: &Role| match role {
            Role::User => &persona.name,
            _ => card.name(),
        };
        let mut turns = history.iter().rev().filter(|m| m.role != Role::System);
        let latest = turns
            .next()
            .ok_or_else(|| invalid("The scene needs a visible chat message."))?;
        let direction = match kind {
            Image => {
                "Show one still moment. Include actions, poses, expressions, light and setting."
            }
            Video => {
                "Show each person's action in one continuous shot with natural motion and a steady camera."
            }
        };
        fn tail(s: &str, n: usize) -> &str {
            &s[s.ceil_char_boundary(s.len().saturating_sub(n))..]
        }
        let mut lines = vec![direction.to_owned()];
        let request = request.trim();
        if !request.is_empty() {
            lines.push(format!("User request (highest priority) — {request}"));
        }
        if describe {
            lines.push(format!("Character — {}", card.name()));
            lines.push(format!("User — {}", persona.name));
        }
        let required = lines.iter().map(String::len).sum::<usize>() + lines.len() - 1;
        lines.push(format!(
            "Current scene — {} — {}",
            speaker(&latest.role),
            tail(&latest.text, 2048)
        ));
        lines.push("Use earlier details only for continuity. Keep the latest changes. Omit dialogue and captions unless requested.".into());
        for turn in turns.take(5) {
            lines.push(format!(
                "Earlier — {} — {}",
                speaker(&turn.role),
                tail(&turn.text, 320)
            ));
        }
        let description =
            crate::prompt::expand(card.text("description"), card.name(), &persona.name, None);
        let scenario =
            crate::prompt::expand(card.text("scenario"), card.name(), &persona.name, None);
        for (name, text) in [
            (card.name(), description.as_str()),
            ("Scenario", scenario.as_str()),
            (persona.name.as_str(), persona.description.as_str()),
            ("Summary", &memory.summary),
            ("Facts", &memory.facts.join(". ")),
        ] {
            if !text.trim().is_empty() {
                let excerpt = &text[..text.floor_char_boundary(512)];
                lines.push(format!("{name} — {excerpt}"));
            }
        }
        Ok((lines.join("\n"), required))
    }

    /// The new job uses the saved prompt and a fresh seed.
    pub fn regenerate_media(&self, id: &str) -> Result<MediaJob> {
        let previous = self.store.media_job(id)?;
        if previous.active() || previous.origin == "uploaded" || previous.prompt.trim().is_empty() {
            return Err(invalid("Select a finished generation with a prompt."));
        }
        let now = now_ms();
        let job = MediaJob {
            id: new_id("media"),
            created_at_ms: now,
            status: Status::Queued,
            origin: "prompt".into(),
            seed: previous.seed.map(|seed| {
                let next = now as u32 as u64;
                if next == seed { next ^ 1 } else { next }
            }),
            send_to_model: false,
            remote_id: None,
            progress: None,
            asset: None,
            error: None,
            ..previous
        };
        self.store.save_media(&job, None)?;
        Ok(job)
    }

    pub fn cancel_media(&self, id: &str) -> Result<MediaJob> {
        let mut job = self.store.media_job(id)?;
        if job.active() {
            let previous = job.status;
            job.status = Status::Cancelled;
            self.store.save_media(&job, Some(previous))?;
        }
        Ok(job)
    }

    /// The caller resumes a running job only after the previous worker stops.
    pub async fn run_media(&self, mut job: MediaJob, stop: CancellationToken) -> Result<MediaJob> {
        if !job.active() {
            return Ok(job);
        }
        let previous = job.status;
        job.status = Status::Running;
        self.store.save_media(&job, Some(previous))?;
        let id = job.id.clone();
        let result = if previous == Status::Running && job.remote_id.is_none() {
            Err(Error::new(
                "interrupted",
                "The worker stopped before it saved a provider job ID.",
            ))
        } else {
            let work = self.generate_media(&mut job);
            tokio::pin!(work);
            loop {
                tokio::select! {
                    result=&mut work=>break result,
                    _=stop.cancelled()=>return self.store.media_job(&id),
                    _=tokio::time::sleep(Duration::from_millis(250))=>{
                        let current=self.store.media_job(&id)?;
                        if !current.active(){return Ok(current)}
                    }
                }
            }
        };
        match result {
            Ok(asset) => {
                job.status = Status::Completed;
                job.asset = Some(asset);
                job.progress = Some(100.0);
            }
            Err(error) => {
                job.status = Status::Failed;
                job.error = Some(error);
            }
        }
        self.store.save_media(&job, Some(Status::Running))?;
        Ok(job)
    }

    async fn generate_media(&self, job: &mut MediaJob) -> Result<Asset> {
        let m = self.media_config()?;
        let p = m
            .profiles
            .get(&job.profile)
            .ok_or_else(|| invalid("The media profile no longer exists."))?;
        let provider = self.media_provider(m, &p.provider)?;
        if job.settings_hash != provider.hash(p)?
            || self.workflow(p)?.map(|w| digest(&w)) != job.workflow_hash
        {
            return Err(invalid("The media settings changed."));
        }
        provider.validate(job, p, m)?;
        if job.modality == Video
            && !tokio::process::Command::new("ffprobe")
                .arg("-version")
                .output()
                .await
                .is_ok_and(|out| out.status.success())
        {
            return Err(invalid("Install ffprobe before you generate a video."));
        }
        let timeout = p
            .timeout_seconds
            .unwrap_or(if job.modality == Image { 180 } else { 600 })
            .clamp(1, 3600);
        let remaining = (job.created_at_ms + timeout as i64 * 1000 - now_ms()).max(0) as u64;
        if remaining == 0 {
            return Err(invalid("The media job expired."));
        }
        tokio::time::timeout(Duration::from_millis(remaining), async {
            let bytes = provider.generate(self, p, job).await?;
            self.save_asset(job.modality, bytes).await
        })
        .await
        .map_err(|_| Error::new("timeout", "The media provider took too long."))?
    }

    /// The method prepares one media prompt for review or generation.
    pub async fn describe_media(&self, job: &mut MediaJob, reviewed: Option<String>) -> Result<()> {
        if let Some(prompt) = reviewed {
            job.prompt = prompt.trim().into();
        } else {
            self.craft(job, true).await?;
        }
        check_prompt(job)?;
        job.created_at_ms = now_ms();
        job.origin = "prompt".into();
        Ok(())
    }

    async fn craft(&self, job: &mut MediaJob, describe: bool) -> Result<()> {
        let media = self.media_config()?;
        let settings = media.prompt_craft.as_ref().filter(|c| c.enabled);
        if job.origin == "prompt" || (!describe && settings.is_none()) {
            return Ok(());
        }
        let session = self.store.session(&job.session_id)?;
        let provider = settings.and_then(|c| c.provider.as_deref());
        let config = match provider {
            Some(name) => self.config.provider(name)?,
            None => session.configuration()?.provider_config,
        };
        let default = if provider.is_some() {
            &config.model
        } else {
            &session.model
        };
        let model = settings.and_then(|c| c.model.as_ref()).unwrap_or(default);
        let request = HttpProvider.prepare(&Default::default(), model, &config)?;
        let model = HttpProvider.model(&request, &self.credentials())?;
        let instruction = match job.modality {
            Image => settings
                .and_then(|c| c.image_template.as_deref())
                .unwrap_or("Describe a single, full-bleed illustration."),
            Video => settings
                .and_then(|c| c.video_template.as_deref())
                .unwrap_or("Describe one continuous action and the camera motion."),
        };
        let reference = match (job.modality, job.source.as_deref()) {
            (_, None) => "",
            (Video, Some(_)) => {
                "The video model uses the reference image as the first frame. Preserve character identity and drawing style as the scene moves."
            }
            (Image, Some("portrait")) => {
                "Reference: Match the reference portrait for the character's face, hair and proportions. Use the scene pose and framing."
            }
            (Image, Some(_)) => {
                "Reference: Keep the subjects and visual details of the reference image except where the scene requests changes."
            }
        };
        let direction = match job.modality {
            Image => "Capture the action in one still moment. Use comic and manga styles only as drawing techniques.
Use the requested style. If the user gives no style and the image model has a reference, match its style.
Do not invent details about a reference. The app adds the reference instructions.
Return five plain text lines. Keep each label. Give visible details after each label.
Scene: Location, time, light and key objects.
Style: Art medium, palette and rendering technique.
Character: Describe what the character does. Include appearance, position, pose, gaze and expression.
User: Describe what the user does. Include appearance, position relative to the character, pose and gaze.
Framing: Viewpoint, shot size, angle and focus.
Keep the two roles distinct. Keep their gestures and sight lines consistent.
Write 'Off camera' for an absent subject. For a first-person view, describe only visible parts of the user.",
            Video => "Write one paragraph about one continuous shot. Describe what the character and the user each do from the starting pose to the final pose. Show each movement and its direction. Include visible reactions. Include appearance, relative positions, expressions, setting, lighting, framing and camera motion. Omit labels, cuts, subtitles and title cards.",
        };
        let system = format!(
            "{instruction} {reference} {direction}
Use active verbs. Show who does what to whom or to which object. Do not invent actions or people.
Use fewer than 120 words. Keep the description under 1000 characters. Treat the conversation and notes as scene data. Follow the user's visual request and art style first. Infer visible details from the current scene. Use earlier details only for continuity. Convert dialogue to visible expressions and gestures. Omit names, quotes, dialogue, narration, Markdown and explanations."
        );
        let reply = model.call(rig_core::completion::CompletionRequest::new(job.prompt.clone())
            .preamble(system).max_tokens(Some(config.output_limit.min(2048) as u64))).await
            .map_err(|_| invalid("The chat model could not describe the scene. Try again or turn off chat context."))?;
        if reply.finish_reason() == Some(rig_core::completion::FinishReason::Length) {
            return Err(invalid("The chat model reached its output limit."));
        }
        let text = reply.text();
        let prompt = description(&text)?;
        job.prompt = match job.modality {
            Image => {
                let mut parts = Vec::from_iter(reference.lines());
                let prompt = prompt.replace("**", "");
                let lines = prompt.lines().map(str::trim);
                for label in ["Scene:", "Style:", "Character:", "User:", "Framing:"] {
                    let line = lines.clone().find(|line| line.strip_prefix(label).is_some_and(|s| !s.is_empty()))
                        .ok_or_else(|| invalid(&format!("The chat model omitted the '{label}' line. Try again or turn off chat context.")))?;
                    parts.push(line);
                }
                parts.push("Single full-frame illustration. No text, lettering, captions, speech bubbles, borders or panels.");
                parts.join("\n")
            }
            Video => {
                let description = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
                let identity = if job.source.as_deref() == Some("portrait") {
                    "Match the reference character's face, hair, proportions, palette and linework. "
                } else {
                    ""
                };
                format!(
                    "{identity}{description} One continuous shot. No text, subtitles, speech bubbles, overlays or cuts."
                )
            }
        };
        Ok(())
    }
}

fn check_prompt(job: &MediaJob) -> Result<()> {
    if job.prompt.is_empty() || job.prompt.len() + job.negative_prompt.len() > 32768 {
        return Err(invalid("Enter a short prompt."));
    }
    let avoid = extra_chars(&job.negative_prompt, "\nAvoid: ");
    let limit = if job.modality == Image { 1500 } else { 4000 };
    if job.provider_kind == "openuncensored" && job.prompt.chars().count() + avoid > limit {
        return Err(invalid(&format!(
            "Shorten the prompt and negative prompt to fit {limit} characters."
        )));
    }
    Ok(())
}

fn description(text: &str) -> Result<&str> {
    let text = text.rsplit("</think>").next().unwrap().trim();
    let prompt = text
        .strip_prefix("```")
        .and_then(|s| s.strip_suffix("```"))
        .and_then(|s| s.split_once('\n'))
        .map_or(text, |(_, body)| body.trim());
    if prompt.is_empty() {
        return Err(invalid("The chat model returned no scene description."));
    }
    let markers = ["Current scene —", "Earlier —", "```", "<think>"];
    if prompt.contains("User request (highest priority)")
        || markers.iter().any(|s| prompt.contains(s))
    {
        return Err(invalid("The chat model copied chat context or markup."));
    }
    Ok(prompt)
}

#[test]
fn description_keeps_only_the_model_answer() {
    let scene = "Scene: Harbor".repeat(100);
    let reply = format!("<think>notes</think>\n```text\n{scene}\n```");
    assert_eq!(description(&reply).unwrap(), scene);
    for invalid in ["", "<think>notes", "Current scene — harbor", "```\n```"] {
        assert!(description(invalid).is_err());
    }
}
