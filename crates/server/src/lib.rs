//! The daemon owns the home. Both clients use the same loopback API.
mod operations;
pub mod protocol;
mod runs;
mod settings;

use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Path, Query, Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use protocol::{Command, Connection, DISCOVERY};
use rustytavern::{
    Error,
    config::{Application, CONFIG_FILE, Configuration, DATABASE_FILE},
    store::{SqliteStore, StoreBackend},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs::{self, File},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;

type Shared = Arc<Server>;
type Result<T> = std::result::Result<T, ApiError>;
struct ApiError(Error);
impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        Self(e)
    }
}
impl From<serde_json::Error> for ApiError {
    fn from(e: serde_json::Error) -> Self {
        Self(e.into())
    }
}
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut e = self.0;
        let status = match e.code.as_str() {
            "not_found" => StatusCode::NOT_FOUND,
            "session_conflict" | "configuration_conflict" | "invalid_idempotency_key" => {
                StatusCode::CONFLICT
            }
            "stale_settings" => StatusCode::PRECONDITION_FAILED,
            "forbidden" => StatusCode::FORBIDDEN,
            "busy" => StatusCode::TOO_MANY_REQUESTS,
            _ => StatusCode::UNPROCESSABLE_ENTITY,
        };
        if e.message.contains("toml") || e.message.contains("TOML") || e.message.contains('\n') {
            e.message = "The server could not read the settings. Check the configuration.".into();
        }
        let mut body = json!(e);
        if let Some(source) = std::error::Error::source(&e)
            .and_then(|cause| cause.downcast_ref::<Arc<dyn std::error::Error + Send + Sync>>())
            .and_then(|cause| cause.downcast_ref::<serde_json::Error>())
        {
            // A parser error can contain input values. Report only the category and location.
            let reason = match source.classify() {
                serde_json::error::Category::Eof => "The JSON ends before the value is complete.",
                serde_json::error::Category::Syntax => "The JSON syntax is invalid.",
                serde_json::error::Category::Data => "A field is missing or has the wrong type.",
                serde_json::error::Category::Io => "The server could not read the JSON.",
            };
            let problem = source.to_string();
            body["detail"] = if let Some(field) = problem
                .strip_prefix("missing field `")
                .and_then(|rest| rest.split_once('`'))
                .map(|(field, _)| field)
                .filter(|name| name.bytes().all(|c| c.is_ascii_lowercase() || c == b'_'))
            {
                json!(format!("The request requires the field {field}."))
            } else if source.line() > 0 {
                json!(format!(
                    "{reason} Check line {}, column {}.",
                    source.line(),
                    source.column()
                ))
            } else {
                json!(reason)
            };
        }
        (status, Json(body)).into_response()
    }
}
fn stale() -> Error {
    Error::new("stale_settings", "The settings changed. Reopen the form.")
}
fn invalid() -> Error {
    Error::new("invalid_input", "The request is invalid.")
}
fn forbidden() -> Error {
    Error::new("forbidden", "The operation requires local authorization.")
}
fn secret() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}
#[derive(Clone, Copy)]
struct Local(bool);
struct Server {
    home: PathBuf,
    dist: PathBuf,
    store: SqliteStore,
    connection: Connection,
    pair: Mutex<Option<(String, Instant)>>,
    tabs: Mutex<HashMap<String, Instant>>,
    shutdown: CancellationToken,
    writes: Mutex<()>,
    runs: runs::Runs,
    pending: Mutex<HashMap<String, (Instant, Value)>>,
}
impl Server {
    fn app(&self, store: &SqliteStore) -> rustytavern::Result<Application> {
        Ok(Application {
            home: self.home.clone(),
            config: Configuration::load(&self.home.join(CONFIG_FILE))
                .map_err(|_| Error::new("configuration", "The configuration file is invalid."))?,
            store: Arc::new(store.clone()),
        })
    }
    fn tag(&self, config: &Configuration) -> rustytavern::Result<String> {
        let mut data = self.connection.token.as_bytes().to_vec();
        data.extend(serde_json::to_vec(config)?);
        Ok(rustytavern::digest(&data))
    }
    fn save(&self, app: &Application, tag: &str) -> rustytavern::Result<()> {
        let _lock = self.writes.lock().unwrap();
        if self.tag(&self.app(&self.store)?.config)? != tag {
            return Err(stale());
        }
        app.save_config()
    }
    fn link(&self) -> rustytavern::Result<String> {
        if !self.dist.join("index.html").is_file() {
            return Err(Error::new(
                "missing_ui",
                "Build the browser client with npm --prefix web run build.",
            ));
        }
        let code = secret();
        *self.pair.lock().unwrap() = Some((code.clone(), Instant::now()));
        Ok(format!(
            "http://127.0.0.1:{}/#{}",
            self.connection.port, code
        ))
    }
    fn router(self: Shared) -> Router {
        Router::new()
            .route("/", get(index))
            .route("/assets/{file}", get(asset))
            .route("/api/v1/pair", post(pair))
            .route(
                "/api/v1/health",
                get(|| async { Json(json!({"version":1})) }),
            )
            .route(
                "/api/v1/openapi.json",
                get(|| async { Json(protocol::spec()) }),
            )
            .route("/api/v1/control/{action}", post(control))
            .route("/api/v1/commands", post(command))
            .route("/api/v1/settings", post(settings::update))
            .route("/api/v1/tools", post(settings::tools))
            .route("/api/v1/bootstrap", get(settings::bootstrap))
            .route("/api/v1/sessions/{id}", get(page))
            .route("/api/v1/portraits/{id}", get(portrait))
            .route("/api/v1/media/{id}", get(media))
            .route("/api/v1/media/{id}/events", get(runs::media_events))
            .route("/api/v1/generations/{id}", get(runs::status))
            .route("/api/v1/generations/{id}/events", get(runs::events))
            .route("/api/v1/generations/{id}/cancel", post(runs::cancel))
            .route("/api/v1/generations/{id}/approvals", post(runs::approve))
            .layer(DefaultBodyLimit::max(46 * 1024 * 1024))
            .layer(middleware::from_fn_with_state(self.clone(), guard))
            .with_state(self)
    }
}
async fn guard(State(s): State<Shared>, mut req: Request, next: Next) -> Response {
    let host = format!("127.0.0.1:{}", s.connection.port);
    let h = req.headers();
    let path = req.uri().path();
    if !h.get("host").is_some_and(|v| v == host.as_str())
        || h.get("origin")
            .is_some_and(|v| v != format!("http://{host}").as_str())
        || h.get("sec-fetch-site")
            .is_some_and(|v| v == "cross-site" || v == "same-site")
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    if path.starts_with("/api/") && path != "/api/v1/pair" {
        let token = h
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .unwrap_or_default();
        let local = token == s.connection.token;
        if !local
            && !s
                .tabs
                .lock()
                .unwrap()
                .get(token)
                .is_some_and(|t| t.elapsed() < Duration::from_hours(24))
        {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        req.extensions_mut().insert(Local(local));
    }
    let mut response = next.run(req).await;
    if response.status().is_client_error()
        && response
            .headers()
            .get(header::CONTENT_TYPE)
            .is_some_and(|h| h.as_bytes().starts_with(b"text/plain"))
    {
        let reason = match response.status() {
            StatusCode::PAYLOAD_TOO_LARGE => "The upload exceeds the size limit.",
            StatusCode::UNSUPPORTED_MEDIA_TYPE => "The server requires JSON.",
            StatusCode::BAD_REQUEST => "The server could not parse the request.",
            StatusCode::UNPROCESSABLE_ENTITY => "A field is missing or has the wrong type.",
            _ => "The server cannot process this request.",
        };
        response = (response.status(), Json(Error::new("invalid_input", reason))).into_response();
    }
    let h = response.headers_mut();
    h.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    h.insert("x-content-type-options", "nosniff".parse().unwrap());
    h.insert("referrer-policy", "no-referrer".parse().unwrap());
    h.insert("content-security-policy","default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' blob: data:; media-src 'self' blob:; object-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'".parse().unwrap());
    response
}
async fn index(State(s): State<Shared>) -> Response {
    file(s.dist.join("index.html"), "text/html; charset=utf-8").await
}
async fn asset(State(s): State<Shared>, Path(name): Path<String>) -> Response {
    if !name
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let mime = match name.rsplit('.').next() {
        Some("css") => "text/css",
        Some("js") => "text/javascript",
        Some("svg") => "image/svg+xml",
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    file(s.dist.join("assets").join(name), mime).await
}
async fn file(path: PathBuf, mime: &'static str) -> Response {
    match tokio::fs::read(path).await {
        Ok(data) => ([(header::CONTENT_TYPE, mime)], data).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}
async fn pair(State(s): State<Shared>, Json(value): Json<Value>) -> Result<Json<Value>> {
    let mut pair = s.pair.lock().unwrap();
    if !pair
        .as_ref()
        .is_some_and(|(k, t)| value["code"] == *k && t.elapsed() < Duration::from_secs(90))
    {
        return Err(forbidden().into());
    }
    *pair = None;
    let token = secret();
    let mut tabs = s.tabs.lock().unwrap();
    tabs.retain(|_, t| t.elapsed() < Duration::from_hours(24));
    if tabs.len() >= 64 {
        return Err(forbidden().into());
    }
    tabs.insert(token.clone(), Instant::now());
    Ok(Json(json!({"token":token})))
}
async fn control(
    State(s): State<Shared>,
    Extension(Local(local)): Extension<Local>,
    Path(action): Path<String>,
    Json(data): Json<Value>,
) -> Result<Json<Value>> {
    if !local {
        return Err(forbidden().into());
    }
    Ok(Json(match action.as_str() {
        "stop" => {
            s.shutdown.cancel();
            json!({"stopped":true})
        }
        "web" => json!({"url":s.link()?}),
        "review" | "authorize" => settings::review(s, &action, &data).await?,
        "view" => {
            let app = s.app(&s.store)?;
            json!({"config":app.config.redacted()?,"tag":s.tag(&app.config)?})
        }
        "preferences" => {
            let app = s.app(&s.store)?;
            let ns = "rustytavern.terminal";
            let key = "preferences";
            if let Some(value) = data.get("preferences") {
                app.store.state_write(ns, key, value)?;
            }
            app.store.state_read(ns, key)?.unwrap_or_default()
        }
        "card" => serde_json::to_value(s.store.card(data["id"].as_str().ok_or_else(invalid)?)?)?,
        _ => return Err(invalid().into()),
    }))
}
#[derive(Deserialize)]
struct Page {
    before: Option<String>,
    version: Option<i64>,
}
async fn media(State(s): State<Shared>, Path(id): Path<String>) -> Result<Response> {
    tokio::task::spawn_blocking(move || {
        let job = s.store.media_job(&id)?;
        let bytes = s.app(&s.store)?.media_bytes(&job)?;
        let asset = job.asset.ok_or_else(invalid)?;
        Ok(([(header::CONTENT_TYPE, asset.mime)], bytes).into_response())
    })
    .await
    .map_err(|_| invalid())?
}
async fn portrait(State(s): State<Shared>, Path(id): Path<String>) -> Result<Response> {
    tokio::task::spawn_blocking(move || {
        let card = s.store.card(&id)?;
        let Some(bytes) = card.portrait() else {
            return Ok(StatusCode::NOT_FOUND.into_response());
        };
        let mime = if bytes.starts_with(b"\x89PNG") {
            "image/png"
        } else if bytes.starts_with(b"\xff\xd8") {
            "image/jpeg"
        } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
            "image/webp"
        } else {
            return Ok(StatusCode::NOT_FOUND.into_response());
        };
        Ok(([(header::CONTENT_TYPE, mime)], bytes.into_owned()).into_response())
    })
    .await
    .map_err(|_| invalid())?
}
async fn page(
    State(s): State<Shared>,
    Path(id): Path<String>,
    Query(q): Query<Page>,
) -> Result<Json<Value>> {
    tokio::task::spawn_blocking(move || {
        s.store.recover(&id, rustytavern::store::now_ms())?;
        Ok(Json(s.store.page(&id, q.before.as_deref(), q.version)?))
    })
    .await
    .map_err(|_| invalid())?
}
async fn command(
    State(s): State<Shared>,
    Extension(Local(local)): Extension<Local>,
    Json(body): Json<Value>,
) -> Result<Json<Value>> {
    let req = serde_json::from_value(body)?;
    settings::check(&req, local)?;
    let token = s.shutdown.child_token();
    let guard = token.clone().drop_guard();
    let result = tokio::spawn(async move {
        let generation = matches!(
            &req.command,
            Command::Chat { .. }
                | Command::Session {
                    command: protocol::SessionCommand::Continue { .. }
                        | protocol::SessionCommand::Impersonate { .. }
                        | protocol::SessionCommand::Regenerate { .. }
                        | protocol::SessionCommand::Retry { .. }
                }
        );
        let _permit = s.runs.admit()?;
        if let Command::Chat {
            session,
            idempotency_key: Some(key),
            input,
            ..
        } = &req.command
            && let Some(g) = s.store.submission(session, key)?
        {
            if g.snapshot["submitted_text"].as_str() != input.message.as_deref() {
                return Err(Error::new(
                    "invalid_idempotency_key",
                    "The submission key identifies another message.",
                ));
            }
            return Ok(json!({"generation_id":g.id}));
        }
        let writer = generation.then(|| s.runs.reserve()).transpose()?;
        let output = operations::execute(&s, req, local, token).await?;
        if let Some(handle) = output.handle {
            let id = handle.generation_id.clone();
            if handle.created {
                s.runs.start(s.clone(), handle, writer.ok_or_else(invalid)?);
            }
            Ok(json!({"generation_id":id}))
        } else {
            Ok(output.value)
        }
    })
    .await
    .map_err(|_| invalid())??;
    guard.disarm();
    Ok(Json(result))
}
pub fn open_browser(url: &str) -> rustytavern::Result<()> {
    #[cfg(target_os = "macos")]
    let binary = "open";
    #[cfg(target_os = "windows")]
    let binary = "explorer";
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let binary = "xdg-open";
    std::process::Command::new(binary).arg(url).spawn()?;
    Ok(())
}
pub async fn serve(home: PathBuf, port: u16, dist: PathBuf, open: bool) -> rustytavern::Result<()> {
    use std::io::Write;
    fs::create_dir_all(&home)?;
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(home.join(".daemon.lock"))?;
    lock.try_lock()
        .map_err(|_| Error::new("busy", "A daemon already owns this home."))?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    let port = listener.local_addr()?.port();
    let state = Arc::new(Server {
        store: SqliteStore::open(home.join(DATABASE_FILE))?,
        home: home.clone(),
        dist,
        connection: Connection {
            port,
            token: secret(),
        },
        pair: Mutex::default(),
        tabs: Mutex::default(),
        shutdown: CancellationToken::new(),
        writes: Mutex::default(),
        runs: runs::Runs::default(),
        pending: Mutex::default(),
    });
    let path = home.join(DISCOVERY);
    let temp = home.join(secret());
    let mut opts = File::options();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.write(true)
        .create_new(true)
        .open(&temp)?
        .write_all(&serde_json::to_vec(&state.connection)?)?;
    fs::rename(temp, &path)?;
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        let stop = state.shutdown.clone();
        tokio::spawn(async move {
            term.recv().await;
            stop.cancel();
        });
    }
    let shutdown = state.shutdown.clone();
    let worker = tokio::spawn(runs::media_worker(state.clone()));
    let app = state.clone().router();
    let task = tokio::spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(shutdown.cancelled_owned())
            .await
    });
    eprintln!("RustyTavern listens on 127.0.0.1:{port}.");
    if open && let Err(err) = state.link().and_then(|url| open_browser(&url)) {
        eprintln!("{}", err.message)
    }
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => break,
            _ = state.shutdown.cancelled() => break,
            _ = tokio::time::sleep(Duration::from_secs(1)) => {
                if !path.exists() || task.is_finished() { break }
            }
        }
    }
    state.shutdown.cancel();
    let _ = fs::remove_file(path);
    task.await.map_err(|_| invalid())??;
    state.runs.wait().await;
    worker.await.map_err(|_| invalid())??;
    Ok(())
}
