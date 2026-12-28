use super::*;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MediaConfig {
    pub default_image_profile: Option<String>,
    pub default_video_profile: Option<String>,
    pub default_style: Option<String>,
    pub auto_illustrate: bool,
    pub tools: bool,
    pub max_image_bytes: Option<usize>,
    pub max_video_bytes: Option<usize>,
    pub max_duration_seconds: Option<u32>,
    pub providers: BTreeMap<String, MediaProvider>,
    pub profiles: BTreeMap<String, Profile>,
    pub styles: BTreeMap<String, Style>,
    pub workflows: BTreeMap<String, Workflow>,
    pub prompt_craft: Option<Craft>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaProvider {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    pub provider_ref: Option<String>,
    pub endpoint: Option<String>,
    #[serde(default)]
    pub allow_loopback: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub modality: MediaKind,
    pub provider: String,
    #[serde(default)]
    pub model: String,
    pub workflow: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub aspect_ratio: Option<String>,
    pub resolution: Option<String>,
    pub duration_seconds: Option<u32>,
    pub generate_audio: Option<bool>,
    pub timeout_seconds: Option<u64>,
    pub seed: Option<u64>,
    pub steps: Option<u32>,
    pub cfg: Option<f64>,
    pub frames: Option<u32>,
    pub fps: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Style {
    pub positive_prefix: String,
    pub positive_suffix: String,
    pub negative_prompt: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Character {
    pub appearance_prompt: String,
    pub negative_prompt: String,
    pub default_style: Option<String>,
    pub reference_asset_uri: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workflow {
    pub path: String,
    pub output_node: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Craft {
    pub enabled: bool,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub image_template: Option<String>,
    pub video_template: Option<String>,
}

impl MediaConfig {
    pub(super) fn limit(&self, kind: MediaKind) -> usize {
        match kind {
            Image => self.max_image_bytes.unwrap_or(32 << 20).min(32 << 20),
            Video => self.max_video_bytes.unwrap_or(256 << 20).min(256 << 20),
        }
    }
    pub(super) fn duration(&self) -> u32 {
        self.max_duration_seconds.unwrap_or(60).min(600)
    }
    pub fn default_profile(&self, kind: MediaKind) -> Option<&str> {
        match kind {
            Image => self.default_image_profile.as_deref(),
            Video => self.default_video_profile.as_deref(),
        }
    }

    pub fn openrouter(name: &str) -> Result<Self> {
        Ok(serde_json::from_value(json!({
            "default_image_profile":"image","default_video_profile":"video",
            "providers":{"router":{"kind":"openrouter","provider_ref":name}},
            "profiles":{
                "image":{"modality":"image","provider":"router","model":"black-forest-labs/flux.2-klein-4b"},
                "video":{"modality":"video","provider":"router","model":"x-ai/grok-imagine-video-1.5-lite","resolution":"480p","duration_seconds":3,"generate_audio":false}
            }
        }))?)
    }
}
