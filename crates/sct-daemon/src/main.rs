use anyhow::{Context, Result};
use axum::extract::{Path, Query, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use sct_core::protocol::CompressionType;
use sct_core::receiver::{FileReceiver, ReceiverConfig};
use sct_core::sender::{FileSender, SenderConfig};
use sct_core::transport::{SctEndpoint, TransportConfig};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Component, Path as StdPath, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{watch, Mutex, Semaphore};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SctConfig {
    server: ServerConfig,
    transfer: TransferConfig,
    auth: AuthConfig,
    metrics: MetricsConfig,
    logging: LoggingConfig,
    /// Set only by the `--dev` flag, never by the config file.
    #[serde(skip)]
    dev_mode: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ServerConfig {
    listen_port: u16,
    api_port: u16,
    max_concurrent_transfers: usize,
    output_base_dir: String,
    /// Local files may only be read (pushed or copied) from below this directory.
    #[serde(default = "default_source_base_dir")]
    source_base_dir: String,
    /// Bind address of the REST and Prometheus listeners. `SCT_DAEMON_HTTP_BIND` overrides.
    #[serde(default = "default_http_bind")]
    http_bind: IpAddr,
}

fn default_source_base_dir() -> String {
    "/data/outgoing".to_string()
}

fn default_http_bind() -> IpAddr {
    IpAddr::V4(Ipv4Addr::LOCALHOST)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TransferConfig {
    default_chunk_size_mb: usize,
    default_parallel_streams: usize,
    default_compression: String,
    enable_resumption: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AuthConfig {
    mode: String,
    known_hosts_file: String,
    #[serde(default)]
    api_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MetricsConfig {
    enabled: bool,
    prometheus_port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LoggingConfig {
    level: String,
    format: String,
}

impl Default for SctConfig {
    fn default() -> Self {
        Self {
            server: ServerConfig {
                listen_port: 7272,
                api_port: 7273,
                max_concurrent_transfers: 4,
                output_base_dir: "/data/incoming".to_string(),
                source_base_dir: default_source_base_dir(),
                http_bind: default_http_bind(),
            },
            transfer: TransferConfig {
                default_chunk_size_mb: 4,
                default_parallel_streams: 16,
                default_compression: "auto".to_string(),
                enable_resumption: true,
            },
            auth: AuthConfig {
                mode: "tofu".to_string(),
                known_hosts_file: "~/.sct/known_hosts".to_string(),
                api_token: String::new(),
            },
            metrics: MetricsConfig {
                enabled: true,
                prometheus_port: 9090,
            },
            logging: LoggingConfig {
                level: "info".to_string(),
                format: "json".to_string(),
            },
            dev_mode: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum TransferStatus {
    Queued,
    Active,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TransferRecord {
    transfer_id: Uuid,
    source: String,
    destination: String,
    priority: u8,
    status: TransferStatus,
    progress_pct: f64,
    throughput_mbps: f64,
    bytes_transferred: u64,
    bytes_total: u64,
    error: Option<String>,
    #[serde(default)]
    created_at_unix_ms: u128,
    #[serde(default)]
    updated_at_unix_ms: u128,
    #[serde(default)]
    attempts: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SubmitTransferRequest {
    source: String,
    destination: String,
    priority: u8,
    callback_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SubmitTransferResponse {
    transfer_id: Uuid,
    status: TransferStatus,
}

#[derive(Debug, Clone, Deserialize)]
struct ListQuery {
    status: Option<String>,
    limit: Option<usize>,
}

#[derive(Debug, Clone, Deserialize)]
struct PriorityUpdate {
    priority: u8,
}

type QueueEntry = (Reverse<u8>, u64, Uuid);

#[derive(Clone)]
struct AppState {
    cfg: SctConfig,
    queue: Arc<Mutex<BinaryHeap<QueueEntry>>>,
    records: Arc<Mutex<HashMap<Uuid, TransferRecord>>>,
    semaphore: Arc<Semaphore>,
    sequence: Arc<Mutex<u64>>,
    state_path: Arc<PathBuf>,
    events_path: Arc<PathBuf>,
    cancels: Arc<Mutex<HashMap<Uuid, watch::Sender<bool>>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TransferEventRecord {
    ts_unix_ms: u128,
    transfer_id: Uuid,
    kind: String,
    source: Option<String>,
    destination: Option<String>,
    priority: Option<u8>,
    status: Option<TransferStatus>,
    progress_pct: Option<f64>,
    throughput_mbps: Option<f64>,
    bytes_transferred: Option<u64>,
    bytes_total: Option<u64>,
    error: Option<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let dev_mode = parse_dev_flag(std::env::args().skip(1))?;
    let mut cfg = load_config("sct.toml")?;
    cfg.dev_mode = dev_mode;
    let env_filter = tracing_subscriber::EnvFilter::new(cfg.logging.level.clone());
    if cfg.logging.format.eq_ignore_ascii_case("json") {
        tracing_subscriber::fmt()
            .json()
            .with_env_filter(env_filter)
            .init();
    } else {
        tracing_subscriber::fmt().with_env_filter(env_filter).init();
    }

    let http_bind = effective_http_bind(&cfg)?;
    let has_token = effective_api_token(&cfg).is_some();
    check_api_access(has_token, cfg.dev_mode, http_bind)?;
    if !has_token {
        tracing::warn!("DEV MODE: the REST API on {http_bind} accepts requests without a token");
    }

    let state = AppState {
        cfg: cfg.clone(),
        queue: Arc::new(Mutex::new(BinaryHeap::new())),
        records: Arc::new(Mutex::new(HashMap::new())),
        semaphore: Arc::new(Semaphore::new(cfg.server.max_concurrent_transfers)),
        sequence: Arc::new(Mutex::new(0)),
        state_path: Arc::new(default_state_path()),
        events_path: Arc::new(default_events_path()),
        cancels: Arc::new(Mutex::new(HashMap::new())),
    };
    load_records_into_state(&state).await?;

    spawn_scheduler(state.clone());
    if cfg.metrics.enabled && cfg.metrics.prometheus_port != cfg.server.api_port {
        let metrics_state = state.clone();
        let prom_port = cfg.metrics.prometheus_port;
        tokio::spawn(async move {
            let app = Router::new()
                .route("/metrics", get(metrics))
                .route("/v1/metrics", get(metrics))
                .with_state(metrics_state);
            let addr = SocketAddr::new(http_bind, prom_port);
            match tokio::net::TcpListener::bind(addr).await {
                Ok(listener) => {
                    let _ = axum::serve(listener, app).await;
                }
                Err(err) => tracing::error!(%addr, %err, "metrics listener failed to bind"),
            }
        });
    }
    let app = build_router(state);
    let addr = SocketAddr::new(http_bind, cfg.server.api_port);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

fn parse_dev_flag(args: impl Iterator<Item = String>) -> Result<bool> {
    let mut dev = false;
    for arg in args {
        match arg.as_str() {
            "--dev" => dev = true,
            other => anyhow::bail!("unknown argument {other:?} (supported: --dev)"),
        }
    }
    Ok(dev)
}

/// Without a token the API only opens in dev mode, and then only on loopback.
fn check_api_access(has_token: bool, dev_mode: bool, http_bind: IpAddr) -> Result<()> {
    if has_token {
        return Ok(());
    }
    if !dev_mode {
        anyhow::bail!(
            "no API token configured: set SCT_DAEMON_API_TOKEN or auth.api_token in sct.toml \
             (for local development only: --dev)"
        );
    }
    if !http_bind.is_loopback() {
        anyhow::bail!("--dev without a token requires a loopback http_bind, got {http_bind}");
    }
    Ok(())
}

/// A web page can point its own host name at 127.0.0.1 (DNS rebinding) and then call the
/// tokenless API from the browser. Such requests carry the page's host name.
fn has_loopback_host(req: &Request) -> bool {
    req.headers()
        .get(axum::http::header::HOST)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<axum::http::uri::Authority>().ok())
        .is_some_and(|a| {
            let host = a.host().trim_start_matches('[').trim_end_matches(']');
            host.eq_ignore_ascii_case("localhost")
                || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
        })
}

/// A missing file means defaults. An unreadable or invalid file is an error, so that a typo
/// cannot silently replace the operator's settings.
fn load_config(path: &str) -> Result<SctConfig> {
    match std::fs::read_to_string(path) {
        Ok(raw) => toml::from_str(&raw).with_context(|| format!("invalid config {path}")),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(SctConfig::default()),
        Err(err) => Err(err).with_context(|| format!("cannot read config {path}")),
    }
}

fn effective_http_bind(cfg: &SctConfig) -> Result<IpAddr> {
    match std::env::var("SCT_DAEMON_HTTP_BIND") {
        Ok(v) if !v.is_empty() => v
            .parse()
            .with_context(|| format!("invalid SCT_DAEMON_HTTP_BIND {v:?}")),
        _ => Ok(cfg.server.http_bind),
    }
}

fn default_state_path() -> PathBuf {
    if let Ok(path) = std::env::var("SCT_DAEMON_STATE_PATH") {
        return PathBuf::from(path);
    }
    PathBuf::from(".sct-daemon/transfers.json")
}

fn default_events_path() -> PathBuf {
    if let Ok(path) = std::env::var("SCT_DAEMON_EVENTS_PATH") {
        return PathBuf::from(path);
    }
    PathBuf::from(".sct-daemon/events.jsonl")
}

async fn load_records_into_state(state: &AppState) -> Result<()> {
    let mut records = state.records.lock().await;
    let mut seq = state.sequence.lock().await;
    if state.state_path.exists() {
        let raw = tokio::fs::read(&*state.state_path).await?;
        let list: Vec<TransferRecord> = serde_json::from_slice(&raw)?;
        for mut rec in list {
            if rec.status == TransferStatus::Active {
                rec.status = TransferStatus::Queued;
            }
            records.insert(rec.transfer_id, rec);
        }
    }

    if state.events_path.exists() {
        let raw = tokio::fs::read_to_string(&*state.events_path).await?;
        for line in raw.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let event: TransferEventRecord = serde_json::from_str(line)?;
            let entry = records
                .entry(event.transfer_id)
                .or_insert_with(|| TransferRecord {
                    transfer_id: event.transfer_id,
                    source: event.source.clone().unwrap_or_default(),
                    destination: event.destination.clone().unwrap_or_default(),
                    priority: event.priority.unwrap_or(5),
                    status: event.status.clone().unwrap_or(TransferStatus::Queued),
                    progress_pct: event.progress_pct.unwrap_or(0.0),
                    throughput_mbps: event.throughput_mbps.unwrap_or(0.0),
                    bytes_transferred: event.bytes_transferred.unwrap_or(0),
                    bytes_total: event.bytes_total.unwrap_or(0),
                    error: event.error.clone(),
                    created_at_unix_ms: event.ts_unix_ms,
                    updated_at_unix_ms: event.ts_unix_ms,
                    attempts: 0,
                });
            apply_event(entry, &event);
        }
    }

    let mut queue = state.queue.lock().await;
    queue.clear();
    for rec in records.values() {
        if rec.status == TransferStatus::Queued {
            *seq += 1;
            queue.push((Reverse(rec.priority), *seq, rec.transfer_id));
        }
    }
    Ok(())
}

/// Persistence must not abort a transfer, but losing it must be visible to the operator.
async fn persist_records(state: &AppState) {
    if let Err(err) = try_persist_records(state).await {
        tracing::error!(%err, path = %state.state_path.display(), "cannot persist transfer snapshot");
    }
}

async fn append_event(state: &AppState, event: TransferEventRecord) {
    let (transfer_id, kind) = (event.transfer_id, event.kind.clone());
    if let Err(err) = try_append_event(state, event).await {
        tracing::error!(%err, %transfer_id, kind, "cannot append transfer event");
    }
}

async fn try_persist_records(state: &AppState) -> Result<()> {
    let list: Vec<TransferRecord> = state.records.lock().await.values().cloned().collect();
    let raw = serde_json::to_vec_pretty(&list)?;
    if let Some(parent) = state.state_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let tmp_path = state.state_path.with_extension("json.tmp");
    tokio::fs::write(&tmp_path, raw).await?;
    tokio::fs::rename(&tmp_path, &*state.state_path).await?;
    Ok(())
}

fn apply_event(rec: &mut TransferRecord, event: &TransferEventRecord) {
    if let Some(source) = &event.source {
        rec.source = source.clone();
    }
    if let Some(destination) = &event.destination {
        rec.destination = destination.clone();
    }
    if let Some(priority) = event.priority {
        rec.priority = priority;
    }
    if let Some(status) = &event.status {
        rec.status = status.clone();
    }
    if let Some(progress_pct) = event.progress_pct {
        rec.progress_pct = progress_pct;
    }
    if let Some(throughput_mbps) = event.throughput_mbps {
        rec.throughput_mbps = throughput_mbps;
    }
    if let Some(bytes_transferred) = event.bytes_transferred {
        rec.bytes_transferred = bytes_transferred;
    }
    if let Some(bytes_total) = event.bytes_total {
        rec.bytes_total = bytes_total;
    }
    if event.error.is_some() {
        rec.error = event.error.clone();
    }
    if rec.created_at_unix_ms == 0 {
        rec.created_at_unix_ms = event.ts_unix_ms;
    }
    rec.updated_at_unix_ms = event.ts_unix_ms;
}

async fn try_append_event(state: &AppState, event: TransferEventRecord) -> Result<()> {
    if let Some(parent) = state.events_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&*state.events_path)
        .await?;
    let line = serde_json::to_string(&event)?;
    file.write_all(line.as_bytes()).await?;
    file.write_all(b"\n").await?;
    file.flush().await?;
    file.sync_data().await?;
    Ok(())
}

async fn enqueue_transfer(state: &AppState, transfer_id: Uuid, priority: u8) {
    let mut seq = state.sequence.lock().await;
    *seq += 1;
    state
        .queue
        .lock()
        .await
        .push((Reverse(priority.clamp(1, 10)), *seq, transfer_id));
}

fn now_unix_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn effective_api_token(cfg: &SctConfig) -> Option<String> {
    std::env::var("SCT_DAEMON_API_TOKEN")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            if cfg.auth.api_token.is_empty() {
                None
            } else {
                Some(cfg.auth.api_token.clone())
            }
        })
}

async fn require_api_token(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let Some(expected) = effective_api_token(&state.cfg) else {
        // main() only starts without a token in dev mode; stay closed if that is ever bypassed.
        if state.cfg.dev_mode && has_loopback_host(&req) {
            return Ok(next.run(req).await);
        }
        return Err(StatusCode::UNAUTHORIZED);
    };
    let authorized = req
        .headers()
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        // blake3::Hash compares in constant time, so timing does not leak the token.
        .is_some_and(|got| blake3::hash(got.as_bytes()) == blake3::hash(expected.as_bytes()));
    if authorized {
        Ok(next.run(req).await)
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}

fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/v1/transfer", post(submit_transfer))
        .route(
            "/v1/transfer/{id}",
            get(get_transfer)
                .delete(cancel_transfer)
                .patch(update_priority),
        )
        .route("/v1/transfers", get(list_transfers))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            require_api_token,
        ))
        .route("/v1/metrics", get(metrics))
        .route("/v1/health", get(health))
        .with_state(state)
}

async fn submit_transfer(
    State(state): State<AppState>,
    Json(req): Json<SubmitTransferRequest>,
) -> (StatusCode, Json<SubmitTransferResponse>) {
    let source = req.source.clone();
    let destination = req.destination.clone();
    let transfer_id = Uuid::new_v4();
    let priority = req.priority.clamp(1, 10);
    let record = TransferRecord {
        transfer_id,
        source,
        destination,
        priority,
        status: TransferStatus::Queued,
        progress_pct: 0.0,
        throughput_mbps: 0.0,
        bytes_transferred: 0,
        bytes_total: 0,
        error: None,
        created_at_unix_ms: now_unix_ms(),
        updated_at_unix_ms: now_unix_ms(),
        attempts: 0,
    };
    state.records.lock().await.insert(transfer_id, record);
    {
        let (tx, _rx) = watch::channel(false);
        state.cancels.lock().await.insert(transfer_id, tx);
    }
    enqueue_transfer(&state, transfer_id, priority).await;
    append_event(
        &state,
        TransferEventRecord {
            ts_unix_ms: now_unix_ms(),
            transfer_id,
            kind: "submitted".to_string(),
            source: Some(req.source),
            destination: Some(req.destination),
            priority: Some(priority),
            status: Some(TransferStatus::Queued),
            progress_pct: Some(0.0),
            throughput_mbps: Some(0.0),
            bytes_transferred: Some(0),
            bytes_total: Some(0),
            error: None,
        },
    )
    .await;
    persist_records(&state).await;
    (
        StatusCode::ACCEPTED,
        Json(SubmitTransferResponse {
            transfer_id,
            status: TransferStatus::Queued,
        }),
    )
}

async fn get_transfer(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<TransferRecord>, StatusCode> {
    state
        .records
        .lock()
        .await
        .get(&id)
        .cloned()
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

async fn cancel_transfer(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, StatusCode> {
    let mut records = state.records.lock().await;
    let rec = records.get_mut(&id).ok_or(StatusCode::NOT_FOUND)?;
    rec.status = TransferStatus::Cancelled;
    rec.updated_at_unix_ms = now_unix_ms();
    drop(records);
    if let Some(tx) = state.cancels.lock().await.get(&id) {
        let _ = tx.send(true);
    }
    append_event(
        &state,
        TransferEventRecord {
            ts_unix_ms: now_unix_ms(),
            transfer_id: id,
            kind: "cancelled".to_string(),
            source: None,
            destination: None,
            priority: None,
            status: Some(TransferStatus::Cancelled),
            progress_pct: None,
            throughput_mbps: None,
            bytes_transferred: None,
            bytes_total: None,
            error: None,
        },
    )
    .await;
    persist_records(&state).await;
    Ok(StatusCode::NO_CONTENT)
}

async fn update_priority(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(req): Json<PriorityUpdate>,
) -> Result<StatusCode, StatusCode> {
    let mut records = state.records.lock().await;
    let rec = records.get_mut(&id).ok_or(StatusCode::NOT_FOUND)?;
    rec.priority = req.priority.clamp(1, 10);
    rec.updated_at_unix_ms = now_unix_ms();
    let new_priority = rec.priority;
    let should_enqueue = rec.status != TransferStatus::Active;
    if should_enqueue && rec.status != TransferStatus::Queued {
        rec.status = TransferStatus::Queued;
    }
    let enqueue_status = rec.status.clone();
    drop(records);
    if should_enqueue {
        enqueue_transfer(&state, id, new_priority).await;
    }
    append_event(
        &state,
        TransferEventRecord {
            ts_unix_ms: now_unix_ms(),
            transfer_id: id,
            kind: "priority_updated".to_string(),
            source: None,
            destination: None,
            priority: Some(new_priority),
            status: Some(enqueue_status),
            progress_pct: None,
            throughput_mbps: None,
            bytes_transferred: None,
            bytes_total: None,
            error: None,
        },
    )
    .await;
    persist_records(&state).await;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_transfers(
    State(state): State<AppState>,
    Query(query): Query<ListQuery>,
) -> Json<Vec<TransferRecord>> {
    let mut rows: Vec<TransferRecord> = state.records.lock().await.values().cloned().collect();
    if let Some(status) = query.status {
        rows.retain(|r| format!("{:?}", r.status).eq_ignore_ascii_case(&status));
    }
    rows.sort_by_key(|r| r.transfer_id);
    if let Some(limit) = query.limit {
        rows.truncate(limit);
    }
    Json(rows)
}

async fn metrics(State(state): State<AppState>) -> (StatusCode, String) {
    let records = state.records.lock().await;
    let active = records
        .values()
        .filter(|r| r.status == TransferStatus::Active)
        .count();
    let queued = records
        .values()
        .filter(|r| r.status == TransferStatus::Queued)
        .count();
    let body = format!(
        "sct_active_transfers {}\nsct_queued_transfers {}\n",
        active, queued
    );
    (StatusCode::OK, body)
}

async fn health(State(state): State<AppState>) -> Json<serde_json::Value> {
    let active = state
        .records
        .lock()
        .await
        .values()
        .filter(|r| r.status == TransferStatus::Active)
        .count();
    Json(serde_json::json!({
        "status": "ok",
        "version": env!("CARGO_PKG_VERSION"),
        "active_transfers": active,
        "max_concurrent_transfers": state.cfg.server.max_concurrent_transfers
    }))
}

fn spawn_scheduler(state: AppState) {
    tokio::spawn(async move {
        loop {
            let next = state.queue.lock().await.pop();
            let Some((Reverse(heap_prio), _seq, transfer_id)) = next else {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            };
            {
                let records = state.records.lock().await;
                match records.get(&transfer_id) {
                    Some(rec)
                        if rec.status == TransferStatus::Queued && rec.priority == heap_prio => {}
                    _ => continue,
                }
            }
            let permit = state.semaphore.clone().acquire_owned().await;
            if permit.is_err() {
                continue;
            }
            let state_clone = state.clone();
            tokio::spawn(async move {
                let _permit = permit.expect("permit");
                {
                    let mut records = state_clone.records.lock().await;
                    if let Some(rec) = records.get_mut(&transfer_id) {
                        if rec.status == TransferStatus::Cancelled {
                            return;
                        }
                        rec.status = TransferStatus::Active;
                        rec.attempts = rec.attempts.saturating_add(1);
                        rec.updated_at_unix_ms = now_unix_ms();
                    }
                }
                append_event(
                    &state_clone,
                    TransferEventRecord {
                        ts_unix_ms: now_unix_ms(),
                        transfer_id,
                        kind: "started".to_string(),
                        source: None,
                        destination: None,
                        priority: None,
                        status: Some(TransferStatus::Active),
                        progress_pct: None,
                        throughput_mbps: None,
                        bytes_transferred: None,
                        bytes_total: None,
                        error: None,
                    },
                )
                .await;
                persist_records(&state_clone).await;
                let mut cancel_rx = {
                    let mut g = state_clone.cancels.lock().await;
                    match g.get(&transfer_id) {
                        Some(tx) => tx.subscribe(),
                        None => {
                            let (tx, rx) = watch::channel(false);
                            g.insert(transfer_id, tx);
                            rx
                        }
                    }
                };
                let result = tokio::select! {
                    r = run_transfer_job(&state_clone, transfer_id) => r,
                    _ = cancel_rx.wait_for(|c| *c) => Ok(()),
                };
                if let Err(err) = result {
                    let mut records = state_clone.records.lock().await;
                    if let Some(rec) = records.get_mut(&transfer_id) {
                        rec.status = TransferStatus::Failed;
                        rec.error = Some(err.to_string());
                        rec.updated_at_unix_ms = now_unix_ms();
                    }
                    append_event(
                        &state_clone,
                        TransferEventRecord {
                            ts_unix_ms: now_unix_ms(),
                            transfer_id,
                            kind: "failed".to_string(),
                            source: None,
                            destination: None,
                            priority: None,
                            status: Some(TransferStatus::Failed),
                            progress_pct: None,
                            throughput_mbps: None,
                            bytes_transferred: None,
                            bytes_total: None,
                            error: Some(err.to_string()),
                        },
                    )
                    .await;
                }
                persist_records(&state_clone).await;
            });
        }
    });
}

async fn run_transfer_job(state: &AppState, transfer_id: Uuid) -> Result<()> {
    let rec = state
        .records
        .lock()
        .await
        .get(&transfer_id)
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("missing transfer record"))?;
    if rec.status == TransferStatus::Cancelled {
        return Ok(());
    }

    if rec.destination.starts_with("sct://") {
        let src = resolve_source(&state.cfg, &rec.source)?;
        let parsed = parse_sct_endpoint(&rec.destination)?;
        let total = tokio::fs::metadata(&src).await?.len();
        {
            let mut records = state.records.lock().await;
            if let Some(item) = records.get_mut(&transfer_id) {
                item.bytes_total = total;
            }
        }
        let endpoint = SctEndpoint::client(TransportConfig {
            bind_addr: "0.0.0.0:0".parse()?,
            ..Default::default()
        })?;
        let conn = endpoint.connect(parsed.addr, &parsed.server_name).await?;
        let records = state.records.clone();
        let transfer_id_for_progress = transfer_id;
        let state_for_progress = state.clone();
        let sender = FileSender::new(
            conn,
            SenderConfig {
                chunk_size: state.cfg.transfer.default_chunk_size_mb * 1024 * 1024,
                max_parallel_chunks: state.cfg.transfer.default_parallel_streams,
                compression: parse_compression(&state.cfg.transfer.default_compression),
                require_final_ack: true,
                progress_callback: Some(Arc::new(move |p| {
                    let records = records.clone();
                    let state_for_progress = state_for_progress.clone();
                    tokio::spawn(async move {
                        let mut lock = records.lock().await;
                        if let Some(item) = lock.get_mut(&transfer_id_for_progress) {
                            item.bytes_total = p.bytes_total;
                            item.bytes_transferred = p.bytes_sent;
                            item.progress_pct = if p.bytes_total > 0 {
                                (p.bytes_sent as f64 / p.bytes_total as f64) * 100.0
                            } else {
                                0.0
                            };
                            item.throughput_mbps = p.throughput_mbps;
                            item.updated_at_unix_ms = now_unix_ms();
                        }
                        append_event(
                            &state_for_progress,
                            TransferEventRecord {
                                ts_unix_ms: now_unix_ms(),
                                transfer_id: transfer_id_for_progress,
                                kind: "progress".to_string(),
                                source: None,
                                destination: None,
                                priority: None,
                                status: Some(TransferStatus::Active),
                                progress_pct: Some(if p.bytes_total > 0 {
                                    (p.bytes_sent as f64 / p.bytes_total as f64) * 100.0
                                } else {
                                    0.0
                                }),
                                throughput_mbps: Some(p.throughput_mbps),
                                bytes_transferred: Some(p.bytes_sent),
                                bytes_total: Some(p.bytes_total),
                                error: None,
                            },
                        )
                        .await;
                    });
                })),
                ..Default::default()
            },
        );
        sender.send(&src).await?;
    } else if rec.source.starts_with("sct://") {
        // Receiver-side transfer path: daemon listens and accepts one incoming SCT transfer.
        let out_dir = resolve_output_dir(&state.cfg, &rec.destination)?;
        tokio::fs::create_dir_all(&out_dir).await?;
        let endpoint = SctEndpoint::server(TransportConfig {
            bind_addr: SocketAddr::from(([0, 0, 0, 0], state.cfg.server.listen_port)),
            ..Default::default()
        })?;
        let receiver = FileReceiver::new(
            endpoint,
            out_dir,
            ReceiverConfig {
                max_parallel_chunks: state.cfg.transfer.default_parallel_streams,
                verify_checksums: true,
                resume_partial: state.cfg.transfer.enable_resumption,
                temp_dir: None,
            },
        );
        let out = receiver.accept_transfer().await?;
        let total = tokio::fs::metadata(&out).await?.len();
        let mut records = state.records.lock().await;
        if let Some(item) = records.get_mut(&transfer_id) {
            item.bytes_total = total;
            item.bytes_transferred = total;
            item.progress_pct = 100.0;
            item.updated_at_unix_ms = now_unix_ms();
        }
        append_event(
            state,
            TransferEventRecord {
                ts_unix_ms: now_unix_ms(),
                transfer_id,
                kind: "progress".to_string(),
                source: None,
                destination: None,
                priority: None,
                status: Some(TransferStatus::Active),
                progress_pct: Some(100.0),
                throughput_mbps: None,
                bytes_transferred: Some(total),
                bytes_total: Some(total),
                error: None,
            },
        )
        .await;
    } else {
        let src = resolve_source(&state.cfg, &rec.source)?;
        let dst = resolve_destination(&state.cfg, &rec.destination, &src)?;
        if let Some(parent) = dst.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let total = tokio::fs::metadata(&src).await?.len();
        {
            let mut records = state.records.lock().await;
            if let Some(item) = records.get_mut(&transfer_id) {
                item.bytes_total = total;
            }
        }
        let mut reader = tokio::fs::File::open(&src).await?;
        let mut writer = tokio::fs::File::create(&dst).await?;
        let mut buf = vec![0_u8; 1024 * 1024];
        let start = std::time::Instant::now();
        let mut copied = 0_u64;
        loop {
            {
                let records = state.records.lock().await;
                if records
                    .get(&transfer_id)
                    .is_some_and(|item| item.status == TransferStatus::Cancelled)
                {
                    return Ok(());
                }
            }
            let n = reader.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            writer.write_all(&buf[..n]).await?;
            copied += n as u64;
            let elapsed = start.elapsed().as_secs_f64().max(1e-6);
            let mbps = (copied as f64 * 8.0 / 1_000_000.0) / elapsed;
            let pct = if total > 0 {
                (copied as f64 / total as f64) * 100.0
            } else {
                100.0
            };
            let mut records = state.records.lock().await;
            if let Some(item) = records.get_mut(&transfer_id) {
                item.progress_pct = pct;
                item.bytes_total = total;
                item.bytes_transferred = copied;
                item.throughput_mbps = mbps;
                item.updated_at_unix_ms = now_unix_ms();
            }
        }
        writer.flush().await?;
    }

    let mut records = state.records.lock().await;
    if let Some(item) = records.get_mut(&transfer_id) {
        if item.status != TransferStatus::Cancelled {
            item.status = TransferStatus::Completed;
            item.progress_pct = 100.0;
            item.error = None;
            item.updated_at_unix_ms = now_unix_ms();
        }
    }
    append_event(
        state,
        TransferEventRecord {
            ts_unix_ms: now_unix_ms(),
            transfer_id,
            kind: "completed".to_string(),
            source: None,
            destination: None,
            priority: None,
            status: Some(TransferStatus::Completed),
            progress_pct: Some(100.0),
            throughput_mbps: None,
            bytes_transferred: None,
            bytes_total: None,
            error: None,
        },
    )
    .await;
    Ok(())
}

/// Resolves a local source to a regular file below `server.source_base_dir`. Symlinks are
/// followed before the check, so a link inside the directory cannot point out of it.
fn resolve_source(cfg: &SctConfig, source: &str) -> Result<PathBuf> {
    let path = source.strip_prefix("file://").unwrap_or(source);
    if path.contains("://") {
        anyhow::bail!("unsupported source scheme: {source}");
    }
    let base = &cfg.server.source_base_dir;
    let base_canon = std::fs::canonicalize(base)
        .with_context(|| format!("server.source_base_dir {base:?} is not accessible"))?;
    // One message for "missing" and "outside": the API must not reveal which files exist.
    std::fs::canonicalize(base_canon.join(path))
        .ok()
        .filter(|p| p.starts_with(&base_canon) && p.is_file())
        .ok_or_else(|| anyhow::anyhow!("source is not a file below server.source_base_dir"))
}

fn parse_compression(value: &str) -> CompressionType {
    match value.to_ascii_lowercase().as_str() {
        "zstd" => CompressionType::Zstd { level: 3 },
        _ => CompressionType::None,
    }
}

#[derive(Debug, Clone)]
struct ParsedSctEndpoint {
    addr: SocketAddr,
    server_name: String,
}

fn parse_sct_endpoint(value: &str) -> Result<ParsedSctEndpoint> {
    let trimmed = value.strip_prefix("sct://").unwrap_or(value);
    let host_port = trimmed.split('/').next().unwrap_or(trimmed);
    let addr: SocketAddr = host_port.parse()?;
    let server_name = match addr.ip() {
        IpAddr::V4(v4) if v4.is_loopback() => "localhost".to_string(),
        IpAddr::V6(v6) if v6.is_loopback() => "localhost".to_string(),
        ip => ip.to_string(),
    };
    Ok(ParsedSctEndpoint { addr, server_name })
}

fn jail_under_base(base: &str, user_path: &str) -> Result<PathBuf> {
    let base_path = PathBuf::from(base);
    std::fs::create_dir_all(&base_path)?;
    let base_canon = std::fs::canonicalize(&base_path)?;
    let rel = StdPath::new(user_path);
    let rel = rel.strip_prefix("/").unwrap_or(rel);
    if rel
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::Prefix(_)))
    {
        anyhow::bail!("destination escapes output_base_dir");
    }
    let joined = base_canon.join(rel);
    reject_symlink_escape(&base_canon, &joined)?;
    Ok(joined)
}

/// The lexical check cannot see symlinks. Every existing component below `base_canon` must
/// still resolve to a location inside it; a dangling link is rejected as well.
fn reject_symlink_escape(base_canon: &StdPath, path: &StdPath) -> Result<()> {
    let mut existing: Vec<&StdPath> = path
        .ancestors()
        .take_while(|p| *p != base_canon)
        .filter(|p| p.symlink_metadata().is_ok())
        .collect();
    existing.reverse();
    for p in existing {
        if !std::fs::canonicalize(p).is_ok_and(|real| real.starts_with(base_canon)) {
            anyhow::bail!("destination escapes output_base_dir");
        }
    }
    Ok(())
}

fn resolve_destination(cfg: &SctConfig, destination: &str, src: &StdPath) -> Result<PathBuf> {
    let mut dst = jail_under_base(&cfg.server.output_base_dir, destination)?;
    if destination.ends_with('/') || dst.is_dir() {
        let file_name = src
            .file_name()
            .ok_or_else(|| anyhow::anyhow!("source path has no file name"))?;
        dst = dst.join(file_name);
        let base_canon = std::fs::canonicalize(&cfg.server.output_base_dir)?;
        reject_symlink_escape(&base_canon, &dst)?;
    }
    Ok(dst)
}

fn resolve_output_dir(cfg: &SctConfig, destination: &str) -> Result<PathBuf> {
    jail_under_base(&cfg.server.output_base_dir, destination)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Method, Request};
    use sct_core::sender::{FileSender, SenderConfig};
    use sct_core::transport::{SctEndpoint, TransportConfig};
    use tempfile::tempdir;
    use tokio::io::AsyncWriteExt;
    use tower::util::ServiceExt;

    const TEST_TOKEN: &str = "test-token";

    fn bearer() -> String {
        format!("Bearer {TEST_TOKEN}")
    }

    fn test_state() -> AppState {
        let mut cfg = SctConfig::default();
        cfg.auth.api_token = TEST_TOKEN.to_string();
        let temp = tempdir().expect("tempdir");
        AppState {
            semaphore: Arc::new(Semaphore::new(1)),
            queue: Arc::new(Mutex::new(BinaryHeap::new())),
            records: Arc::new(Mutex::new(HashMap::new())),
            sequence: Arc::new(Mutex::new(0)),
            cfg,
            state_path: Arc::new(temp.path().join("state.json")),
            events_path: Arc::new(temp.path().join("events.jsonl")),
            cancels: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    #[tokio::test]
    async fn submit_and_query_transfer() {
        let state = test_state();
        let app = build_router(state.clone());
        let req = Request::builder()
            .method(Method::POST)
            .uri("/v1/transfer")
            .header("content-type", "application/json")
            .header("authorization", bearer())
            .body(Body::from(
                r#"{"source":"sct://a:1/file","destination":"/tmp","priority":1}"#,
            ))
            .expect("req");
        let resp = app.clone().oneshot(req).await.expect("resp");
        assert_eq!(resp.status(), StatusCode::ACCEPTED);
    }

    #[tokio::test]
    async fn queue_honors_priority_order() {
        let state = test_state();
        let id1 = Uuid::new_v4();
        let id2 = Uuid::new_v4();
        state.queue.lock().await.push((Reverse(10), 2, id1));
        state.queue.lock().await.push((Reverse(1), 1, id2));
        let first = state.queue.lock().await.pop().expect("first");
        assert_eq!(first.2, id2);
    }

    #[tokio::test]
    async fn scheduler_respects_concurrency_limit_of_one() {
        let state = test_state();
        spawn_scheduler(state.clone());
        for prio in [5_u8, 6_u8] {
            let transfer_id = Uuid::new_v4();
            state.records.lock().await.insert(
                transfer_id,
                TransferRecord {
                    transfer_id,
                    source: "placeholder-source".to_string(),
                    destination: "/tmp".to_string(),
                    priority: prio,
                    status: TransferStatus::Queued,
                    progress_pct: 0.0,
                    throughput_mbps: 0.0,
                    bytes_transferred: 0,
                    bytes_total: 100,
                    error: None,
                    created_at_unix_ms: now_unix_ms(),
                    updated_at_unix_ms: now_unix_ms(),
                    attempts: 0,
                },
            );
            let mut seq = state.sequence.lock().await;
            *seq += 1;
            state
                .queue
                .lock()
                .await
                .push((Reverse(prio), *seq, transfer_id));
        }

        tokio::time::sleep(Duration::from_millis(120)).await;
        let active_now = state
            .records
            .lock()
            .await
            .values()
            .filter(|r| r.status == TransferStatus::Active)
            .count();
        assert!(active_now <= 1);
    }

    #[tokio::test]
    async fn e2e_receive_path_accepts_real_sct_sender() {
        let temp = tempdir().expect("tempdir");
        std::env::set_var("HOME", temp.path());
        let data_dir = temp.path().join("data");
        let input_path = temp.path().join("payload.bin");
        let mut in_file = tokio::fs::File::create(&input_path)
            .await
            .expect("create input");
        in_file
            .write_all(b"hello-from-daemon-e2e")
            .await
            .expect("write input");
        in_file.flush().await.expect("flush");

        let std_listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral");
        let port = std_listener.local_addr().expect("addr").port();
        drop(std_listener);

        let mut cfg = SctConfig::default();
        cfg.server.listen_port = port;
        cfg.server.output_base_dir = data_dir.to_string_lossy().to_string();
        let state = AppState {
            semaphore: Arc::new(Semaphore::new(1)),
            queue: Arc::new(Mutex::new(BinaryHeap::new())),
            records: Arc::new(Mutex::new(HashMap::new())),
            sequence: Arc::new(Mutex::new(0)),
            cfg,
            state_path: Arc::new(temp.path().join("state.json")),
            events_path: Arc::new(temp.path().join("events.jsonl")),
            cancels: Arc::new(Mutex::new(HashMap::new())),
        };

        let transfer_id = Uuid::new_v4();
        state.records.lock().await.insert(
            transfer_id,
            TransferRecord {
                transfer_id,
                source: "sct://remote/source".to_string(),
                destination: "incoming".to_string(),
                priority: 1,
                status: TransferStatus::Active,
                progress_pct: 0.0,
                throughput_mbps: 0.0,
                bytes_transferred: 0,
                bytes_total: 0,
                error: None,
                created_at_unix_ms: now_unix_ms(),
                updated_at_unix_ms: now_unix_ms(),
                attempts: 0,
            },
        );

        let sender_task = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(120)).await;
            let endpoint = SctEndpoint::client(TransportConfig {
                bind_addr: "0.0.0.0:0".parse().expect("bind"),
                ..Default::default()
            })
            .expect("client endpoint");
            let server_name = format!("daemon-e2e-{port}");
            let conn = endpoint
                .connect(SocketAddr::from(([127, 0, 0, 1], port)), &server_name)
                .await
                .expect("connect");
            let sender = FileSender::new(
                conn,
                SenderConfig {
                    progress_callback: None,
                    ..Default::default()
                },
            );
            sender.send(&input_path).await.expect("send");
        });

        run_transfer_job(&state, transfer_id)
            .await
            .expect("receive job");
        sender_task.await.expect("sender task");

        let out = data_dir.join("incoming").join("payload.bin");
        let bytes = tokio::fs::read(&out).await.expect("read output");
        assert_eq!(bytes, b"hello-from-daemon-e2e");
    }

    #[tokio::test]
    async fn restart_recovers_active_to_queued() {
        let temp = tempdir().expect("tempdir");
        let id = Uuid::new_v4();
        let snapshot = vec![TransferRecord {
            transfer_id: id,
            source: "file:///tmp/a.bin".to_string(),
            destination: "/tmp/out".to_string(),
            priority: 2,
            status: TransferStatus::Active,
            progress_pct: 50.0,
            throughput_mbps: 123.0,
            bytes_transferred: 50,
            bytes_total: 100,
            error: None,
            created_at_unix_ms: now_unix_ms(),
            updated_at_unix_ms: now_unix_ms(),
            attempts: 1,
        }];
        tokio::fs::write(
            temp.path().join("state.json"),
            serde_json::to_vec(&snapshot).expect("serialize"),
        )
        .await
        .expect("write snapshot");
        let state = AppState {
            cfg: SctConfig::default(),
            queue: Arc::new(Mutex::new(BinaryHeap::new())),
            records: Arc::new(Mutex::new(HashMap::new())),
            semaphore: Arc::new(Semaphore::new(1)),
            sequence: Arc::new(Mutex::new(0)),
            state_path: Arc::new(temp.path().join("state.json")),
            events_path: Arc::new(temp.path().join("events.jsonl")),
            cancels: Arc::new(Mutex::new(HashMap::new())),
        };
        load_records_into_state(&state).await.expect("load");
        let rec = state
            .records
            .lock()
            .await
            .get(&id)
            .cloned()
            .expect("record");
        assert_eq!(rec.status, TransferStatus::Queued);
        let head = state.queue.lock().await.pop().expect("queued item");
        assert_eq!(head.2, id);
    }

    #[tokio::test]
    async fn cancelled_transfer_not_requeued_on_restart() {
        let temp = tempdir().expect("tempdir");
        let id = Uuid::new_v4();
        let snapshot = vec![TransferRecord {
            transfer_id: id,
            source: "file:///tmp/a.bin".to_string(),
            destination: "/tmp/out".to_string(),
            priority: 2,
            status: TransferStatus::Cancelled,
            progress_pct: 0.0,
            throughput_mbps: 0.0,
            bytes_transferred: 0,
            bytes_total: 100,
            error: None,
            created_at_unix_ms: now_unix_ms(),
            updated_at_unix_ms: now_unix_ms(),
            attempts: 0,
        }];
        tokio::fs::write(
            temp.path().join("state.json"),
            serde_json::to_vec(&snapshot).expect("serialize"),
        )
        .await
        .expect("write snapshot");
        let state = AppState {
            cfg: SctConfig::default(),
            queue: Arc::new(Mutex::new(BinaryHeap::new())),
            records: Arc::new(Mutex::new(HashMap::new())),
            semaphore: Arc::new(Semaphore::new(1)),
            sequence: Arc::new(Mutex::new(0)),
            state_path: Arc::new(temp.path().join("state.json")),
            events_path: Arc::new(temp.path().join("events.jsonl")),
            cancels: Arc::new(Mutex::new(HashMap::new())),
        };
        load_records_into_state(&state).await.expect("load");
        assert!(state.queue.lock().await.pop().is_none());
        let rec = state
            .records
            .lock()
            .await
            .get(&id)
            .cloned()
            .expect("record");
        assert_eq!(rec.status, TransferStatus::Cancelled);
    }

    #[tokio::test]
    async fn priority_patch_requeues_and_runs_new_order() {
        let state = test_state();
        let app = build_router(state.clone());
        let id1 = Uuid::new_v4();
        let id2 = Uuid::new_v4();
        for (id, p) in [(id1, 8_u8), (id2, 5_u8)] {
            state.records.lock().await.insert(
                id,
                TransferRecord {
                    transfer_id: id,
                    source: "x".to_string(),
                    destination: "y".to_string(),
                    priority: p,
                    status: TransferStatus::Queued,
                    progress_pct: 0.0,
                    throughput_mbps: 0.0,
                    bytes_transferred: 0,
                    bytes_total: 1,
                    error: None,
                    created_at_unix_ms: now_unix_ms(),
                    updated_at_unix_ms: now_unix_ms(),
                    attempts: 0,
                },
            );
            enqueue_transfer(&state, id, p).await;
        }
        let req = Request::builder()
            .method(Method::PATCH)
            .uri(format!("/v1/transfer/{id1}"))
            .header("content-type", "application/json")
            .header("authorization", bearer())
            .body(Body::from(r#"{"priority":1}"#))
            .expect("patch req");
        let resp = app.oneshot(req).await.expect("patch resp");
        assert_eq!(resp.status(), StatusCode::NO_CONTENT);
        let first = state.queue.lock().await.pop().expect("q1");
        assert_eq!(first.2, id1);
    }

    #[tokio::test]
    async fn interrupted_receive_resume_with_state_files() {
        let temp = tempdir().expect("tempdir");
        std::env::set_var("HOME", temp.path());
        let data_dir = temp.path().join("data");
        let input_path = temp.path().join("payload.bin");
        let payload = b"abcdef0123456789";
        let mut in_file = tokio::fs::File::create(&input_path)
            .await
            .expect("create input");
        in_file.write_all(payload).await.expect("write input");
        in_file.flush().await.expect("flush");

        let std_listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind ephemeral");
        let port = std_listener.local_addr().expect("addr").port();
        drop(std_listener);

        let mut cfg = SctConfig::default();
        cfg.server.listen_port = port;
        cfg.server.output_base_dir = data_dir.to_string_lossy().to_string();
        let state = AppState {
            semaphore: Arc::new(Semaphore::new(1)),
            queue: Arc::new(Mutex::new(BinaryHeap::new())),
            records: Arc::new(Mutex::new(HashMap::new())),
            sequence: Arc::new(Mutex::new(0)),
            cfg,
            state_path: Arc::new(temp.path().join("state.json")),
            events_path: Arc::new(temp.path().join("events.jsonl")),
            cancels: Arc::new(Mutex::new(HashMap::new())),
        };
        let transfer_id = Uuid::new_v4();
        state.records.lock().await.insert(
            transfer_id,
            TransferRecord {
                transfer_id,
                source: "sct://remote/source".to_string(),
                destination: "incoming".to_string(),
                priority: 1,
                status: TransferStatus::Active,
                progress_pct: 0.0,
                throughput_mbps: 0.0,
                bytes_transferred: 0,
                bytes_total: payload.len() as u64,
                error: None,
                created_at_unix_ms: now_unix_ms(),
                updated_at_unix_ms: now_unix_ms(),
                attempts: 0,
            },
        );

        let out_dir = data_dir.join("incoming");
        tokio::fs::create_dir_all(&out_dir).await.expect("mkdir");
        let checksum = blake3::hash(payload);
        let mut id_hasher = blake3::Hasher::new();
        id_hasher.update(b"payload.bin");
        id_hasher.update(&(payload.len() as u64).to_le_bytes());
        id_hasher.update(checksum.as_bytes());
        let mut transfer = [0_u8; 16];
        transfer.copy_from_slice(&id_hasher.finalize().as_bytes()[..16]);
        let transfer_hex = transfer
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let part = out_dir.join(format!("payload.bin.{transfer_hex}.part"));
        let state_file = out_dir.join(format!("payload.bin.{transfer_hex}.state.json"));
        let mut part_file = tokio::fs::File::create(&part).await.expect("create part");
        part_file.write_all(&payload[..4]).await.expect("seed");
        part_file.set_len(payload.len() as u64).await.expect("len");
        part_file.flush().await.expect("flush part");
        drop(part_file);
        tokio::fs::write(&state_file, r#"{"received_chunks":[0]}"#)
            .await
            .expect("state file");

        let sender_task = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(120)).await;
            let endpoint = SctEndpoint::client(TransportConfig {
                bind_addr: "0.0.0.0:0".parse().expect("bind"),
                ..Default::default()
            })
            .expect("client endpoint");
            let server_name = format!("daemon-resume-{port}");
            let conn = endpoint
                .connect(SocketAddr::from(([127, 0, 0, 1], port)), &server_name)
                .await
                .expect("connect");
            let sender = FileSender::new(
                conn,
                SenderConfig {
                    chunk_size: 4,
                    progress_callback: None,
                    ..Default::default()
                },
            );
            sender.send(&input_path).await.expect("send");
        });

        run_transfer_job(&state, transfer_id)
            .await
            .expect("receive job");
        sender_task.await.expect("sender task");
        let final_path = out_dir.join("payload.bin");
        let bytes = tokio::fs::read(final_path).await.expect("read output");
        assert_eq!(bytes, payload);
        assert!(!state_file.exists());
    }

    #[tokio::test]
    async fn event_log_replay_restores_latest_state() {
        let temp = tempdir().expect("tempdir");
        let id = Uuid::new_v4();
        let events = vec![
            TransferEventRecord {
                ts_unix_ms: now_unix_ms(),
                transfer_id: id,
                kind: "submitted".to_string(),
                source: Some("file:///tmp/a.bin".to_string()),
                destination: Some("/tmp/out".to_string()),
                priority: Some(4),
                status: Some(TransferStatus::Queued),
                progress_pct: Some(0.0),
                throughput_mbps: Some(0.0),
                bytes_transferred: Some(0),
                bytes_total: Some(100),
                error: None,
            },
            TransferEventRecord {
                ts_unix_ms: now_unix_ms(),
                transfer_id: id,
                kind: "started".to_string(),
                source: None,
                destination: None,
                priority: None,
                status: Some(TransferStatus::Active),
                progress_pct: Some(35.0),
                throughput_mbps: Some(120.0),
                bytes_transferred: Some(35),
                bytes_total: Some(100),
                error: None,
            },
            TransferEventRecord {
                ts_unix_ms: now_unix_ms(),
                transfer_id: id,
                kind: "completed".to_string(),
                source: None,
                destination: None,
                priority: None,
                status: Some(TransferStatus::Completed),
                progress_pct: Some(100.0),
                throughput_mbps: Some(210.0),
                bytes_transferred: Some(100),
                bytes_total: Some(100),
                error: None,
            },
        ];
        let jsonl = events
            .into_iter()
            .map(|e| serde_json::to_string(&e).expect("ser"))
            .collect::<Vec<_>>()
            .join("\n");
        tokio::fs::write(temp.path().join("events.jsonl"), format!("{jsonl}\n"))
            .await
            .expect("write events");

        let state = AppState {
            cfg: SctConfig::default(),
            queue: Arc::new(Mutex::new(BinaryHeap::new())),
            records: Arc::new(Mutex::new(HashMap::new())),
            semaphore: Arc::new(Semaphore::new(1)),
            sequence: Arc::new(Mutex::new(0)),
            state_path: Arc::new(temp.path().join("state.json")),
            events_path: Arc::new(temp.path().join("events.jsonl")),
            cancels: Arc::new(Mutex::new(HashMap::new())),
        };
        load_records_into_state(&state).await.expect("load");
        let rec = state
            .records
            .lock()
            .await
            .get(&id)
            .cloned()
            .expect("record");
        assert_eq!(rec.status, TransferStatus::Completed);
        assert_eq!(rec.bytes_transferred, 100);
        assert_eq!(rec.progress_pct, 100.0);
    }

    async fn submit_push(app: Router, source: &StdPath, auth: Option<&str>) -> StatusCode {
        let body = serde_json::json!({
            "source": format!("file://{}", source.display()),
            "destination": "sct://127.0.0.1:9",
            "priority": 5
        });
        let mut req = Request::builder()
            .method(Method::POST)
            .uri("/v1/transfer")
            .header("content-type", "application/json");
        if let Some(auth) = auth {
            req = req.header("authorization", auth);
        }
        let req = req.body(Body::from(body.to_string())).expect("req");
        app.oneshot(req).await.expect("resp").status()
    }

    #[tokio::test]
    async fn push_without_valid_token_is_rejected_and_not_queued() {
        let file = StdPath::new("/etc/hostname");
        for auth in [
            None,
            Some("Bearer wrong"),
            Some("Bearer "),
            Some(TEST_TOKEN),
        ] {
            let state = test_state();
            let status = submit_push(build_router(state.clone()), file, auth).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{auth:?}");
            assert!(state.records.lock().await.is_empty());
            assert!(state.queue.lock().await.is_empty());
        }
        let status = submit_push(build_router(test_state()), file, Some(&bearer())).await;
        assert_eq!(status, StatusCode::ACCEPTED);
    }

    #[tokio::test]
    async fn api_stays_closed_when_no_token_is_configured() {
        let mut state = test_state();
        state.cfg.auth.api_token.clear();
        for auth in [None, Some("Bearer ")] {
            let app = build_router(state.clone());
            let status = submit_push(app, StdPath::new("/etc/hostname"), auth).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED);
        }
    }

    #[test]
    fn tokenless_start_needs_dev_flag_and_loopback() {
        let local: IpAddr = "127.0.0.1".parse().expect("ip");
        let any: IpAddr = "0.0.0.0".parse().expect("ip");
        assert!(check_api_access(true, false, any).is_ok());
        assert!(check_api_access(false, true, local).is_ok());
        assert!(check_api_access(false, false, local).is_err());
        assert!(check_api_access(false, true, any).is_err());

        let args = |a: &[&str]| parse_dev_flag(a.iter().map(|s| s.to_string()));
        assert!(!args(&[]).expect("none"));
        assert!(args(&["--dev"]).expect("dev"));
        assert!(args(&["--dve"]).is_err());
        // The config file cannot switch dev mode on.
        let raw = format!("dev_mode = true\n{}", include_str!("../../../sct.toml"));
        assert!(!toml::from_str::<SctConfig>(&raw).is_ok_and(|c| c.dev_mode));
    }

    #[tokio::test]
    async fn dev_mode_opens_the_api_for_local_callers_only() {
        async fn list(state: &AppState, host: &str) -> StatusCode {
            let req = Request::builder()
                .uri("/v1/transfers")
                .header("host", host)
                .body(Body::empty())
                .expect("req");
            let resp = build_router(state.clone()).oneshot(req).await;
            resp.expect("resp").status()
        }
        let mut state = test_state();
        state.cfg.dev_mode = true;
        // A configured token stays mandatory, even with --dev.
        assert_eq!(list(&state, "localhost").await, StatusCode::UNAUTHORIZED);

        state.cfg.auth.api_token.clear();
        for host in ["localhost:7273", "127.0.0.1:7273", "[::1]:7273"] {
            assert_eq!(list(&state, host).await, StatusCode::OK, "{host}");
        }
        for host in ["evil.example:7273", "localhost.evil.example", "10.0.0.5"] {
            assert_eq!(list(&state, host).await, StatusCode::UNAUTHORIZED, "{host}");
        }
    }

    #[test]
    fn http_listeners_default_to_loopback() {
        assert!(SctConfig::default().server.http_bind.is_loopback());
        let shipped: SctConfig = toml::from_str(include_str!("../../../sct.toml")).expect("toml");
        assert!(shipped.server.http_bind.is_loopback());
    }

    #[test]
    fn invalid_config_is_an_error_but_missing_config_is_not() {
        let temp = tempdir().expect("tempdir");
        let path = temp.path().join("sct.toml");
        let path = path.to_str().expect("utf8");
        assert!(load_config(path).is_ok());
        std::fs::write(path, "[server]\nlisten_port = \"oops\"").expect("write");
        assert!(load_config(path).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn source_is_jailed_including_symlinks() {
        let temp = tempdir().expect("tempdir");
        let base = temp.path().join("outgoing");
        std::fs::create_dir(&base).expect("mkdir");
        let secret = temp.path().join("secret");
        std::fs::write(&secret, b"s").expect("secret");
        std::fs::write(base.join("ok.bin"), b"o").expect("ok");
        std::os::unix::fs::symlink(&secret, base.join("link")).expect("symlink");
        let mut cfg = SctConfig::default();
        cfg.server.source_base_dir = base.to_string_lossy().to_string();

        let ok = base.join("ok.bin");
        let canon = std::fs::canonicalize(&ok).expect("canon");
        for source in [
            "ok.bin".to_string(),
            ok.display().to_string(),
            format!("file://{}", ok.display()),
        ] {
            assert_eq!(resolve_source(&cfg, &source).expect("inside"), canon);
        }
        for source in [
            secret.display().to_string(),
            format!("file://{}", secret.display()),
            "../secret".to_string(),
            "link".to_string(),
            "missing".to_string(),
            "http://example.org/x".to_string(),
        ] {
            assert!(resolve_source(&cfg, &source).is_err(), "{source}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn destination_symlinks_cannot_escape() {
        use std::os::unix::fs::symlink;
        let temp = tempdir().expect("tempdir");
        let base = temp.path().join("incoming");
        let outside = temp.path().join("outside");
        std::fs::create_dir_all(base.join("real")).expect("mkdir");
        std::fs::create_dir(&outside).expect("mkdir");
        symlink(&outside, base.join("out")).expect("symlink");
        symlink(outside.join("new"), base.join("dangling")).expect("symlink");
        symlink(base.join("real"), base.join("inner")).expect("symlink");
        symlink(outside.join("f"), base.join("real/src.bin")).expect("symlink");
        let mut cfg = SctConfig::default();
        cfg.server.output_base_dir = base.to_string_lossy().to_string();
        let src = StdPath::new("src.bin");

        for bad in ["out", "out/x", "out/a/b", "dangling", "real/", "../x"] {
            assert!(resolve_destination(&cfg, bad, src).is_err(), "{bad}");
        }
        for good in ["new/deep/file", "inner/other", "real/other"] {
            assert!(resolve_destination(&cfg, good, src).is_ok(), "{good}");
        }
    }
}
