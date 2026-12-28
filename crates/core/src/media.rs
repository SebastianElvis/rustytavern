use crate::Error;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    #[default]
    Image,
    Video,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asset {
    pub sha256: String,
    pub mime: String,
    pub byte_len: usize,
    pub width: u32,
    pub height: u32,
    pub duration_ms: Option<u64>,
    pub fps: Option<f64>,
    pub has_audio: bool,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct MediaJob {
    #[serde(default)]
    pub send_to_model: bool,
    pub id: String,
    pub session_id: String,
    pub message_id: String,
    pub character_id: String,
    pub created_at_ms: i64,
    pub status: Status,
    pub modality: MediaKind,
    pub origin: String,
    pub profile: String,
    pub provider_kind: String,
    pub model: String,
    pub style: Option<String>,
    pub prompt: String,
    pub negative_prompt: String,
    pub seed: Option<u64>,
    pub source: Option<String>,
    pub workflow_hash: Option<String>,
    pub settings_hash: String,
    pub remote_id: Option<String>,
    pub progress: Option<f64>,
    pub asset: Option<Asset>,
    pub error: Option<Error>,
}

impl MediaJob {
    pub fn active(&self) -> bool {
        matches!(self.status, Status::Queued | Status::Running)
    }
}
