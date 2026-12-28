mod comfy;
use super::*;
use crate::provider::{CredentialResolver, ProviderConfig, ProviderKind, catalog::OPENUNCENSORED};
use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::{
    Client, RequestBuilder, Url,
    multipart::{Form, Part},
};
fn part((mime, bytes): (String, Vec<u8>), name: &str) -> Result<Part> {
    Part::bytes(bytes)
        .file_name(name.to_owned())
        .mime_str(&mime)
        .map_err(|_| unsupported())
}
use rig_core::providers::{
    gemini::GeminiConfig,
    openai::{OpenAIConfig, wire},
    xai,
};

fn bad() -> Error {
    Error::new(
        "media_provider",
        "The media provider returned an invalid response.",
    )
}
fn unsupported() -> Error {
    invalid("The model does not support the selected media settings.")
}
fn field<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(bad)
}

pub(super) struct Provider {
    pub kind: String,
    base: String,
    key: String,
    http: Client,
}

fn shared_kind(chat: &ProviderConfig) -> Result<&'static str> {
    match chat.kind {
        ProviderKind::OpenRouter => Ok("openrouter"),
        ProviderKind::OpenAi => Ok("openai"),
        ProviderKind::Gemini => Ok("gemini"),
        ProviderKind::Custom if chat.endpoint.as_deref() == Some(OPENUNCENSORED) => {
            Ok("openuncensored")
        }
        _ => Err(unsupported()),
    }
}

impl Application {
    pub(super) fn media_provider(&self, media: &MediaConfig, name: &str) -> Result<Provider> {
        let config = media
            .providers
            .get(name)
            .ok_or_else(|| invalid("The media provider does not exist."))?;
        let kind = &config.kind;
        let mut endpoint = config.endpoint.clone();
        let key = if let Some(name) = &config.provider_ref {
            let chat = self.config.provider(name)?;
            if endpoint.is_some() || config.api_key.is_some() || shared_kind(&chat)? != kind {
                return Err(invalid(
                    "The media provider must use the kind and endpoint of its provider reference.",
                ));
            }
            endpoint = chat.endpoint;
            self.credentials().resolve(&format!("config:{name}"))?
        } else if config.api_key.is_some() {
            self.credentials()
                .resolve(&format!("media_config:{name}"))?
        } else if matches!(kind.as_str(), "comfyui" | "a1111") {
            String::new()
        } else {
            return Err(invalid("The media provider needs a key."));
        };
        let base = endpoint
            .as_deref()
            .unwrap_or(match kind.as_str() {
                "openrouter" => "https://openrouter.ai/api/v1",
                "openai" => "https://api.openai.com/v1",
                "openuncensored" => OPENUNCENSORED,
                "gemini" => "https://generativelanguage.googleapis.com",
                "xai" => "https://api.x.ai",
                "venice" => "https://api.venice.ai/api/v1",
                "minimax" => "https://api.minimax.io/v1",
                "fal" => "https://queue.fal.run",
                "novelai" => "https://image.novelai.net",
                "comfyui" | "a1111" => "",
                _ => return Err(unsupported()),
            })
            .trim_end_matches('/');
        let base = base
            .strip_suffix("/chat/completions")
            .or_else(|| base.strip_suffix("/responses"))
            .unwrap_or(base);
        let url = Url::parse(base).map_err(|_| invalid("The media endpoint is invalid."))?;
        let local = url.host_str() == Some("localhost")
            || url.host_str().is_some_and(|s| {
                s.trim_matches(['[', ']'])
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback())
            });
        if !(if local {
            config.allow_loopback && matches!(url.scheme(), "http" | "https")
        } else {
            url.scheme() == "https"
        }) || url.query().is_some()
            || url.fragment().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(invalid(
                "Use an HTTPS endpoint or enable loopback for a local provider.",
            ));
        }
        let http = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(15))
            .build()
            .map_err(|_| bad())?;
        Ok(Provider {
            kind: kind.clone(),
            base: base.into(),
            key,
            http,
        })
    }
    fn media_source(
        &self,
        media: &mut MediaConfig,
        provider: Option<&str>,
        provider_ref: Option<&str>,
    ) -> Result<String> {
        match (provider, provider_ref) {
            (Some(id), None) => Ok(id.into()),
            (None, Some(id)) => {
                let kind = shared_kind(&self.config.provider(id)?)?;
                let key = format!("chat-{id}");
                let entry = media
                    .providers
                    .entry(key.clone())
                    .or_insert_with(|| MediaProvider {
                        kind: kind.into(),
                        provider_ref: Some(id.into()),
                        endpoint: None,
                        api_key: None,
                        allow_loopback: false,
                    });
                if entry.provider_ref.as_deref() != Some(id) {
                    return Err(invalid("The media provider name is in use."));
                }
                Ok(key)
            }
            _ => Err(invalid("Select a provider.")),
        }
    }

    /// The method lists models without creating a profile.
    pub async fn media_catalog(
        &self,
        kind: MediaKind,
        provider: Option<&str>,
        provider_ref: Option<&str>,
    ) -> Result<Value> {
        let mut media = self.config.media.clone().unwrap_or_default();
        let source = self.media_source(&mut media, provider, provider_ref)?;
        self.media_provider(&media, &source)?.catalog(kind).await
    }

    /// The method sets one media default. A new profile uses an existing provider.
    pub fn set_media_model(
        &mut self,
        kind: MediaKind,
        name: &str,
        model: &str,
        provider: Option<&str>,
        provider_ref: Option<&str>,
    ) -> Result<()> {
        let mut media = self.config.media.clone().unwrap_or_default();
        if let Some(profile) = media.profiles.get_mut(name) {
            if provider.is_some() || provider_ref.is_some() || profile.modality != kind {
                return Err(invalid("Choose a new profile name."));
            }
            profile.model = model.into();
        } else {
            if !rustytavern_core::valid_id(name) {
                return Err(invalid(
                    "Use letters, digits, dots, underscores or hyphens for the profile name.",
                ));
            }
            let source = self.media_source(&mut media, provider, provider_ref)?;
            media.profiles.insert(
                name.into(),
                serde_json::from_value(json!({
                    "provider": source, "model": model, "modality": kind
                }))?,
            );
        }
        match kind {
            Image => media.default_image_profile = Some(name.into()),
            Video => media.default_video_profile = Some(name.into()),
        }
        let profile = &media.profiles[name];
        self.media_provider(&media, &profile.provider)?
            .validate_profile(profile, &media)?;
        self.config.media = Some(media);
        Ok(())
    }
    pub async fn media_models(&self, profile: &str) -> Result<Value> {
        let media = self.media_config()?;
        let p = media.profiles.get(profile).ok_or_else(unsupported)?;
        self.media_provider(media, &p.provider)?
            .catalog(p.modality)
            .await
    }
}

async fn read(req: RequestBuilder, max: usize) -> Result<Vec<u8>> {
    let mut response = req
        .send()
        .await
        .map_err(|_| Error::new("media_transport", "The media provider did not respond."))?;
    if response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err(Error::new(
            "rate_limit",
            "The media provider has too many requests.",
        ));
    }
    if response.status() == reqwest::StatusCode::BAD_REQUEST {
        let mut bytes = Vec::new();
        while let Ok(Some(chunk)) = response.chunk().await {
            if bytes.len() + chunk.len() > 16384 {
                break;
            }
            bytes.extend_from_slice(&chunk);
        }
        let reason = String::from_utf8_lossy(&bytes).to_lowercase();
        let has = |terms: &[&str]| terms.iter().any(|s| reason.contains(s));
        let hint = if has(&[
            "safety",
            "moderation",
            "content_policy",
            "content policy",
            "content_filter",
        ]) {
            "The provider rejected the content."
        } else if has(&["too long", "length", "tokens", "characters", "too large"]) {
            "The request exceeds a provider limit. Shorten the prompt or reduce the image size."
        } else if has(&[
            "reference",
            "input_image",
            "input image",
            "image_url",
            "image edit",
        ]) {
            "Check the reference image and the model's input requirements."
        } else if has(&["model"]) {
            "Check the model and its settings."
        } else {
            "Check the prompt and the selected model settings."
        };
        return Err(Error::new(
            "media_provider",
            format!("The media provider returned HTTP 400. {hint}"),
        ));
    }
    if !response.status().is_success() {
        return Err(Error::new(
            "media_provider",
            format!(
                "The media provider returned HTTP {}.",
                response.status().as_u16()
            ),
        ));
    }
    let large = || invalid("The result exceeds the media byte limit.");
    if response.content_length().is_some_and(|n| n > max as u64) {
        return Err(large());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| bad())? {
        if bytes.len() + chunk.len() > max {
            return Err(large());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
async fn json_response(req: RequestBuilder) -> Result<Value> {
    Ok(serde_json::from_slice(&read(req, 4 << 20).await?)?)
}
fn decode(s: &str) -> Result<Vec<u8>> {
    STANDARD.decode(s).map_err(|_| bad())
}
fn data_url((mime, bytes): &(String, Vec<u8>)) -> String {
    format!("data:{mime};base64,{}", STANDARD.encode(bytes))
}

impl Provider {
    pub(super) fn hash(&self, p: &Profile) -> Result<String> {
        Ok(digest(&serde_json::to_vec(&(&self.kind, &self.base, p))?))
    }
    pub(super) fn validate(&self, job: &MediaJob, p: &Profile, m: &MediaConfig) -> Result<()> {
        if self.kind == "openuncensored" && job.modality == Video && job.source.is_none() {
            return Err(invalid(
                "Select a reference image for OpenUncensored video.",
            ));
        }
        if job.model != p.model
            && (self.kind != "openuncensored"
                || job.modality != Image
                || job.source.is_none()
                || !job.model.split('/').all(rustytavern_core::valid_id))
        {
            return Err(invalid(
                "Select an OpenUncensored editing model and a reference image.",
            ));
        }
        if p.modality != job.modality
            || (self.kind == "novelai" && job.seed.is_some_and(|n| n > u32::MAX as u64))
            || (job.source.is_some() && matches!(self.kind.as_str(), "xai" | "venice" | "minimax"))
        {
            return Err(unsupported());
        }
        self.validate_profile(p, m)
    }
    fn validate_profile(&self, p: &Profile, m: &MediaConfig) -> Result<()> {
        if (self.kind == "comfyui") != p.workflow.is_some()
            || (self.kind != "comfyui"
                && (p.model.is_empty() || !p.model.split('/').all(rustytavern_core::valid_id)))
            || p.duration_seconds
                .is_some_and(|d| d == 0 || d > m.duration())
            || p.width.is_some() != p.height.is_some()
            || [p.width, p.height]
                .into_iter()
                .flatten()
                .any(|v| v == 0 || v > 8192)
            || (p.modality == Image && (p.duration_seconds.is_some() || p.generate_audio.is_some()))
            || (p.modality == Video
                && !matches!(
                    self.kind.as_str(),
                    "openrouter" | "openuncensored" | "openai" | "gemini" | "fal" | "comfyui"
                ))
            || !self.supports_model(p.modality, &p.model)
            || (p.modality == Video
                && self.kind == "openai"
                && !matches!(p.duration_seconds.unwrap_or(4), 4 | 8 | 12 | 16 | 20))
            || (p.width.is_some() && (p.aspect_ratio.is_some() || p.resolution.is_some()))
        {
            return Err(unsupported());
        }
        Ok(())
    }
    fn auth(&self, req: RequestBuilder) -> RequestBuilder {
        if self.key.is_empty() {
            return req;
        }
        match self.kind.as_str() {
            "gemini" => req.header("x-goog-api-key", &self.key),
            "fal" => req.header("Authorization", format!("Key {}", self.key)),
            _ => req.bearer_auth(&self.key),
        }
    }
    fn get(&self, path: &str) -> RequestBuilder {
        self.auth(self.http.get(format!("{}/{path}", self.base)))
    }
    fn post(&self, path: &str) -> RequestBuilder {
        self.auth(self.http.post(format!("{}/{path}", self.base)))
    }
    fn supports_model(&self, kind: MediaKind, id: &str) -> bool {
        match (self.kind.as_str(), kind) {
            ("openai", Image) => id.starts_with("gpt-image-"),
            ("openai", Video) => id.starts_with("sora-"),
            ("gemini", Image) => id.contains("image") && !id.starts_with("veo-"),
            ("gemini", Video) => id.starts_with("veo-"),
            _ => true,
        }
    }
    async fn catalog(&self, kind: MediaKind) -> Result<Value> {
        let path = match self.kind.as_str() {
            "openrouter" | "openuncensored" => {
                if kind == Image {
                    "images/models"
                } else {
                    "videos/models"
                }
            }
            "openai" => "models",
            "gemini" => "v1beta/models?pageSize=1000",
            _ => return Err(unsupported()),
        };
        let mut catalog = json_response(self.get(path).timeout(Duration::from_secs(20))).await?;
        if self.kind == "gemini" {
            let models = catalog["models"].as_array().ok_or_else(bad)?;
            catalog = json!({"data": models.iter().filter_map(|m| m["name"].as_str())
                .map(|name| json!({"id":name.trim_start_matches("models/")})).collect::<Vec<_>>()});
        }
        catalog["data"].as_array_mut().ok_or_else(bad)?.retain(|m| {
            m["id"]
                .as_str()
                .is_some_and(|id| self.supports_model(kind, id))
        });
        Ok(catalog)
    }
    async fn check_model(&self, p: &Profile, j: &MediaJob) -> Result<()> {
        let catalog = self.catalog(p.modality).await?;
        let model = catalog["data"]
            .as_array()
            .ok_or_else(bad)?
            .iter()
            .find(|m| m["id"] == j.model)
            .ok_or_else(unsupported)?;
        if self.kind == "openuncensored" {
            let Some(operations) = model["operations"].as_array() else {
                return Err(unsupported());
            };
            let operation = if j.source.is_some() {
                "edit"
            } else {
                "generate"
            };
            if !operations.iter().any(|v| v == operation) {
                return Err(invalid(if j.source.is_some() {
                    "This model accepts text only. Remove the reference image or select an image editing model."
                } else {
                    "This model requires a reference image. Select an image or a text-to-image model."
                }));
            }
            return Ok(());
        }
        let image = p.modality == Image;
        let params = &model["supported_parameters"];
        let includes =
            |list: &Value, v: Value| list.as_array().is_some_and(|values| values.contains(&v));
        let refs = &params["input_references"];
        if (image
            && (refs["min"].as_u64().unwrap_or_default() > u64::from(j.source.is_some())
                || (j.source.is_some() && refs["max"].as_u64().unwrap_or_default() == 0)))
            || (!image
                && (includes(&model["required_input_modalities"], json!("video"))
                    || (j.source.is_none()
                        && includes(&model["required_input_modalities"], json!("image")))
                    || (j.source.is_some()
                        && !includes(&model["supported_frame_images"], json!("first_frame")))))
            || (j.seed.is_some()
                && if image {
                    params["seed"].is_null()
                } else {
                    model["seed"] != true
                })
            || (p.generate_audio == Some(true) && model["generate_audio"] != true)
        {
            return Err(unsupported());
        }
        for (key, value) in [
            ("aspect_ratio", json!(p.aspect_ratio)),
            ("resolution", json!(p.resolution)),
            ("duration", json!(p.duration_seconds)),
            ("size", json!(size(p))),
        ] {
            if value.is_null() {
                continue;
            }
            if image && key == "size" && !params[key].is_null() {
                continue;
            }
            let values = if image {
                &params[key]["values"]
            } else {
                &model[format!("supported_{key}s")]
            };
            if !includes(values, value) {
                return Err(unsupported());
            }
        }
        Ok(())
    }

    pub(super) async fn generate(
        &self,
        app: &Application,
        p: &Profile,
        j: &mut MediaJob,
    ) -> Result<Vec<u8>> {
        let limit = app.media_config()?.limit(j.modality);
        if j.remote_id.is_none() {
            if self.kind == "openrouter" || (self.kind == "openuncensored" && j.modality == Image) {
                self.check_model(p, j).await?
            }
            let source = app.source_image(j)?;
            app.craft(j, false).await?;
            check_prompt(j)?;

            let prompt = if j.negative_prompt.is_empty() {
                j.prompt.clone()
            } else {
                format!("{}\nAvoid: {}", j.prompt, j.negative_prompt)
            };
            let mut body = json!({"model":j.model,"prompt":prompt,"aspect_ratio":p.aspect_ratio,"resolution":p.resolution,"duration":p.duration_seconds,"generate_audio":p.generate_audio,"seed":j.seed,"size":size(p)});
            body.as_object_mut().unwrap().retain(|_, v| !v.is_null());
            let id = match self.kind.as_str() {
                "openrouter" => {
                    if let Some(source) = &source {
                        let mut item =
                            json!({"type":"image_url","image_url":{"url":data_url(source)}});
                        if j.modality == Video {
                            item["frame_type"] = json!("first_frame");
                            body["frame_images"] = json!([item])
                        } else {
                            body["input_references"] = json!([item])
                        }
                    }
                    if j.modality == Image {
                        body["response_format"] = json!("b64_json");
                        let response: Value = serde_json::from_slice(
                            &read(self.post("images").json(&body), limit * 4 / 3 + 65536).await?,
                        )?;
                        return decode(field(&response["data"][0], "b64_json")?);
                    }
                    let reply = json_response(self.post("videos").json(&body)).await?;
                    let id = field(&reply, "id")?;
                    let url = reply["polling_url"].as_str().unwrap_or_default();
                    let prefix = if url.is_empty() {
                        ""
                    } else {
                        self.region(url, id)?
                    };
                    format!("{prefix}{id}")
                }
                "comfyui" => self.comfy_submit(app, p, j, source).await?,
                "novelai" => {
                    use std::io::{Cursor, Read};
                    let mut params = json!({"width":p.width.unwrap_or(832),"height":p.height.unwrap_or(1216),"steps":p.steps.unwrap_or(28),"scale":p.cfg.unwrap_or(5.),"sampler":"k_euler_ancestral","n_samples":1,"negative_prompt":j.negative_prompt,"seed":j.seed});
                    let action = if let Some((_, bytes)) = source {
                        params["image"] = json!(STANDARD.encode(bytes));
                        params["strength"] = json!(0.6);
                        params["noise"] = json!(0.1);
                        "img2img"
                    } else {
                        "generate"
                    };
                    let body = json!({"input":j.prompt,"model":p.model,"action":action,"parameters":params});
                    let bytes =
                        read(self.post("ai/generate-image").json(&body), limit + 65536).await?;
                    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| bad())?;
                    let mut image = Vec::new();
                    zip.by_index(0)
                        .map_err(|_| bad())?
                        .take(limit as u64 + 1)
                        .read_to_end(&mut image)?;
                    return Ok(image);
                }
                "a1111" => {
                    let mut body = json!({"prompt":j.prompt,"negative_prompt":j.negative_prompt,"seed":j.seed.map_or(-1,|v|v as i64),"width":p.width.unwrap_or(512),"height":p.height.unwrap_or(512),"steps":p.steps.unwrap_or(20),"cfg_scale":p.cfg.unwrap_or(7.),"override_settings":{"sd_model_checkpoint":p.model}});
                    let mode = if let Some(s) = source {
                        body["init_images"] = json!([data_url(&s)]);
                        "img2img"
                    } else {
                        "txt2img"
                    };
                    let reply: Value = serde_json::from_slice(
                        &read(
                            self.post(&format!("sdapi/v1/{mode}")).json(&body),
                            limit * 4 / 3 + 65536,
                        )
                        .await?,
                    )?;
                    return decode(reply["images"][0].as_str().ok_or_else(bad)?);
                }
                "fal" => {
                    if let Some(s) = source {
                        body["image_url"] = json!(data_url(&s))
                    }
                    body.as_object_mut().unwrap().remove("model");
                    let reply = json_response(self.post(&p.model).json(&body)).await?;
                    field(&reply, "request_id")?.into()
                }
                "openai" | "openuncensored" if j.modality == Image && source.is_some() => {
                    let form = Form::new()
                        .text("model", j.model.clone())
                        .text("prompt", prompt)
                        .text("size", size(p).unwrap_or("1024x1024".into()))
                        .part(
                            "image",
                            part(source.ok_or_else(unsupported)?, "reference.png")?,
                        );
                    let reply: Value = serde_json::from_slice(
                        &read(
                            self.post("images/edits").multipart(form),
                            limit * 4 / 3 + 65536,
                        )
                        .await?,
                    )?;
                    return decode(field(&reply["data"][0], "b64_json")?);
                }
                "openuncensored" if j.modality == Image => {
                    body["response_format"] = json!("b64_json");
                    let reply: Value = serde_json::from_slice(
                        &read(
                            self.post("images/generations").json(&body),
                            limit * 4 / 3 + 65536,
                        )
                        .await?,
                    )?;
                    return decode(field(&reply["data"][0], "b64_json")?);
                }
                _ if j.modality == Image => {
                    return self.rig_image(p, &prompt, source, j.seed).await;
                }
                "gemini" => {
                    let mut input = json!({"prompt":j.prompt});
                    if let Some((mime, bytes)) = source {
                        input["image"] =
                            json!({"mimeType":mime,"bytesBase64Encoded":STANDARD.encode(bytes)})
                    }
                    let mut params = json!({"aspectRatio":p.aspect_ratio,"resolution":p.resolution,"durationSeconds":p.duration_seconds,"generateAudio":p.generate_audio,"negativePrompt":j.negative_prompt,"seed":j.seed});
                    params.as_object_mut().unwrap().retain(|_, v| !v.is_null());
                    let reply = json_response(
                        self.post(&format!("v1beta/models/{}:predictLongRunning", p.model))
                            .json(&json!({"instances":[input],"parameters":params})),
                    )
                    .await?;
                    field(&reply, "name")?.into()
                }
                "openuncensored" => {
                    body["image"] = json!(data_url(&source.ok_or_else(unsupported)?));
                    if let Some(seconds) = body.as_object_mut().unwrap().remove("duration") {
                        body["seconds"] = seconds;
                    }
                    let reply = json_response(self.post("videos").json(&body)).await?;
                    field(&reply, "id")?.into()
                }
                "openai" => {
                    let mut form = Form::new()
                        .text("model", p.model.clone())
                        .text("prompt", prompt)
                        .text("seconds", p.duration_seconds.unwrap_or(4).to_string())
                        .text("size", size(p).unwrap_or("1280x720".into()));
                    if let Some(s) = source {
                        form = form.part("input_reference", part(s, "reference.png")?)
                    }
                    let reply = json_response(self.post("videos").multipart(form)).await?;
                    field(&reply, "id")?.into()
                }
                _ => return Err(unsupported()),
            };
            if !id.split('/').all(rustytavern_core::valid_id)
                || (!self.key.is_empty() && id.contains(&self.key))
            {
                return Err(bad());
            }
            j.remote_id = Some(id);
            app.store.save_media(j, Some(Status::Running))?;
        }
        let remote = j.remote_id.as_deref().ok_or_else(bad)?;
        let fal = p.model.split('/').take(2).collect::<Vec<_>>().join("/");
        let (root, id) = match remote.split_once('/') {
            Some((region @ ("us" | "eu"), id))
                if self.kind == "openrouter" && self.base == "https://openrouter.ai/api/v1" =>
            {
                (format!("https://{region}.openrouter.ai/api/v1"), id)
            }
            _ => (self.base.clone(), remote),
        };
        let url = format!("{root}/videos/{id}");
        loop {
            let req = match self.kind.as_str() {
                "comfyui" => self.get(&format!("history/{id}")),
                "fal" => self.get(&format!("{fal}/requests/{id}/status")),
                "gemini" => self.get(&format!("v1beta/{id}")),
                _ => self.auth(self.http.get(&url)),
            };
            let status = match json_response(req).await {
                Err(e) if e.code == "rate_limit" => {
                    tokio::time::sleep(Duration::from_secs(30)).await;
                    continue;
                }
                other => other?,
            };
            match self.kind.as_str() {
                "comfyui" => {
                    if let Some(item) = status.get(id) {
                        return self.comfy_result(app, p, item, limit).await;
                    }
                }
                "fal" if status["status"] == "COMPLETED" => {
                    let result = json_response(self.get(&format!("{fal}/requests/{id}"))).await?;
                    let output = if j.modality == Image {
                        &result["images"][0]
                    } else {
                        &result["video"]
                    };
                    let url = Url::parse(field(output, "url")?).map_err(|_| bad())?;
                    if !(url.scheme() == "https"
                        && url
                            .host_str()
                            .is_some_and(|s| s.ends_with(".fal.media") || s == "fal.media"))
                        && !url.as_str().starts_with(&format!("{}/", self.base))
                    {
                        return Err(bad());
                    }
                    return read(self.http.get(url), limit).await;
                }
                "gemini" if status["done"] == true => {
                    let uri = field(
                        &status["response"]["generateVideoResponse"]["generatedSamples"][0]["video"],
                        "uri",
                    )?;
                    if !uri.starts_with(&format!("{}/", self.base)) {
                        return Err(bad());
                    }
                    return read(self.auth(self.http.get(uri)), limit).await;
                }
                _ if status["status"] == "completed" => {
                    let content = format!("{url}/content");
                    let download = status["unsigned_urls"][0].as_str().unwrap_or(&content);
                    if download.split('?').next() != Some(&content) {
                        return Err(bad());
                    }
                    return read(self.auth(self.http.get(download)), limit).await;
                }
                _ if status.get("error").is_some_and(|v| !v.is_null())
                    || matches!(
                        status["status"].as_str(),
                        Some("failed" | "cancelled" | "expired" | "FAILED" | "CANCELLED")
                    ) =>
                {
                    return Err(bad());
                }
                _ => {}
            }
            if let Some(n) = status["progress"].as_f64()
                && Some(n) != j.progress
            {
                j.progress = Some(n);
                app.store.save_media(j, Some(Status::Running))?;
            }
            tokio::time::sleep(Duration::from_secs(if self.kind == "openrouter" {
                10
            } else {
                2
            }))
            .await;
        }
    }

    fn region(&self, url: &str, id: &str) -> Result<&'static str> {
        if url == format!("{}/videos/{id}", self.base) {
            return Ok("");
        }
        if self.base == "https://openrouter.ai/api/v1" {
            for region in ["us", "eu"] {
                if url == format!("https://{region}.openrouter.ai/api/v1/videos/{id}") {
                    return Ok(if region == "us" { "us/" } else { "eu/" });
                }
            }
        }
        Err(bad())
    }
    async fn rig_image(
        &self,
        p: &Profile,
        prompt: &str,
        source: Option<(String, Vec<u8>)>,
        seed: Option<u64>,
    ) -> Result<Vec<u8>> {
        use rig_core::image_generation::ImageGenerationRequestBuilder;
        let http = rig_reqwest::ReqwestClient::from(self.http.clone());
        let model: rig_core::DynModel<rig_core::operation::ImageGeneration> =
            if self.kind == "gemini" {
                GeminiConfig::new(self.key.clone())
                    .with_base_url(self.base.clone())
                    .connect(http)
                    .image_generation(&p.model)
                    .into()
            } else {
                let dialect = match self.kind.as_str() {
                    "openai" => &wire::OPENAI,
                    "xai" => &xai::DIALECT,
                    "minimax" => &wire::MINIMAX,
                    "venice" => &wire::VENICE,
                    _ => return Err(unsupported()),
                };
                OpenAIConfig::with_key(dialect, self.key.clone())
                    .with_base_url(self.base.clone())
                    .connect(http)
                    .image_generation(&p.model)
                    .into()
            };
        let mut req = ImageGenerationRequestBuilder::new(prompt)
            .width(p.width.unwrap_or(1024))
            .height(p.height.unwrap_or(1024));
        if let Some(ratio) = &p.aspect_ratio {
            req = req.additional_params(if self.kind == "gemini" {
                json!({"generationConfig":{"imageConfig":{"aspectRatio":ratio}}})
            } else {
                json!({"aspect_ratio":ratio})
            });
        }
        if let Some(seed) = seed {
            req = req.additional_params(json!({"seed":seed}))
        }
        if let Some((mime, bytes)) = source {
            req = req.image(image(&mime, bytes));
        }
        Ok(model.call(req.build()).await.map_err(|_| bad())?.image)
    }
}
use rig_core::message::{self, UserContent};
fn image(mime: &str, bytes: Vec<u8>) -> message::Image {
    message::Image {
        data: message::DocumentSourceKind::base64(STANDARD.encode(bytes)),
        media_type: Some(match mime {
            "image/png" => message::ImageMediaType::PNG,
            "image/jpeg" => message::ImageMediaType::JPEG,
            "image/webp" => message::ImageMediaType::WEBP,
            _ => message::ImageMediaType::GIF,
        }),
        detail: None,
        native: None,
    }
}
impl Application {
    pub fn chat_attachments(&self, session: &str) -> Result<Vec<UserContent>> {
        let jobs = self.store.media_jobs(Some(session))?;
        if !jobs.iter().any(|j| j.send_to_model) {
            return Ok(Vec::new());
        }
        let history = memory::visible(self.store.as_ref(), &self.store.session(session)?)?;
        let mut total = 0;
        let mut parts = Vec::new();
        for job in jobs
            .iter()
            .filter(|j| j.send_to_model && history.iter().any(|m| m.id == j.message_id))
        {
            let a = job.asset.as_ref().ok_or_else(bad)?;
            total += a.byte_len;
            if total > 32 << 20 || parts.len() >= 4 {
                return Err(invalid(
                    "Share up to four files and 32 MiB with the chat model.",
                ));
            }
            let bytes = self.media_bytes(job)?;
            parts.push(match job.modality {
                Image => UserContent::Image(image(&a.mime, bytes)),
                Video => UserContent::Video(message::Video {
                    data: message::DocumentSourceKind::base64(STANDARD.encode(bytes)),
                    media_type: Some(if a.mime == "video/mp4" {
                        message::VideoMediaType::MP4
                    } else {
                        message::VideoMediaType::WEBM
                    }),
                    additional_params: None,
                }),
            })
        }
        Ok(parts)
    }
}
fn size(p: &Profile) -> Option<String> {
    Some(format!("{}x{}", p.width?, p.height?))
}
