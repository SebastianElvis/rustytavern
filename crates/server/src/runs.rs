use super::*;
use axum::response::sse::{Event, KeepAlive, Sse};
use rustytavern::runtime::{GenerationHandle, RuntimeEvent, policy::Approver};
use std::{collections::VecDeque, convert::Infallible};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, SemaphorePermit, broadcast};

#[derive(Clone)]
struct Run {
    cancel: CancellationToken,
    approver: Approver,
    events: broadcast::Sender<RuntimeEvent>,
    replay: Arc<Mutex<VecDeque<RuntimeEvent>>>,
    ended: CancellationToken,
}
pub(super) struct Runs {
    active: Mutex<HashMap<String, Run>>,
    capacity: Semaphore,
    writers: Arc<Semaphore>,
}
impl Default for Runs {
    fn default() -> Self {
        Self {
            active: Mutex::default(),
            capacity: Semaphore::new(24),
            writers: Arc::new(Semaphore::new(16)),
        }
    }
}
impl Runs {
    pub fn admit(&self) -> rustytavern::Result<SemaphorePermit<'_>> {
        self.capacity
            .try_acquire()
            .map_err(|_| Error::new("busy", "The daemon is busy."))
    }
    pub fn reserve(&self) -> rustytavern::Result<OwnedSemaphorePermit> {
        self.writers
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::new("busy", "Too many replies are active."))
    }
    fn get(&self, id: &str) -> Option<Run> {
        self.active.lock().unwrap().get(id).cloned()
    }
    pub async fn wait(&self) {
        let list: Vec<_> = self.active.lock().unwrap().values().cloned().collect();
        for run in list {
            run.ended.cancelled().await
        }
    }
    pub fn start(&self, s: Shared, mut handle: GenerationHandle, writer: OwnedSemaphorePermit) {
        let id = handle.generation_id.clone();
        let run = Run {
            cancel: handle.cancellation_token(),
            approver: handle.approver.clone(),
            events: broadcast::channel(256).0,
            replay: Default::default(),
            ended: CancellationToken::new(),
        };
        {
            let mut active = self.active.lock().unwrap();
            if active.contains_key(&id) {
                return;
            }
            if active.len() >= 64 {
                active.retain(|_, v| !v.ended.is_cancelled())
            }
            active.insert(id.clone(), run.clone());
        }
        tokio::spawn(async move {
            let mut idle = Instant::now();
            let mut pending = None;
            let mut tick = tokio::time::interval(Duration::from_secs(1));
            loop {
                tokio::select! {
                    event = handle.events.recv() => {
                        let Some(event) = event else { break };
                        let mut replay = run.replay.lock().unwrap();
                        if replay.len() == 512 { replay.pop_front(); }
                        replay.push_back(event.clone());
                        let _ = run.events.send(event);
                    }
                    _ = tick.tick() => {
                        if run.events.receiver_count() > 0 { idle = Instant::now() }
                        if run.approver.pending().is_empty() {
                            pending = None
                        } else {
                            pending.get_or_insert_with(Instant::now);
                        }
                        if idle.elapsed() > Duration::from_secs(60)
                            || pending.is_some_and(|p| p.elapsed() > Duration::from_secs(300)) {
                            handle.cancel()
                        }
                    }
                    _ = s.shutdown.cancelled(), if !run.cancel.is_cancelled() => handle.cancel()
                }
            }
            if let Ok(g) = handle.wait().await
                && g.status == rustytavern::session::GenerationStatus::Completed
                && g.mode != rustytavern::session::GenerationMode::Impersonate
                && let Ok(app) = s.app(&s.store)
                && let Ok(config) = app.configuration_for(Some(&g.session_id))
                && config.media.is_some_and(|m| m.auto_illustrate)
            {
                use rustytavern::media::{MediaInput, MediaKind};
                if let Ok(history) = s.store.history(&g.session_id)
                    && let Some(reply) = history
                        .last()
                        .filter(|m| m.generation_id.as_ref() == Some(&g.id))
                    && let Ok(jobs) = s.store.media_jobs(Some(&g.session_id))
                    && !jobs
                        .iter()
                        .any(|j| j.message_id == g.user_node && j.origin == "tool")
                    && let Ok(mut job) = app.prepare_media(
                        &g.session_id,
                        MediaKind::Image,
                        MediaInput {
                            message: Some(reply.id.clone()),
                            ..Default::default()
                        },
                    )
                {
                    job.origin = "automatic".into();
                    let _ = s.store.save_media(&job, None);
                }
            }
            drop(writer);
            run.ended.cancel();
            tokio::time::sleep(Duration::from_secs(30)).await;
            s.runs.active.lock().unwrap().remove(&id);
        });
    }
}
pub async fn events(State(s): State<Shared>, Path(id): Path<String>) -> Result<Response> {
    let run = s.runs.get(&id);
    if run.is_none() {
        s.store.generation(&id)?;
    }
    let output = async_stream::stream! {
        if let Some(run) = run {
            // The lock prevents a gap between the replay and the subscription.
            let (replay, mut rx) = {
                let r = run.replay.lock().unwrap();
                (r.clone(), run.events.subscribe())
            };
            if replay.len() == 512 {
                yield Ok::<_, Infallible>(Event::default().data(r#"{"type":"gap"}"#));
            }
            for event in replay { yield Ok(Event::default().json_data(event).unwrap()); }
            loop {
                tokio::select! {
                    biased;
                    next = rx.recv() => match next {
                        Ok(event) => yield Ok(Event::default().json_data(event).unwrap()),
                        Err(broadcast::error::RecvError::Lagged(_)) => {
                            yield Ok(Event::default().data(r#"{"type":"gap"}"#));
                        }
                        Err(_) => break,
                    },
                    _ = run.ended.cancelled() => break
                }
            }
        }
        yield Ok(Event::default().data(r#"{"type":"settled"}"#));
    };
    Ok(Sse::new(output)
        .keep_alive(KeepAlive::default())
        .into_response())
}
pub async fn status(State(s): State<Shared>, Path(id): Path<String>) -> Result<Json<Value>> {
    let mut g = s.store.generation(&id)?;
    if !g.status.terminal() && s.runs.get(&id).is_none() {
        s.store
            .recover(&g.session_id, rustytavern::store::now_ms())?;
        g = s.store.generation(&id)?;
    }
    g.snapshot = Value::Null;
    g.enrichment = None;
    g.request = None;
    let mut data = serde_json::to_value(&g)?;
    if !g.status.terminal()
        && let Some(run) = s.runs.get(&id)
    {
        data["pending"] = json!(run.approver.pending());
    }
    Ok(Json(data))
}
pub async fn cancel(State(s): State<Shared>, Path(id): Path<String>) -> Result<Json<Value>> {
    if let Some(run) = s.runs.get(&id) {
        run.cancel.cancel()
    } else {
        s.store.generation(&id)?;
    }
    Ok(Json(json!({})))
}
#[derive(Deserialize)]
pub struct Decision {
    call_id: String,
    allow: bool,
}
pub async fn approve(
    State(s): State<Shared>,
    Path(id): Path<String>,
    Json(d): Json<Decision>,
) -> Result<Json<Value>> {
    if s.runs
        .get(&id)
        .is_some_and(|r| !r.ended.is_cancelled() && r.approver.approve(&d.call_id, d.allow))
    {
        Ok(Json(json!({})))
    } else {
        Err(Error::new("session_conflict", "The decision expired.").into())
    }
}

pub(super) async fn media_worker(s: Shared) -> rustytavern::Result<()> {
    let mut workers = tokio::task::JoinSet::new();
    let mut active = std::collections::HashSet::new();
    loop {
        tokio::select! {
            _=s.shutdown.cancelled()=>break,
            Some(result)=workers.join_next()=>{if let Ok(id)=result{active.remove(&id);}},
            _=tokio::time::sleep(Duration::from_millis(500))=>{
                for job in s.store.media_jobs(None)? {
                    if workers.len()>=4 {break}
                    if active.contains(&job.id){continue}
                    let Ok(app)=s.app(&s.store) else {continue};
                    active.insert(job.id.clone());
                    let stop=s.shutdown.clone();
                    workers.spawn(async move {
                        let id=job.id.clone();
                        let _=app.run_media(job,stop).await;
                        id
                    });
                }
            }
        }
    }
    while workers.join_next().await.is_some() {}
    Ok(())
}

pub async fn media_events(State(s): State<Shared>, Path(id): Path<String>) -> Result<Response> {
    let mut job = s.store.media_job(&id)?;
    let output = async_stream::stream! {
        loop{
            yield Ok::<_,Infallible>(Event::default().json_data(&job).unwrap());
            if !job.active(){break}
            tokio::select!{
                _=s.shutdown.cancelled()=>break,
                _=tokio::time::sleep(Duration::from_secs(1))=>{}
            }
            let Ok(next)=s.store.media_job(&id) else{break};
            job=next;
        }
    };
    Ok(Sse::new(output)
        .keep_alive(KeepAlive::default())
        .into_response())
}
