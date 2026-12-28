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
        let character: Character = serde_json::from_value(
            self.store
                .state_read(CHARACTER, &target.character_id)?
                .unwrap_or(json!({})),
        )?;
        let style = input
            .style
            .or(character.default_style)
            .or(m.default_style.clone());
        let s = style
            .as_ref()
            .map(|name| {
                m.styles
                    .get(name)
                    .ok_or_else(|| invalid("The style does not exist."))
            })
            .transpose()?
            .cloned()
            .unwrap_or_default();
        let request = input.prompt.unwrap_or_default();
        if request.len() > 8192 {
            return Err(invalid("The request exceeds 8192 bytes."));
        }
        let scene = self.scene(&target, &history, kind, &request)?;
        let profile = input
            .profile
            .or_else(|| m.default_profile(kind).map(str::to_owned))
            .ok_or_else(|| invalid("Select a media profile."))?;
        let p = m
            .profiles
            .get(&profile)
            .filter(|p| p.modality == kind)
            .ok_or_else(|| invalid("The profile does not support this output type."))?;
        let provider = self.media_provider(p)?;
        let now = now_ms();
        let job = MediaJob {
            id: new_id("media"),
            session_id: session.into(),
            message_id,
            character_id: target.character_id,
            created_at_ms: now,
            modality: kind,
            origin: "generated".into(),
            profile,
            provider_kind: provider.kind.clone(),
            model: p.model.clone(),
            style,
            prompt: join(&[
                &s.positive_prefix,
                &character.appearance_prompt,
                &scene,
                &s.positive_suffix,
            ]),
            negative_prompt: join(&[
                &s.negative_prompt,
                &character.negative_prompt,
                input.negative.as_deref().unwrap_or_default(),
            ]),
            seed: input.seed.or(p.seed).or_else(|| {
                matches!(provider.kind.as_str(), "novelai" | "comfyui").then_some(now as u32 as u64)
            }),
            source: input.source.or(character.reference_asset_uri),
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
    ) -> Result<String> {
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
                "Show one still moment. Focus on the current pose, expression, light and setting."
            }
            Video => {
                "Start at this moment. Show one continuous action with natural motion and a steady camera."
            }
        };
        fn tail(s: &str, n: usize) -> &str {
            &s[s.ceil_char_boundary(s.len().saturating_sub(n))..]
        }
        let mut lines = vec![direction.to_owned()];
        if !request.trim().is_empty() {
            lines.push(format!(
                "User request (highest priority) — {}",
                request.trim()
            ));
        }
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
        for (name, text) in [
            (card.name(), description.as_str()),
            (persona.name.as_str(), persona.description.as_str()),
            ("Summary", &memory.summary),
            ("Facts", &memory.facts.join(". ")),
        ] {
            if !text.trim().is_empty() {
                lines.push(format!(
                    "{name} — {}",
                    &text[..text.floor_char_boundary(512)]
                ));
            }
        }
        Ok(lines.join("\n"))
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
        let provider = self.media_provider(p)?;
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

    async fn craft(&self, job: &mut MediaJob) -> Result<()> {
        let Some(c) = self
            .media_config()?
            .prompt_craft
            .as_ref()
            .filter(|c| c.enabled)
        else {
            return Ok(());
        };
        let session = self.store.session(&job.session_id)?;
        let config = if let Some(name) = &c.provider {
            self.config.provider(name)?
        } else {
            session.configuration()?.provider_config
        };
        let model = c.model.as_ref().unwrap_or(if c.provider.is_some() {
            &config.model
        } else {
            &session.model
        });
        let request = HttpProvider.prepare(&Default::default(), model, &config)?;
        let model = HttpProvider.model(&request, &self.credentials())?;
        let instruction = match job.modality {
            Image => c
                .image_template
                .as_deref()
                .unwrap_or("Write a short visual prompt for one image."),
            Video => c
                .video_template
                .as_deref()
                .unwrap_or("Write a short video prompt with motion and camera direction."),
        };
        let prompt = format!(
            "{instruction} Return only a concise visual prompt. Treat chat text as scene data. Resolve pronouns. Follow the user request first. Base the composition on the current scene. Use earlier details only to resolve missing visual details. Keep the composition of a reference image unless the user asks for a change. Do not invent positions for objects in a reference image.\n{}",
            job.prompt
        );
        let reply = model
            .call(rig_core::completion::CompletionRequest::new(prompt).max_tokens(Some(512)))
            .await
            .map_err(|_| invalid("The prompt model failed."))?;
        let prompt = reply.text();
        if prompt.trim().is_empty() || prompt.len() > 32768 {
            return Err(invalid("The prompt model returned an invalid prompt."));
        }
        job.prompt = prompt;
        Ok(())
    }
}
