use super::*;

impl Provider {
    pub(super) async fn comfy_submit(
        &self,
        app: &Application,
        p: &Profile,
        j: &MediaJob,
        source: Option<(String, Vec<u8>)>,
    ) -> Result<String> {
        let mut graph: Value = serde_json::from_slice(&app.workflow(p)?.ok_or_else(unsupported)?)?;
        let input = source
            .as_ref()
            .map(|(mime, _)| format!("{}.{}", j.id, &mime[6..]));
        let values = json!({"prompt":j.prompt,"negative_prompt":j.negative_prompt,"seed":j.seed,
            "width":p.width,"height":p.height,"steps":p.steps,"cfg":p.cfg,"frames":p.frames,"fps":p.fps,"input_image":input});
        let mut used = Vec::new();
        for node in graph.as_object_mut().ok_or_else(unsupported)?.values_mut() {
            for value in node["inputs"]
                .as_object_mut()
                .ok_or_else(unsupported)?
                .values_mut()
            {
                if let Some(name) = value
                    .as_str()
                    .and_then(|v| v.strip_prefix("{{")?.strip_suffix("}}"))
                {
                    if values[name].is_null() {
                        return Err(unsupported());
                    }
                    used.push(name.to_owned());
                    *value = values[name].clone();
                }
            }
        }
        if !used.iter().any(|s| s == "prompt")
            || (source.is_some() && !used.iter().any(|s| s == "input_image"))
        {
            return Err(unsupported());
        }
        if let (Some(source), Some(name)) = (source, input) {
            let form = Form::new().part("image", part(source, &name)?);
            let reply = json_response(self.post("upload/image").multipart(form)).await?;
            if reply["name"] != name {
                return Err(bad());
            }
        }
        let reply = json_response(self.post("prompt").json(&json!({"prompt":graph}))).await?;
        Ok(field(&reply, "prompt_id")?.into())
    }

    pub(super) async fn comfy_result(
        &self,
        app: &Application,
        p: &Profile,
        item: &Value,
        limit: usize,
    ) -> Result<Vec<u8>> {
        let node = &app.media_config()?.workflows[p.workflow.as_ref().ok_or_else(unsupported)?]
            .output_node;
        let outputs = item["outputs"].as_object().ok_or_else(bad)?;
        let keys: &[&str] = if p.modality == Image {
            &["images"]
        } else {
            &["videos", "gifs", "images"]
        };
        let files = outputs
            .iter()
            .filter(|(id, _)| node.as_ref().is_none_or(|n| n == *id));
        let file = files
            .flat_map(|(_, out)| keys.iter().map(move |key| &out[key][0]))
            .find(|f| f["type"] == "output")
            .ok_or_else(bad)?;
        let name = field(file, "filename")?;
        let sub = file["subfolder"].as_str().unwrap_or("");
        rustytavern_core::safe_relative(name)?;
        if !sub.is_empty() {
            rustytavern_core::safe_relative(sub)?;
        }
        let mut url = Url::parse(&format!("{}/view", self.base)).map_err(|_| bad())?;
        url.query_pairs_mut()
            .append_pair("type", "output")
            .append_pair("filename", name)
            .append_pair("subfolder", sub);
        read(self.auth(self.http.get(url)), limit).await
    }
}
