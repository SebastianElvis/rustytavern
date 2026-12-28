use super::*;
use rustytavern_core::{bounded_read, checked_file};
use std::{
    io::{Cursor, Write},
    path::Path,
};

fn path(asset: &Asset) -> String {
    format!(
        "media/{}/{}.{}",
        &asset.sha256[..2],
        asset.sha256,
        asset.mime.split('/').next_back().unwrap_or_default()
    )
}

impl Application {
    pub async fn import_image(
        &self,
        session: String,
        message: Option<String>,
        bytes: Vec<u8>,
    ) -> Result<MediaJob> {
        let target = self.store.session(&session)?;
        let message_id = message
            .or(target.head)
            .ok_or_else(|| invalid("Select a message first."))?;
        if !self
            .store
            .history(&session)?
            .iter()
            .any(|m| m.id == message_id)
        {
            return Err(invalid("Select a message on this branch."));
        }
        let job = MediaJob {
            id: new_id("media"),
            session_id: session,
            message_id,
            created_at_ms: now_ms(),
            character_id: target.character_id,
            origin: "uploaded".into(),
            status: Status::Completed,
            asset: Some(self.save_asset(Image, bytes).await?),
            ..Default::default()
        };
        self.store.save_media(&job, None)?;
        Ok(job)
    }

    pub fn media_bytes(&self, job: &MediaJob) -> Result<Vec<u8>> {
        let asset = job
            .asset
            .as_ref()
            .ok_or_else(|| invalid("The job has no file."))?;
        if asset.sha256.len() != 64 || !asset.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(invalid("The file ID is invalid."));
        }
        let bytes = bounded_read(
            &checked_file(&self.home, &path(asset))?,
            self.config
                .media
                .as_ref()
                .unwrap_or(&MediaConfig::default())
                .limit(job.modality),
        )?;
        if digest(&bytes) != asset.sha256 {
            return Err(invalid("The media file changed."));
        }
        Ok(bytes)
    }
    pub(super) fn workflow(&self, p: &Profile) -> Result<Option<Vec<u8>>> {
        let Some(name) = &p.workflow else {
            return Ok(None);
        };
        let w = self
            .media_config()?
            .workflows
            .get(name)
            .ok_or_else(|| invalid("The workflow does not exist."))?;
        let path = w.path.strip_prefix("workflows/").unwrap_or(&w.path);
        let file = checked_file(&self.home, &format!("workflows/{path}"))?;
        Ok(Some(bounded_read(&file, 1 << 20)?))
    }
    pub(super) fn source_image(&self, job: &MediaJob) -> Result<Option<(String, Vec<u8>)>> {
        let Some(source) = &job.source else {
            return Ok(None);
        };
        let bytes = if source.starts_with("media-") || source.starts_with("fork-") {
            let source = self.store.media_job(source)?;
            if source.session_id != job.session_id || source.modality != Image {
                return Err(invalid("Select an image from this session."));
            }
            self.media_bytes(&source)?
        } else {
            let card = self.store.card(&job.character_id)?;
            if source == "portrait" {
                card.portrait()
                    .ok_or_else(|| invalid("The card has no portrait."))?
                    .into_owned()
            } else {
                card.embedded_asset(source)?
            }
        };
        if bytes.len() > self.media_config()?.limit(Image) {
            return Err(invalid("The reference image exceeds the byte limit."));
        }
        let (mime, image) = decode_image(&bytes)?;
        if source == "portrait" {
            // PNG cards can store the complete character document in metadata.
            let mut clean = Cursor::new(Vec::new());
            image
                .write_to(&mut clean, image::ImageFormat::Png)
                .map_err(|_| invalid("The app could not encode the portrait."))?;
            if clean.get_ref().len() > self.media_config()?.limit(Image) {
                return Err(invalid("The portrait exceeds the byte limit."));
            }
            return Ok(Some(("image/png".into(), clean.into_inner())));
        }
        Ok(Some((mime, bytes)))
    }

    pub(super) async fn save_asset(&self, kind: MediaKind, bytes: Vec<u8>) -> Result<Asset> {
        let defaults = MediaConfig::default();
        let config = self.config.media.as_ref().unwrap_or(&defaults);
        if bytes.len() > config.limit(kind) {
            return Err(invalid("The file exceeds the media byte limit."));
        }
        let duration = config.duration();
        let home = self.home.clone();
        tokio::task::spawn_blocking(move || {
            let sha256 = digest(&bytes);
            let dir = home.join("media").join(&sha256[..2]);
            std::fs::create_dir_all(&dir)?;
            let mut file = tempfile::NamedTempFile::new_in(dir)?;
            file.write_all(&bytes)?;
            let mut asset = Asset {
                sha256,
                mime: String::new(),
                byte_len: bytes.len(),
                width: 0,
                height: 0,
                duration_ms: None,
                fps: None,
                has_audio: false,
            };
            match kind {
                Image => {
                    let (mime, image) = decode_image(&bytes)?;
                    (asset.mime, asset.width, asset.height) = (mime, image.width(), image.height());
                }
                Video => video_info(file.path(), &bytes, duration, &mut asset)?,
            }
            file.as_file().sync_all()?;
            file.persist(home.join(path(&asset))).map_err(|e| e.error)?;
            Ok(asset)
        })
        .await
        .map_err(|_| invalid("The media reader failed."))?
    }
}
fn decode_image(bytes: &[u8]) -> Result<(String, image::DynamicImage)> {
    let bad = || invalid("The file is not a supported image.");
    let format = image::guess_format(bytes).map_err(|_| bad())?;
    use image::ImageFormat::*;
    if !matches!(format, Png | Jpeg | WebP | Gif) {
        return Err(bad());
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(256 << 20);
    reader.limits(limits);
    let image = reader.decode().map_err(|_| bad())?;
    Ok((format.to_mime_type().into(), image))
}

fn video_info(path: &Path, bytes: &[u8], max: u32, asset: &mut Asset) -> Result<()> {
    let bad = || invalid("The video format or duration is invalid.");
    asset.mime = if bytes.get(4..8) == Some(b"ftyp") {
        "video/mp4"
    } else if bytes.starts_with(b"\x1a\x45\xdf\xa3") {
        "video/webm"
    } else {
        return Err(bad());
    }
    .into();
    let out = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            "mov,matroska,webm",
            "-show_entries",
            "format=duration:stream=codec_type,width,height,avg_frame_rate",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .map_err(|_| invalid("Install ffprobe to validate video files."))?;
    if !out.status.success() {
        return Err(bad());
    }
    let info: Value = serde_json::from_slice(&out.stdout)?;
    let streams = info["streams"].as_array().ok_or_else(bad)?;
    let video = streams
        .iter()
        .find(|s| s["codec_type"] == "video")
        .ok_or_else(bad)?;
    asset.has_audio = streams.iter().any(|s| s["codec_type"] == "audio");
    asset.width = serde_json::from_value(video["width"].clone())?;
    asset.height = serde_json::from_value(video["height"].clone())?;
    let seconds: f64 = info["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .ok_or_else(bad)?;
    if !(seconds > 0. && seconds <= max as f64) || asset.width == 0 || asset.height == 0 {
        return Err(bad());
    }
    asset.duration_ms = Some((seconds * 1000.).round() as u64);
    if let Some((a, b)) = video["avg_frame_rate"]
        .as_str()
        .and_then(|s| s.split_once('/'))
    {
        asset.fps = a
            .parse::<f64>()
            .ok()
            .zip(b.parse::<f64>().ok())
            .map(|(x, y)| x / y)
            .filter(|f| f.is_finite());
    }
    Ok(())
}
