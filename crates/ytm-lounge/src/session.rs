//! The Lounge bind session: establishes SID/gsessionid, long-polls the event
//! stream, and issues playback commands.

use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::Arc;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::sync::{broadcast, Mutex as AsyncMutex};

use crate::command::{self, Command};
use crate::error::LoungeError;
use crate::event::LoungeEvent;
use crate::stream::{self, ChunkDecoder, RawEvent};
use crate::token::{get_lounge_token_with, ORIGIN};

/// Bind endpoint that carries the whole Lounge session.
pub const BIND_URL: &str = "https://www.youtube.com/api/lounge/bc/bind";

const APP: &str = "youtube-desktop";
const VER: &str = "8";
const CVER: &str = "1";
const DEVICE: &str = "REMOTE_CONTROL";
const LOUNGE_ID_HEADER: &str = "X-YouTube-LoungeId-Token";
/// Name shown on the receiver at connection time.
const DEFAULT_NAME: &str = "YT Music Desktop";
/// Max consecutive poll failures before giving up.
const MAX_POLL_RETRIES: u32 = 5;

/// What to do after a bind/poll HTTP response, based on its status code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PollAction {
    /// 2xx: consume the stream normally.
    Continue,
    /// Session/SID stale (400/404/410): re-bind and retry.
    Rebind,
    /// Unrecoverable status: give up.
    Fatal,
}

/// Classifies a bind HTTP status into a [`PollAction`].
pub fn classify_status(status: u16) -> PollAction {
    match status {
        200..=299 => PollAction::Continue,
        400 | 404 | 410 => PollAction::Rebind,
        _ => PollAction::Fatal,
    }
}

/// The mutable session identifiers negotiated at bind time.
#[derive(Debug, Clone, Default)]
struct SessionIds {
    sid: String,
    gsession: String,
}

struct Inner {
    client: reqwest::Client,
    screen_id: String,
    lounge_token: Mutex<String>,
    remote_id: String,
    name: String,
    ids: Mutex<SessionIds>,
    rebind_lock: AsyncMutex<()>,
    rid: AtomicU64,
    aid: AtomicI64,
    ofs: AtomicU64,
}

impl Inner {
    fn next_rid(&self) -> u64 {
        self.rid.fetch_add(1, Ordering::SeqCst)
    }

    fn next_ofs(&self) -> u64 {
        self.ofs.fetch_add(1, Ordering::SeqCst)
    }

    fn ids(&self) -> SessionIds {
        lock_recover(&self.ids).clone()
    }

    fn token(&self) -> String {
        lock_recover(&self.lounge_token).clone()
    }
}

fn lock_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|err| err.into_inner())
}

/// A live Lounge session with a paired screen.
///
/// Drop aborts the background long-poll task.
pub struct LoungeSession {
    inner: Arc<Inner>,
    events_tx: broadcast::Sender<LoungeEvent>,
    poll_task: tokio::task::JoinHandle<()>,
}

impl LoungeSession {
    /// Connects to a screen using its `screen_id` and a `lounge_token` (from
    /// [`crate::get_lounge_token`]). Performs the initial bind and starts the
    /// long-poll event loop.
    pub async fn connect(
        screen_id: impl Into<String>,
        lounge_token: impl Into<String>,
    ) -> Result<LoungeSession, LoungeError> {
        let inner = Arc::new(Inner {
            client: reqwest::Client::builder()
                .cookie_store(true)
                .build()
                .map_err(LoungeError::Http)?,
            screen_id: screen_id.into(),
            lounge_token: Mutex::new(lounge_token.into()),
            remote_id: random_id(),
            name: DEFAULT_NAME.to_string(),
            ids: Mutex::new(SessionIds::default()),
            rebind_lock: AsyncMutex::new(()),
            rid: AtomicU64::new(1),
            aid: AtomicI64::new(-1),
            ofs: AtomicU64::new(0),
        });

        let (events_tx, _) = broadcast::channel(256);

        // Initial bind establishes SID + gsessionid and yields the first batch of
        // events.
        let initial = bind(&inner).await?;
        for raw in &initial {
            if let Some(ev) = LoungeEvent::from_raw(raw) {
                let _ = events_tx.send(ev);
            }
        }

        let poll_task = tokio::spawn(poll_loop(Arc::clone(&inner), events_tx.clone()));

        Ok(LoungeSession {
            inner,
            events_tx,
            poll_task,
        })
    }

    /// Subscribes to the typed event stream. Each call returns an independent
    /// receiver; late subscribers miss events emitted before they subscribed.
    pub fn subscribe(&self) -> broadcast::Receiver<LoungeEvent> {
        self.events_tx.subscribe()
    }

    /// Starts a fresh queue: play `video_id` now and enqueue `video_ids` (pass an
    /// empty slice to queue just `video_id`).
    pub async fn set_playlist(
        &self,
        video_id: &str,
        video_ids: &[String],
        index: i32,
        current_time: f64,
    ) -> Result<(), LoungeError> {
        self.send(command::set_playlist(
            video_id,
            video_ids,
            index,
            current_time,
            None,
        ))
        .await
    }

    /// Appends a video to the queue.
    pub async fn add_video(&self, video_id: &str) -> Result<(), LoungeError> {
        self.send(command::add_video(video_id)).await
    }

    /// Resumes playback.
    pub async fn play(&self) -> Result<(), LoungeError> {
        self.send(command::play()).await
    }

    /// Pauses playback.
    pub async fn pause(&self) -> Result<(), LoungeError> {
        self.send(command::pause()).await
    }

    /// Skips to the next video.
    pub async fn next(&self) -> Result<(), LoungeError> {
        self.send(command::next()).await
    }

    /// Returns to the previous video.
    pub async fn previous(&self) -> Result<(), LoungeError> {
        self.send(command::previous()).await
    }

    /// Seeks to `seconds` within the current video.
    pub async fn seek_to(&self, seconds: f64) -> Result<(), LoungeError> {
        self.send(command::seek_to(seconds)).await
    }

    /// Sets the player volume, `0..=100`.
    pub async fn set_volume(&self, volume: u8) -> Result<(), LoungeError> {
        self.send(command::set_volume(volume)).await
    }

    /// Stops the background poll task and drops the session.
    pub fn disconnect(self) {
        self.poll_task.abort();
    }

    /// Sends a command, re-binding and retrying once on a stale-session status.
    async fn send(&self, cmd: Command) -> Result<(), LoungeError> {
        match send_command(&self.inner, &cmd).await {
            Ok(()) => Ok(()),
            Err(LoungeError::Status(s)) if classify_status(s) == PollAction::Rebind => {
                bind(&self.inner).await?;
                send_command(&self.inner, &cmd).await
            }
            Err(e) => Err(e),
        }
    }

    /// Re-fetches the lounge token (e.g. after expiration) and re-binds.
    pub async fn refresh_token(&self) -> Result<(), LoungeError> {
        let token = get_lounge_token_with(&self.inner.client, &self.inner.screen_id).await?;
        *lock_recover(&self.inner.lounge_token) = token.token;
        bind(&self.inner).await?;
        Ok(())
    }
}

impl Drop for LoungeSession {
    fn drop(&mut self) {
        self.poll_task.abort();
    }
}

/// Performs a bind request, updating SID/gsessionid and AID, returning the
/// events contained in the response.
async fn bind(inner: &Inner) -> Result<Vec<RawEvent>, LoungeError> {
    let _guard = inner.rebind_lock.lock().await;
    let rid = inner.next_rid();
    let token = inner.token();
    let query = bind_query(rid, &inner.remote_id, &inner.name, &token);

    let resp = inner
        .client
        .post(BIND_URL)
        .query(&query)
        .header("Origin", ORIGIN)
        .header(LOUNGE_ID_HEADER, &token)
        // The initial bind must carry `count=0` (as casttube/plaincast do). An
        // empty body makes Google's Lounge server reject the request with HTTP
        // 411 (Length Required).
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body("count=0")
        .send()
        .await?;

    let status = resp.status().as_u16();
    let body = resp.text().await?;
    if classify_status(status) != PollAction::Continue {
        return Err(LoungeError::Status(status));
    }

    let mut decoder = ChunkDecoder::new();
    decoder.push(body.as_bytes());
    let mut events = Vec::new();
    while let Some(chunk) = decoder.next_chunk()? {
        events.extend(stream::parse_chunk(&chunk)?);
    }

    let (sid, gsession) = extract_session_ids(&events).ok_or(LoungeError::NoSessionIds)?;
    *lock_recover(&inner.ids) = SessionIds { sid, gsession };
    inner
        .aid
        .store(stream::max_aid(&events, -1), Ordering::SeqCst);
    inner.ofs.store(0, Ordering::SeqCst);

    Ok(events)
}

/// The long-poll loop: repeatedly opens a streaming GET, decodes chunks into
/// events and broadcasts them. Re-binds on stale-session statuses.
async fn poll_loop(inner: Arc<Inner>, events_tx: broadcast::Sender<LoungeEvent>) {
    let mut retries = 0u32;

    'poll: loop {
        let ids = inner.ids();
        let token = inner.token();
        let aid = inner.aid.load(Ordering::SeqCst);
        let query = poll_query(&inner.remote_id, &token, &ids.sid, &ids.gsession, aid);

        let resp = match inner
            .client
            .get(BIND_URL)
            .query(&query)
            .header("Origin", ORIGIN)
            .header(LOUNGE_ID_HEADER, &token)
            .send()
            .await
        {
            Ok(resp) => resp,
            Err(_) => {
                if !backoff(&mut retries).await {
                    break;
                }
                continue;
            }
        };

        match classify_status(resp.status().as_u16()) {
            PollAction::Continue => {}
            PollAction::Rebind => {
                if bind(&inner).await.is_err() && !backoff(&mut retries).await {
                    break;
                }
                continue;
            }
            PollAction::Fatal => {
                let _ = events_tx.send(LoungeEvent::Disconnected);
                break;
            }
        }

        let mut decoder = ChunkDecoder::new();
        let mut resp = resp;
        loop {
            match resp.chunk().await {
                Ok(Some(bytes)) => {
                    decoder.push(&bytes);
                    match drain(&mut decoder, &inner, &events_tx) {
                        Ok(made_progress) => record_poll_progress(&mut retries, made_progress),
                        Err(_) => break,
                    }
                }
                Ok(None) => break,       // server closed the long-poll; reopen
                Err(_) => {
                    if !backoff(&mut retries).await {
                        let _ = events_tx.send(LoungeEvent::Disconnected);
                        break 'poll;
                    }
                    continue 'poll;
                }
            }
        }
    }
}

/// Decodes all buffered chunks, updates AID and broadcasts typed events.
/// Returns whether at least one complete length-prefixed chunk was consumed.
fn drain(
    decoder: &mut ChunkDecoder,
    inner: &Inner,
    events_tx: &broadcast::Sender<LoungeEvent>,
) -> Result<bool, LoungeError> {
    let mut made_progress = false;
    while let Some(chunk) = decoder.next_chunk()? {
        made_progress = true;
        let events = stream::parse_chunk(&chunk)?;
        let new_aid = stream::max_aid(&events, inner.aid.load(Ordering::SeqCst));
        inner.aid.store(new_aid, Ordering::SeqCst);

        // Keep SID/gsession fresh if the stream re-issues them.
        if let Some((sid, gsession)) = extract_session_ids(&events) {
            *lock_recover(&inner.ids) = SessionIds { sid, gsession };
        }

        for raw in &events {
            if let Some(ev) = LoungeEvent::from_raw(raw) {
                let _ = events_tx.send(ev);
            }
        }
    }
    Ok(made_progress)
}

/// Posts a single command to the bind endpoint.
async fn send_command(inner: &Inner, cmd: &Command) -> Result<(), LoungeError> {
    let ids = inner.ids();
    let token = inner.token();
    let rid = inner.next_rid();
    let aid = inner.aid.load(Ordering::SeqCst);
    let query = command_query(
        rid,
        &inner.remote_id,
        &token,
        &ids.sid,
        &ids.gsession,
        aid,
    );
    let body = cmd.body_with_offset(inner.next_ofs());

    let resp = inner
        .client
        .post(BIND_URL)
        .query(&query)
        .header("Origin", ORIGIN)
        .header(LOUNGE_ID_HEADER, &token)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await?;

    let status = resp.status().as_u16();
    if !(200..=299).contains(&status) {
        return Err(LoungeError::Status(status));
    }
    Ok(())
}

/// Exponential-ish backoff bounded by [`MAX_POLL_RETRIES`]. Returns `false` when
/// retries are exhausted.
async fn backoff(retries: &mut u32) -> bool {
    if !record_poll_failure(retries) {
        return false;
    }
    let secs = 1u64 << (*retries - 1).min(4);
    tokio::time::sleep(std::time::Duration::from_secs(secs)).await;
    true
}

fn record_poll_failure(retries: &mut u32) -> bool {
    if *retries >= MAX_POLL_RETRIES {
        return false;
    }
    *retries += 1;
    true
}

fn record_poll_progress(retries: &mut u32, made_progress: bool) {
    if made_progress {
        *retries = 0;
    }
}

/// Extracts `(sid, gsessionid)` from bind events (`"c"` and `"S"`).
pub fn extract_session_ids(events: &[RawEvent]) -> Option<(String, String)> {
    let mut sid = None;
    let mut gsession = None;
    for ev in events {
        match ev.name.as_str() {
            "c" => sid = ev.args.first().and_then(|v| v.as_str()).map(str::to_string),
            "S" => {
                gsession = ev.args.first().and_then(|v| v.as_str()).map(str::to_string)
            }
            _ => {}
        }
    }
    match (sid, gsession) {
        (Some(s), Some(g)) => Some((s, g)),
        _ => None,
    }
}

fn bind_query(rid: u64, remote_id: &str, name: &str, token: &str) -> Vec<(String, String)> {
    vec![
        ("device".into(), DEVICE.into()),
        ("id".into(), remote_id.into()),
        ("name".into(), name.into()),
        ("app".into(), APP.into()),
        ("mdx-version".into(), "3".into()),
        ("loungeIdToken".into(), token.into()),
        ("VER".into(), VER.into()),
        ("CVER".into(), CVER.into()),
        ("RID".into(), rid.to_string()),
        ("zx".into(), zx()),
        ("t".into(), "1".into()),
    ]
}

fn poll_query(
    remote_id: &str,
    token: &str,
    sid: &str,
    gsession: &str,
    aid: i64,
) -> Vec<(String, String)> {
    vec![
        ("device".into(), DEVICE.into()),
        ("id".into(), remote_id.into()),
        ("app".into(), APP.into()),
        ("loungeIdToken".into(), token.into()),
        ("VER".into(), VER.into()),
        ("CVER".into(), CVER.into()),
        ("SID".into(), sid.into()),
        ("gsessionid".into(), gsession.into()),
        ("RID".into(), "rpc".into()),
        ("TYPE".into(), "xmlhttp".into()),
        ("AID".into(), aid.to_string()),
        ("CI".into(), "0".into()),
        ("zx".into(), zx()),
        ("t".into(), "1".into()),
    ]
}

fn command_query(
    rid: u64,
    remote_id: &str,
    token: &str,
    sid: &str,
    gsession: &str,
    aid: i64,
) -> Vec<(String, String)> {
    vec![
        ("device".into(), DEVICE.into()),
        ("id".into(), remote_id.into()),
        ("app".into(), APP.into()),
        ("loungeIdToken".into(), token.into()),
        ("VER".into(), VER.into()),
        ("CVER".into(), CVER.into()),
        ("SID".into(), sid.into()),
        ("gsessionid".into(), gsession.into()),
        ("RID".into(), rid.to_string()),
        ("AID".into(), aid.to_string()),
        ("zx".into(), zx()),
    ]
}

/// Generates a pseudo-random cache-buster value (no external RNG dependency).
fn zx() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{:x}", nanos.wrapping_mul(0x9E3779B97F4A7C15))
}

/// Generates a stable-ish random remote id for this process/session.
fn random_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut x = nanos as u64 ^ 0xD1B54A32D192ED03;
    let mut out = String::with_capacity(32);
    for _ in 0..32 {
        // xorshift64 for a spread of hex digits
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.push(char::from_digit((x & 0xf) as u32, 16).unwrap());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ev(name: &str, arg: serde_json::Value) -> RawEvent {
        RawEvent {
            aid: 0,
            name: name.into(),
            args: vec![arg],
        }
    }

    fn test_inner() -> Inner {
        Inner {
            client: reqwest::Client::new(),
            screen_id: "screen".into(),
            lounge_token: Mutex::new("token".into()),
            remote_id: "remote".into(),
            name: "name".into(),
            ids: Mutex::new(SessionIds {
                sid: "sid".into(),
                gsession: "gsession".into(),
            }),
            rebind_lock: AsyncMutex::new(()),
            rid: AtomicU64::new(1),
            aid: AtomicI64::new(-1),
            ofs: AtomicU64::new(0),
        }
    }

    #[test]
    fn classify_status_maps_correctly() {
        assert_eq!(classify_status(200), PollAction::Continue);
        assert_eq!(classify_status(204), PollAction::Continue);
        assert_eq!(classify_status(400), PollAction::Rebind);
        assert_eq!(classify_status(404), PollAction::Rebind);
        assert_eq!(classify_status(410), PollAction::Rebind);
        assert_eq!(classify_status(500), PollAction::Fatal);
        assert_eq!(classify_status(401), PollAction::Fatal);
    }

    #[test]
    fn extracts_session_ids() {
        let events = vec![
            ev("c", json!("sid-xyz")),
            ev("S", json!("gsession-xyz")),
            ev("loungeStatus", json!({})),
        ];
        assert_eq!(
            extract_session_ids(&events),
            Some(("sid-xyz".into(), "gsession-xyz".into()))
        );
    }

    #[test]
    fn extract_session_ids_requires_both() {
        assert_eq!(extract_session_ids(&[ev("c", json!("sid"))]), None);
        assert_eq!(extract_session_ids(&[ev("S", json!("g"))]), None);
    }

    #[test]
    fn bind_query_has_expected_params() {
        let q = bind_query(1, "remote-id", "My Remote", "tok");
        // Encode to inspect deterministically.
        let encoded = command::encode(&q);
        assert!(encoded.contains("device=REMOTE_CONTROL"));
        assert!(encoded.contains("app=youtube-desktop"));
        assert!(encoded.contains("RID=1"));
        assert!(encoded.contains("VER=8"));
        assert!(encoded.contains("CVER=1"));
        assert!(encoded.contains("loungeIdToken=tok"));
        assert!(encoded.contains("id=remote-id"));
        assert!(encoded.contains("name=My+Remote"));
    }

    #[test]
    fn poll_query_carries_aid_and_session() {
        let q = poll_query("rid", "tok", "sid1", "g1", 42);
        let encoded = command::encode(&q);
        assert!(encoded.contains("SID=sid1"));
        assert!(encoded.contains("gsessionid=g1"));
        assert!(encoded.contains("AID=42"));
        assert!(encoded.contains("RID=rpc"));
        assert!(encoded.contains("TYPE=xmlhttp"));
        assert!(encoded.contains("CI=0"));
    }

    #[test]
    fn command_query_increments_rid() {
        let q = command_query(7, "rid", "tok", "sid1", "g1", 42);
        let encoded = command::encode(&q);
        assert!(encoded.contains("RID=7"));
        assert!(encoded.contains("SID=sid1"));
        assert!(encoded.contains("gsessionid=g1"));
        assert!(encoded.contains("AID=42"));
    }

    #[test]
    fn command_offset_increments_and_resets_on_bind() {
        let inner = test_inner();
        assert_eq!(inner.next_ofs(), 0);
        assert_eq!(inner.next_ofs(), 1);
        inner.ofs.store(0, Ordering::SeqCst);
        assert_eq!(inner.next_ofs(), 0);
    }

    #[test]
    fn record_poll_failure_obeys_retry_budget() {
        let mut retries = 0;
        for expected in 1..=MAX_POLL_RETRIES {
            assert!(record_poll_failure(&mut retries));
            assert_eq!(retries, expected);
        }
        assert!(!record_poll_failure(&mut retries));
        assert_eq!(retries, MAX_POLL_RETRIES);
    }

    #[test]
    fn poll_progress_is_required_to_reset_retry_budget() {
        let mut retries = 3;
        record_poll_progress(&mut retries, false);
        assert_eq!(retries, 3);

        record_poll_progress(&mut retries, true);
        assert_eq!(retries, 0);
    }

    #[test]
    fn poisoned_locks_recover_values() {
        let inner = Arc::new(test_inner());

        let ids_inner = Arc::clone(&inner);
        let _ = std::thread::spawn(move || {
            let _guard = ids_inner.ids.lock().unwrap();
            panic!("poison ids");
        })
        .join();
        assert_eq!(inner.ids().sid, "sid");

        let token_inner = Arc::clone(&inner);
        let _ = std::thread::spawn(move || {
            let _guard = token_inner.lounge_token.lock().unwrap();
            panic!("poison token");
        })
        .join();
        assert_eq!(inner.token(), "token");
    }

    #[tokio::test]
    async fn rebind_lock_serializes_rebind_attempts() {
        let inner = Arc::new(test_inner());
        let first = inner.rebind_lock.lock().await;

        let second_inner = Arc::clone(&inner);
        let waiter = tokio::spawn(async move {
            let _second = second_inner.rebind_lock.lock().await;
            true
        });

        tokio::task::yield_now().await;
        assert!(!waiter.is_finished());

        drop(first);
        assert!(waiter.await.unwrap());
    }

    #[test]
    fn random_id_is_hex_and_sized() {
        let id = random_id();
        assert_eq!(id.len(), 32);
        assert!(id.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
