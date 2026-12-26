use crate::*;
use rustytavern::{runtime::RuntimeEvent, session::Generation};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    connection: Connection,
}
fn lost() -> Error {
    Error::new(
        "server",
        "The CLI lost the daemon connection. Check the selected home.",
    )
}
impl Client {
    pub async fn connect(home: &Path) -> Result<Self> {
        Self::find(home, true).await?.ok_or_else(lost)
    }
    pub async fn find(home: &Path, launch: bool) -> Result<Option<Self>> {
        let http = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(1))
            .build()
            .map_err(|_| lost())?;
        let mut started = false;
        for _ in 0..200 {
            if let Ok(data) = std::fs::read(home.join(DISCOVERY))
                && let Ok(connection) = serde_json::from_slice::<Connection>(&data)
            {
                let client = Self {
                    http: http.clone(),
                    connection,
                };
                if client
                    .request("health")
                    .timeout(Duration::from_secs(1))
                    .send()
                    .await
                    .is_ok_and(|r| r.status().is_success())
                {
                    return Ok(Some(client));
                }
            }
            if !launch {
                return Ok(None);
            }
            if !started {
                let mut exe = std::env::current_exe()?;
                exe.pop();
                if exe.ends_with("deps") {
                    exe.pop();
                }
                let mut proc = std::process::Command::new(
                    exe.join(format!("rustytavernd{}", std::env::consts::EXE_SUFFIX)),
                );
                #[cfg(unix)]
                {
                    use std::os::unix::process::CommandExt;
                    proc.process_group(0);
                }
                let mut child = proc.arg("--home").arg(home)
                    .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
                    .spawn().map_err(Error::context("server",
                        "Install rustytavernd beside rustytavern-cli. Build both binaries with cargo build --locked -p rustytavern-cli."
                    ))?;
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                started = true;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        Err(lost())
    }
    fn request(&self, path: &str) -> reqwest::RequestBuilder {
        self.http
            .get(format!(
                "http://127.0.0.1:{}/api/v1/{path}",
                self.connection.port
            ))
            .bearer_auth(&self.connection.token)
    }
    pub async fn post(&self, path: &str, data: &impl serde::Serialize) -> Result<Value> {
        let resp = self
            .http
            .post(format!(
                "http://127.0.0.1:{}/api/v1/{path}",
                self.connection.port
            ))
            .bearer_auth(&self.connection.token)
            .json(data)
            .send()
            .await
            .map_err(|_| lost())?;
        if !resp.status().is_success() {
            return Err(resp.json().await.unwrap_or_else(|_| lost()));
        }
        resp.json().await.map_err(|_| lost())
    }
    pub async fn stream(&self, id: String) -> Result<Handle> {
        let mut stream = self
            .request(&format!("generations/{id}/events"))
            .send()
            .await
            .map_err(|_| lost())?
            .error_for_status()
            .map_err(|_| lost())?;
        let (tx, events) = mpsc::channel(128);
        let cancel = CancellationToken::new();
        let flag = cancel.clone();
        let approver = Approver(self.clone(), id.clone());
        let client = self.clone();
        let task = tokio::spawn(async move {
            let mut buffer = Vec::new();
            let mut stopping = false;
            let mut gap = false;
            'outer: loop {
                let chunk = tokio::select! {
                    _ = flag.cancelled(), if !stopping => {
                        stopping = true;
                        client.post(&format!("generations/{id}/cancel"), &json!({})).await?;
                        continue;
                    }
                    chunk = stream.chunk() => chunk.map_err(|_| lost())?,
                };
                let Some(chunk) = chunk else { break };
                buffer.extend_from_slice(&chunk);
                while let Some(end) = buffer.iter().position(|b| *b == b'\n') {
                    let line: Vec<_> = buffer.drain(..=end).collect();
                    let Some(data) = line.strip_prefix(b"data:") else {
                        continue;
                    };
                    let v: Value = serde_json::from_slice(data)?;
                    if v["type"] == "settled" {
                        break 'outer;
                    }
                    if v["type"] == "gap" {
                        gap = true;
                        continue;
                    }
                    let mut event: RuntimeEvent = serde_json::from_value(v)?;
                    if event.r#type == "draft_reset" {
                        gap = false
                    }
                    if gap && event.r#type == "text_delta" {
                        continue;
                    }
                    if gap {
                        event.missed_events.get_or_insert(1);
                    }
                    if !stopping && tx.send(event).await.is_err() {
                        flag.cancel()
                    }
                }
            }
            drop(tx);
            loop {
                let g: Generation = client
                    .request(&format!("generations/{id}"))
                    .send()
                    .await
                    .map_err(|_| lost())?
                    .json()
                    .await
                    .map_err(|_| lost())?;
                if g.status.terminal() {
                    return Ok(g);
                }
                tokio::time::sleep(Duration::from_millis(80)).await;
            }
        });
        Ok(Handle {
            events,
            approver,
            cancel,
            task,
        })
    }
}

#[derive(Clone)]
pub struct Approver(Client, String);
impl Approver {
    pub fn approve(&self, id: &str, allow: bool) {
        let Self(client, generation) = self.clone();
        let input = json!({"call_id":id,"allow":allow});
        tokio::spawn(async move {
            if client
                .post(&format!("generations/{generation}/approvals"), &input)
                .await
                .is_err_and(|e| e.code != "session_conflict")
            {
                let _ = client
                    .post(&format!("generations/{generation}/cancel"), &json!({}))
                    .await;
            }
        });
    }
}
pub struct Handle {
    pub events: mpsc::Receiver<RuntimeEvent>,
    pub approver: Approver,
    cancel: CancellationToken,
    task: tokio::task::JoinHandle<Result<Generation>>,
}
impl Handle {
    pub fn cancel(&self) {
        self.cancel.cancel()
    }
    pub async fn wait(mut self) -> Result<Generation> {
        self.events.close();
        self.task.await.map_err(|_| lost())?
    }
}

use rustytavern::{
    card::Card,
    config::Configuration,
    session::{Message, Persona, Session},
};
use serde::de::DeserializeOwned;

/// The terminal uses short requests for synchronous menus.
fn sync<T: Send>(f: impl Future<Output = Result<T>> + Send) -> Result<T> {
    if let Ok(rt) = tokio::runtime::Handle::try_current()
        && rt.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread
    {
        return tokio::task::block_in_place(|| rt.block_on(f));
    }
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()?
                    .block_on(f)
            })
            .join()
            .map_err(|_| lost())?
    })
}
pub struct View {
    client: Client,
    pub config: Configuration,
    tag: String,
}
impl View {
    pub fn open(home: impl AsRef<Path>) -> Result<Self> {
        let home = home.as_ref();
        sync(async {
            let client = Client::connect(home).await?;
            let data = client.post("control/view", &json!({})).await?;
            Ok(Self {
                client,
                config: serde_json::from_value(data["config"].clone())?,
                tag: data["tag"].as_str().ok_or_else(lost)?.into(),
            })
        })
    }
    pub fn post(&self, path: &str, data: Value) -> Result<Value> {
        sync(self.client.post(path, &data))
    }
    pub fn save(&self, mut data: Value) -> Result<()> {
        data["tag"] = json!(self.tag);
        self.post("settings", data)?;
        Ok(())
    }
    fn command<T: DeserializeOwned>(&self, command: Value) -> Result<T> {
        Ok(serde_json::from_value(
            self.post("commands", json!({"command":command}))?,
        )?)
    }
    pub fn list(&self, kind: &str) -> Result<Vec<Value>> {
        self.command(json!({"op":kind,"command":{"op":"list"}}))
    }
    pub fn card(&self, id: &str) -> Result<Card> {
        Ok(serde_json::from_value(
            self.post("control/card", json!({"id":id}))?,
        )?)
    }
    pub fn persona(&self, id: &str) -> Result<Persona> {
        self.command(json!({"op":"persona","command":{"op":"show","persona":id}}))
    }
    pub fn chat(&self, id: &str) -> Result<Value> {
        self.command(json!({"op":"session","command":{"op":"show","session":id}}))
    }
    pub fn session(&self, id: &str) -> Result<Session> {
        Ok(serde_json::from_value(self.chat(id)?["session"].take())?)
    }
    pub fn messages(&self, id: &str) -> Result<Vec<Message>> {
        Ok(serde_json::from_value(self.chat(id)?["messages"].take())?)
    }
    pub fn history(&self, id: &str) -> Result<Vec<Message>> {
        Ok(serde_json::from_value(self.chat(id)?["history"].take())?)
    }
    pub fn memory(&self, id: &str) -> Result<Value> {
        self.command(json!({"op":"memory","command":{"op":"show","session":id}}))
    }
}
