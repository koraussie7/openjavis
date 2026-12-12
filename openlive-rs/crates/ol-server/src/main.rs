// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! ol-server — Node(hono) 라우트의 Rust 대체 골격 (P1).
//!
//! 목표: UI 가 바라보는 응답 형태를 **골든 데이터와 동일**하게 제공한다.
//! 이 단계에서는 저장소/모델 호출을 아직 하지 않고, 계약(스키마)만 확정한다.
mod remote_client;
mod routes_contract;
mod routes_voice;

use axum::{
    extract::{ws::{Message, WebSocket, WebSocketUpgrade}, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use ol_core::{AgentInfo, FlowConfig, Health, Provider, Settings};
use ol_acp::{AcpClient, AcpCommand, AcpRunner};
use ol_remote::RemoteHost;
use ol_live::{LiveSession, EchoRunner, upgrade_allowed, parse_client_msg, encode};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use tower_http::cors::CorsLayer;

// 8899: the web's /api/remote proxy (apps/web/src/app/api/remote/_proxy.ts) points
// here. 8787 collides with the Node agent's default AGENT_PORT, so the Rust server
// could never bind while the agent was up.
pub const DEFAULT_PORT: u16 = 8899;

/// P1 단계의 상태: 고정 스냅샷(P2 에서 실데이터로 교체).
#[derive(Clone)]
pub struct AppState {
    pub health: Health,
    pub providers: Vec<Provider>,
    pub settings: Settings,
    pub agents: Vec<AgentInfo>,
    pub flow: FlowConfig,
    pub voice_engines: Value,
    pub remote: std::sync::Arc<RemoteHost>,
    /// 원격 TTS(GPU 서버) — `REMOTE_TTS_URL` 이 있을 때만 Some.
    pub remote_tts: Option<std::sync::Arc<crate::remote_client::RemoteTts>>,
}

impl AppState {
    /// 계약 확정용 기본값 — 필드 존재/타입을 UI 와 맞춘다.
    /// 계약 기본값 — **golden/*.json 을 그대로 읽는다**.
    ///
    /// 이전에는 여기서 anthropic 하나짜리 목록을 손으로 적었는데, 그 값이 실제
    /// UI 응답(golden)과 어긋나 있었다(UI: openrouter, 여기: anthropic).
    /// 계약의 진본은 golden 이므로 복사본을 두지 않고 그대로 파싱한다.
    /// golden 파일은 컴파일 시점에 include_str! 로 박히므로 런타임 파일 의존은 없다.
    pub fn contract_default() -> Self {
        fn golden<T: serde::de::DeserializeOwned>(name: &str) -> T {
            let raw = match name {
                "health.json" => include_str!("../../../golden/health.json"),
                "providers.json" => include_str!("../../../golden/providers.json"),
                "settings.json" => include_str!("../../../golden/settings.json"),
                "agents.json" => include_str!("../../../golden/agents.json"),
                "flow_config.json" => include_str!("../../../golden/flow_config.json"),
                "voice_engines.json" => include_str!("../../../golden/voice_engines.json"),
                other => panic!("unknown golden {other}"),
            };
            serde_json::from_str(raw)
                .unwrap_or_else(|e| panic!("golden/{name} 가 스키마와 맞지 않는다: {e}"))
        }
        Self {
            health: golden("health.json"),
            providers: golden("providers.json"),
            settings: golden("settings.json"),
            agents: golden("agents.json"),
            flow: golden("flow_config.json"),
            voice_engines: golden("voice_engines.json"),
            remote: std::sync::Arc::new(RemoteHost::new()),
            // REMOTE_TTS_URL 이 설정된 경우에만 원격 백엔드가 활성화된다.
            remote_tts: crate::remote_client::RemoteTts::from_env()
                .ok()
                .flatten()
                .map(std::sync::Arc::new),
        }
    }
}

async fn health() -> Json<Health> {
    Json(Health { ok: true })
}
/// 공개(/rust/health)용 — 이 응답이 오면 요청이 TS 앱이 아니라 **Rust 서버**에 닿은 것이다.
async fn health_public() -> Json<Value> {
    Json(serde_json::json!({
        "ok": true,
        "server": "ol-server (rust)",
        "crate": env!("CARGO_PKG_NAME"),
        "version": env!("CARGO_PKG_VERSION"),
        "routes": ["/rust/health", "/rust/api/*", "/rust/live"],
    }))
}

async fn providers(State(s): State<Arc<AppState>>) -> Json<Vec<Provider>> {
    Json(s.providers.clone())
}

async fn settings(State(s): State<Arc<AppState>>) -> Json<Settings> {
    Json(s.settings.clone())
}

async fn agents(State(s): State<Arc<AppState>>) -> Json<Vec<AgentInfo>> {
    Json(s.agents.clone())
}

async fn flow_config(State(s): State<Arc<AppState>>) -> Json<FlowConfig> {
    Json(s.flow.clone())
}

async fn voice_engines(State(s): State<Arc<AppState>>) -> Json<Value> {
    Json(s.voice_engines.clone())
}

// ── TTS/STT fallback 사다리 (issues/opencrabs-moltis-integration.md §2-1) ──────
// 규칙은 순수 함수(ol-voice)에 있고, 여기서는 골든 카탈로그를 읽어 필터만 적용한다.
#[derive(serde::Deserialize)]
struct VoiceChainBody {
    /// `tts` | `stt`
    kind: Option<String>,
    /// 지금 쓰려는 엔진 (없으면 기본 사다리의 첫 항목)
    primary: Option<String>,
    /// 사용자 지정 순서. 비면 기본 우선순위.
    preferred: Option<Vec<String>>,
    /// 카탈로그에 없는 엔진을 거부할지 (기본 false = 허용: zipvoice 등 하위호환)
    strict: Option<bool>,
}

async fn voice_chain(State(s): State<Arc<AppState>>, body: Option<Json<VoiceChainBody>>) -> Json<Value> {
    use ol_voice::{Catalog, CatalogExt, EngineKind};
    let body = body.map(|Json(b)| b).unwrap_or(VoiceChainBody {
        kind: None,
        primary: None,
        preferred: None,
        strict: None,
    });
    let catalog: Catalog = match serde_json::from_value(s.voice_engines.clone()) {
        Ok(c) => c,
        Err(e) => {
            return Json(json!({"ok": false, "error": format!("카탈로그 해석 실패: {e}")}));
        }
    };
    let kind = match body.kind.as_deref() {
        Some("stt") | Some("asr") => EngineKind::Asr,
        _ => EngineKind::Tts,
    };
    let is_usable = ol_voice::usable_in(&catalog, kind, body.strict.unwrap_or(false));
    let preferred = body.preferred.as_deref();
    let primary = body.primary.clone().unwrap_or_else(|| {
        match kind {
            EngineKind::Asr => ol_voice::DEFAULT_STT_CHAIN[0].to_string(),
            _ => ol_voice::DEFAULT_TTS_CHAIN[0].to_string(),
        }
    });
    let chain = match kind {
        EngineKind::Asr => ol_voice::resolve_stt_chain(&primary, preferred, is_usable),
        _ => ol_voice::resolve_tts_chain(&primary, preferred, is_usable),
    };
    // 각 항목이 카탈로그에 있는지, 설치/실행 가능한지 함께 알려준다(UI 가 회색 처리용으로 쓴다).
    let items: Vec<Value> = chain
        .iter()
        .map(|id| {
            let found = catalog.find(id);
            json!({
                "id": id,
                "inCatalog": found.is_some(),
                "ready": catalog.is_ready(id),
                "family": found.map(|(f, _)| f.family.clone()),
            })
        })
        .collect();
    Json(json!({
        "ok": true,
        "kind": match kind { EngineKind::Asr => "asr", _ => "tts" },
        "primary": primary,
        "chain": chain,
        "items": items,
        "empty": chain.is_empty(),
    }))
}

// ── 원격 지원(Slipstream) ───────────────────────────────
// MIT: slipstream 을 **프로세스로 실행**할 뿐 링크하지 않는다.
async fn remote_state(State(s): State<Arc<AppState>>) -> Json<ol_remote::RemoteState> {
    Json(s.remote.state().await)
}

// ─────────────────────────────────────────────────────────────────────────────
// ACP 에이전트 (ol-acp)
//
// moltis / codex / claude 는 모두 같은 ACP(JSON-RPC 2.0 over stdio)를 말한다.
// 엔진별 프로토콜 코드가 아니라 "어떤 프로그램을 띄우는가"만 다르다.
// ─────────────────────────────────────────────────────────────────────────────
fn acp_engine_defs() -> Vec<(&'static str, &'static str, &'static str, Vec<&'static str>)> {
    vec![
        ("moltis", "Moltis", "moltis", vec!["acp"]),
        ("codex", "Codex (ACP)", "codex-acp", vec![]),
        ("claude-code", "Claude Code (ACP)", "claude-agent-acp", vec![]),
    ]
}

/// 실행 파일의 **절대경로**를 찾는다. launchd 아래에서는 PATH 가 좁아
/// `Command::new("moltis")` 가 ENOENT 로 실패한다(설치는 돼 있는데 spawn 이 안 되는 이유).
/// 그래서 PATH 조회로 끝내지 않고 절대경로를 돌려준다.
fn resolve_program(program: &str) -> Option<String> {
    if program.contains('/') {
        return std::path::Path::new(program).is_file().then(|| program.to_string());
    }
    let mut dirs: Vec<std::path::PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    let home = std::env::var("HOME").unwrap_or_default();
    for d in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        dirs.push(std::path::PathBuf::from(d));
    }
    dirs.push(std::path::PathBuf::from(format!("{home}/.local/bin")));
    dirs.push(std::path::PathBuf::from(format!("{home}/.cargo/bin")));
    dirs.into_iter()
        .map(|d| d.join(program))
        .find(|p| p.is_file())
        .map(|p| p.display().to_string())
}

fn program_available(program: &str) -> bool {
    resolve_program(program).is_some()
}

#[allow(dead_code)]
fn program_available_legacy(program: &str) -> bool {
    if program.contains('/') {
        return std::path::Path::new(program).is_file();
    }
    if std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(program).is_file()))
        .unwrap_or(false)
    {
        return true;
    }
    let home = std::env::var("HOME").unwrap_or_default();
    ["/opt/homebrew/bin", "/usr/local/bin"]
        .iter()
        .map(|d| format!("{d}/{program}"))
        .chain([format!("{home}/.local/bin/{program}")])
        .any(|p| std::path::Path::new(&p).is_file())
}

/// ACP 를 말하는 엔진 목록 + 설치 여부.
async fn acp_engines() -> Json<Value> {
    let engines: Vec<Value> = acp_engine_defs()
        .into_iter()
        .map(|(id, name, program, args)| {
            json!({
                "id": id,
                "name": name,
                "program": program,
                "args": args,
                "installed": program_available(program),
            })
        })
        .collect();
    Json(json!({ "engines": engines, "protocol": "acp/1" }))
}

#[derive(Deserialize)]
struct AcpProbeBody {
    engine: String,
    #[serde(default)]
    cwd: Option<String>,
}

/// 엔진 하나로 ACP 핸드셰이크만 해본다: spawn -> initialize -> session/new -> 종료.
/// 모델을 부르지 않으므로 과금이 발생하지 않는다.
async fn acp_probe(Json(body): Json<AcpProbeBody>) -> Response {
    let Some((_, name, program, args)) = acp_engine_defs().into_iter().find(|d| d.0 == body.engine) else {
        return (StatusCode::BAD_REQUEST, "unknown engine").into_response();
    };
    if !program_available(program) {
        return Json(json!({
            "ok": false, "engine": body.engine, "name": name,
            "error": format!("{program} 를 찾을 수 없다"),
        }))
        .into_response();
    }
    let Some(resolved) = resolve_program(program) else {
        return Json(json!({
            "ok": false, "engine": body.engine, "name": name,
            "error": format!("{program} 를 찾을 수 없다"),
        }))
        .into_response();
    };
    let cmd = AcpCommand::new(&resolved, args.into_iter().map(String::from).collect());
    let cwd = body.cwd.unwrap_or_else(|| {
        std::env::current_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| ".".into())
    });
    let t0 = std::time::Instant::now();
    match AcpClient::spawn(&cmd).await {
        Ok(mut c) => match c.handshake_full(&cwd).await {
            Ok(h) => {
                // §3-1: initialize 응답을 버리지 않고 UI 가 바로 쓸 수 있는 형태로 노출한다.
                let badge = h.caps.badge();
                let caps = serde_json::to_value(&h.caps).unwrap_or(serde_json::Value::Null);
                Json(json!({
                    "ok": true, "engine": body.engine, "name": name,
                    "sessionId": h.session_id, "ms": t0.elapsed().as_millis() as u64,
                    "badge": badge, "capabilities": caps,
                    "agentInfo": caps.get("agentInfo").cloned().unwrap_or(serde_json::Value::Null),
                }))
                .into_response()
            }
            Err(e) => Json(json!({
                "ok": false, "engine": body.engine, "name": name,
                "error": format!("handshake 실패: {e}"),
            }))
            .into_response(),
        },
        Err(e) => Json(json!({
            "ok": false, "engine": body.engine, "name": name,
            "error": format!("spawn 실패: {e}"),
        }))
        .into_response(),
    }
}

async fn remote_info(State(s): State<Arc<AppState>>) -> impl IntoResponse {
    match s.remote.info().await {
        Ok(st) => (StatusCode::OK, Json(st)).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": e}))).into_response(),
    }
}

async fn remote_start(State(s): State<Arc<AppState>>) -> impl IntoResponse {
    match s.remote.start().await {
        Ok(st) => (StatusCode::OK, Json(st)).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": e}))).into_response(),
    }
}

async fn remote_stop(State(s): State<Arc<AppState>>) -> Json<ol_remote::RemoteState> {
    Json(s.remote.stop().await)
}

/// 접속(technician) 요청 본문. `id` 는 9자리 숫자, `password` 는 상대가 알려준 1회용 값.
#[derive(serde::Deserialize)]
struct JoinBody {
    id: String,
    #[serde(default)]
    password: Option<String>,
    /// 기본 180초 — slipstream 이 이 시간 후 스스로 끝낸다.
    #[serde(default = "default_seconds")]
    seconds: Option<u32>,
    /// "gui" = 화면이 보이는 실제 원격 제어(기본), "headless" = 통계만.
    #[serde(default)]
    mode: ol_remote::ConnectMode,
}
fn default_seconds() -> Option<u32> { Some(180) }

async fn remote_join(State(s): State<Arc<AppState>>, Json(body): Json<JoinBody>) -> impl IntoResponse {
    match s.remote.join(&body.id, body.password.as_deref(), body.seconds.unwrap_or(180), body.mode).await {
        Ok(st) => (StatusCode::OK, Json(st)).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": e}))).into_response(),
    }
}

async fn remote_leave(State(s): State<Arc<AppState>>) -> Json<ol_remote::RemoteState> {
    Json(s.remote.leave().await)
}

/// `/live?token=…&chat=…&device=1` — Node `live/ws.ts` 등가물.
/// 게이트: MOLTIS/OPENLIVE_SECRET 가 있으면 토큰 필수, 없으면 로컬 오리진만.
async fn live_ws(
    State(_s): State<Arc<AppState>>,
    ws: WebSocketUpgrade,
    headers: axum::http::HeaderMap,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    live_ws_with(ws, headers, q, None)
}

/// 공개 경유(/rust/live) — **도메인 호스트**에서 온 브라우저도 받는다.
///
/// ol-live 의 `upgrade_allowed` 는 로컬 개발 기준으로 localhost 계열만 허용한다.
/// 공개 엔드포인트는 그대로 쓰면 403 이므로, 허용 호스트를 `OPENLIVE_PUBLIC_ORIGINS`
/// (쉼표 구분, 예: `openjavis.privseai.com`)로 명시적으로 넓힌다. 비어 있으면
/// 공개 Origin 은 거부되고 localhost 만 통과한다(기본값 = 안전한 쪽).
fn live_ws_with(
    ws: WebSocketUpgrade,
    headers: axum::http::HeaderMap,
    q: std::collections::HashMap<String, String>,
    allowed_origin: Option<&str>,
) -> axum::response::Response {
    let secret = std::env::var("OPENLIVE_SECRET").unwrap_or_default();
    let hdr_secret = headers.get("x-openlive-secret").and_then(|v| v.to_str().ok());
    let origin = headers.get("origin").and_then(|v| v.to_str().ok());
    let public_host_ok = match (allowed_origin, origin) {
        (Some(_), Some(o)) => origin_host_in_env(o),
        _ => false,
    };
    if !public_host_ok
        && !upgrade_allowed(&secret, hdr_secret, q.get("token").map(String::as_str), origin)
    {
        return (StatusCode::FORBIDDEN, "forbidden").into_response();
    }
    let chat_id = q.get("chat").cloned().unwrap_or_default();
    let device = q.get("device").map(String::as_str) == Some("1");
    ws.on_upgrade(move |socket| live_loop(socket, chat_id, device))
}

/// `OPENLIVE_PUBLIC_ORIGINS` 에 나열된 호스트와 Origin 의 호스트를 비교한다.
fn origin_host_in_env(origin: &str) -> bool {
    let host = match origin.split("://").nth(1).and_then(|r| r.split('/').next()) {
        Some(h) => h.split(':').next().unwrap_or(h),
        None => return false,
    };
    std::env::var("OPENLIVE_PUBLIC_ORIGINS")
        .map(|list| list.split(',').map(str::trim).any(|h| !h.is_empty() && h.eq_ignore_ascii_case(host)))
        .unwrap_or(false)
}

/// 공개 경유 WS — 핸들러 이름은 라우트 표에서 읽기 쉽게 따로 둔다.
async fn live_ws_public(
    ws: WebSocketUpgrade,
    headers: axum::http::HeaderMap,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    live_ws_with(ws, headers, q, Some("public"))
}

async fn live_loop(mut socket: WebSocket, chat_id: String, device: bool) {
    // OJ_ACP=1 이면 실제 ACP 에이전트(moltis)로 턴을 돌린다. 기본은 계약 검증용 Echo.
    let runner: Box<dyn ol_live::TurnRunner> = if std::env::var("OJ_ACP").as_deref() == Ok("1") {
        let cmd = match std::env::var("OJ_ACP_CMD").as_deref() {
            Ok(spec) if !spec.is_empty() => {
                let mut it = spec.split_whitespace();
                let prog = it.next().unwrap_or("moltis").to_string();
                AcpCommand::new(prog, it.map(String::from).collect())
            }
            _ => AcpCommand::moltis(),
        };
        let cwd = std::env::var("OJ_ACP_CWD").unwrap_or_else(|_| "/tmp".into());
        Box::new(AcpRunner::new(cmd, cwd))
    } else {
        Box::new(EchoRunner)
    };
    let mut session = LiveSession::new(chat_id, device, runner);
    while let Some(Ok(msg)) = socket.recv().await {
        match msg {
            Message::Text(txt) => {
                let parsed = parse_client_msg(&txt);
                for out in session.handle(parsed) {
                    if socket.send(Message::Text(encode(&out))).await.is_err() { return; }
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }
}

/// 아직 이식되지 않은 경로는 **명시적 501** — 조용히 404/빈 응답을 주지 않는다.
/// 미구현 라우트 — E1 계약(`ol_core::pending::NotImplemented`) 형태를 그대로 쓴다.
///
/// 이전에는 `{"error":"not_ported_yet","phase":"P2"}` 였는데, 계약 이름(`not_implemented`)과
/// 달라 E2 가 프록시 분기할 때 구분이 안 됐다. `owner`/`golden` 을 실어 **누가 무엇을
/// 만들어야 하는지** 응답만 보고 알 수 있게 한다(PLAN §3).
async fn not_yet_ported(req: axum::extract::Request) -> impl IntoResponse {
    let path = req.uri().path().to_string();
    let owner = if path.contains("/voice") || path.contains("/skills") || path.contains("/connectors") {
        "E4"
    } else if path.contains("/agents") || path.contains("/live") {
        "E3"
    } else {
        "E2"
    };
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(serde_json::json!({
            "error": "not_implemented",
            "contract": "unknown",
            "owner": owner,
            "golden": format!("golden/api/{}", path.trim_start_matches('/').replace('/', "_")),
            "path": path,
        })),
    )
}

/// 최대 요청 본문 — 60초 f32 모노(3.84MB) + 여유.
/// `/voice/stt` 가 이보다 크면 핸들러에서 413 을 낸다(Node 와 동일 문구).
pub const STT_MAX_BODY_BYTES: usize = 60 * 16_000 * 4 + 64 * 1024;

pub fn app(state: AppState) -> Router {
    let s = Arc::new(state);
    Router::new()
        .route("/health", get(health))
        // UI 는 :3000/api/* 로 호출하고 프록시가 여기로 넘긴다. 두 형태 모두 받는다.
        .route("/api/providers", get(providers))
        .route("/api/settings", get(settings))
        .route("/api/agents", get(agents))
        .route("/api/flow/config", get(flow_config))
        .route("/api/voice/engines", get(voice_engines))
        .route("/api/voice/chain", post(voice_chain))
        .route("/live", get(live_ws))
        .route("/api/remote/state", get(remote_state))
        .route("/api/remote/info", get(remote_info))
        .route("/api/remote/start", axum::routing::post(remote_start))
        .route("/api/remote/stop", axum::routing::post(remote_stop))
        .route("/api/remote/join", axum::routing::post(remote_join))
        .route("/api/remote/leave", axum::routing::post(remote_leave))
        .route("/providers", get(providers))
        .route("/settings", get(settings))
        .route("/agents", get(agents))
        .route("/flow/config", get(flow_config))
        .route("/voice/engines", get(voice_engines))
        .route("/voice/chain", post(voice_chain))
        // ── 공개 경유(openjavis.privseai.com/rust/*) 전용 프리픽스 ──────────────
        // Cloudflare Tunnel 은 호스트 단위로만 업스트림을 고른다. 그래서 TS 앱(:3000)과
        // 같은 호스트를 공유하려면 경로 접두사가 필요하다. `/rust` 접두사만 이 서버가
        // 받고, 나머지 경로는 전부 :3000 의 Next 앱이 처리한다.
        // (Tunnel 설정: ~/.cloudflared/config.yml 의 path 규칙 참고)
        .route("/rust/health", get(health_public))
        .route("/rust/api/providers", get(providers))
        .route("/rust/api/settings", get(settings))
        .route("/rust/api/agents", get(agents))
        .route("/rust/api/flow/config", get(flow_config))
        .route("/rust/api/voice/engines", get(voice_engines))
        .route("/rust/api/voice/chain", post(voice_chain))
        .route("/rust/api/voice/chain", axum::routing::get(voice_chain))
        .route("/rust/api/remote/state", get(remote_state))
        .route("/rust/api/remote/info", get(remote_info))
        // ── 원격 제어 명령 (TS 앱의 /api/remote/* 프록시가 호출한다) ─────────────
        // UI: apps/web/src/components/settings/RemoteSettings.tsx
        // 프록시: apps/web/src/app/api/remote/{start,stop,join,leave}/route.ts
        .route("/rust/api/remote/start", post(remote_start))
        .route("/rust/api/remote/stop", post(remote_stop))
        .route("/rust/api/remote/join", post(remote_join))
        .route("/rust/api/remote/leave", post(remote_leave))
        // ── ACP 에이전트 (ol-acp) — moltis / codex / claude ────────────────────
        // 설정 › Rust backend 탭의 "ACP 에이전트" 섹션과 대응한다.
        .route("/rust/api/acp/engines", get(acp_engines))
        .route("/rust/api/acp/probe", post(acp_probe))
        // ── 조회 계약 라우트 14종 (routes_contract.rs) ────────────────────────
        // golden/api/*.json 실측 스냅샷을 그대로 재생한다. 동적 값은 TODO 표시됨.
        //
        // ★ Node 호환 경로(접두사 없음)가 **반드시** 함께 있어야 한다.
        //   `apps/web/src/app/api/**` 가 `${AGENT}/voice/profiles` 처럼 호출하고
        //   `AGENT` 에 에이전트 주소를 넣기 때문이다. `/rust/api/` 만 있으면
        //   Next 프록시가 501 을 받는다(실측으로 확인).
        // /voice/tts · /stt · /models — E4 engine 연동 (routes_voice.rs).
        // 접두사 없는 Node 호환 경로와 /rust/api 둘 다 등록한다(WP2.1 규칙).
        .route("/voice/tts", post(routes_voice::tts))
        .route("/voice/stt", post(routes_voice::stt))
        .route("/voice/models", get(routes_voice::models))
        .route("/rust/api/voice/tts", post(routes_voice::tts))
        .route("/rust/api/voice/stt", post(routes_voice::stt))
        .route("/rust/api/voice/models", get(routes_voice::models))
        .route("/voice/profiles", get(routes_contract::voice_profiles))
        .route("/voice/perf", get(routes_contract::voice_perf))
        .route("/voice/addressee", get(routes_contract::voice_addressee))
        .route("/voice/voiceprint", get(routes_contract::voice_voiceprint))
        .route("/voice/jev/status", get(routes_contract::voice_jev_status))
        .route("/agents/models", get(routes_contract::agents_models))
        .route("/agents/sessions", get(routes_contract::agents_sessions))
        .route("/connectors", get(routes_contract::connectors))
        .route("/skills", get(routes_contract::skills))
        .route("/capabilities", get(routes_contract::capabilities))
        .route("/edits", get(routes_contract::edits))
        .route("/memory", get(routes_contract::memory))
        .route("/computer/permissions", get(routes_contract::computer_permissions))
        .route("/reminders", get(routes_contract::reminders))
        .route("/rust/api/voice/profiles", get(routes_contract::voice_profiles))
        .route("/rust/api/voice/perf", get(routes_contract::voice_perf))
        .route("/rust/api/voice/addressee", get(routes_contract::voice_addressee))
        .route("/rust/api/voice/voiceprint", get(routes_contract::voice_voiceprint))
        .route("/rust/api/voice/jev/status", get(routes_contract::voice_jev_status))
        .route("/rust/api/agents/models", get(routes_contract::agents_models))
        .route("/rust/api/agents/sessions", get(routes_contract::agents_sessions))
        .route("/rust/api/connectors", get(routes_contract::connectors))
        .route("/rust/api/skills", get(routes_contract::skills))
        .route("/rust/api/capabilities", get(routes_contract::capabilities))
        .route("/rust/api/edits", get(routes_contract::edits))
        .route("/rust/api/memory", get(routes_contract::memory))
        .route("/rust/api/computer/permissions", get(routes_contract::computer_permissions))
        .route("/rust/api/reminders", get(routes_contract::reminders))
        .route("/rust/live", get(live_ws_public))
        .fallback(not_yet_ported)
        .layer(CorsLayer::permissive())
        // ★ 본문 한도 상향 — axum 기본 2MB 로는 /voice/stt 의 60초 f32(3.84MB)가
        //   핸들러에 도달하지 못하고 axum 기본 문구로 413 이 난다.
        //   .layer 는 **앞에 정의된 route 에만** 적용되므로 체인 맨 끝에 둔다.
        .layer(axum::extract::DefaultBodyLimit::max(STT_MAX_BODY_BYTES))
        .with_state(s)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(DEFAULT_PORT);
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!("ol-server (rust) on http://{addr}");
    axum::serve(listener, app(AppState::contract_default())).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    async fn body_json(app: Router, path: &str) -> (StatusCode, Value) {
        let res = app.oneshot(Request::get(path).body(Body::empty()).unwrap()).await.unwrap();
        let status = res.status();
        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    #[tokio::test]
    async fn health_ok() {
        let (st, v) = body_json(app(AppState::contract_default()), "/health").await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(v, serde_json::json!({ "ok": true }));
    }

    #[tokio::test]
    async fn settings_has_ui_fields() {
        let (st, v) = body_json(app(AppState::contract_default()), "/api/settings").await;
        assert_eq!(st, StatusCode::OK);
        for k in ["liveEffort", "liveProviderId", "liveModel", "defaultAgent"] {
            assert!(v.get(k).is_some(), "missing {k}");
        }
    }

    #[tokio::test]
    async fn providers_shape_matches_contract() {
        let (st, v) = body_json(app(AppState::contract_default()), "/api/providers").await;
        assert_eq!(st, StatusCode::OK);
        let arr = v.as_array().unwrap();
        for k in ["id", "name", "kind", "keyLast4", "hasKey", "isDefault"] {
            assert!(arr[0].get(k).is_some(), "missing {k}");
        }
    }

    #[tokio::test]
    async fn agents_include_codex_and_claude() {
        // 계약(golden/agents.json)의 id 는 "claude-code" 다. 여기서 "claude" 를
        // 기대하던 시절이 있었는데, 그건 hand-written 기본값 기준이었다.
        let (_, v) = body_json(app(AppState::contract_default()), "/api/agents").await;
        let ids: Vec<_> = v.as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap().to_string()).collect();
        assert!(ids.contains(&"codex".to_string()), "agents: {ids:?}");
        assert!(ids.contains(&"claude-code".to_string()), "agents: {ids:?}");
    }

    #[tokio::test]
    async fn acp_engines_list_moltis() {
        // moltis 는 ol-acp 의 기본 엔진이다. UI 가 이 목록으로 엔진을 고른다.
        let (_, v) = body_json(app(AppState::contract_default()), "/rust/api/acp/engines").await;
        let ids: Vec<_> = v["engines"].as_array().unwrap().iter().map(|e| e["id"].as_str().unwrap().to_string()).collect();
        assert!(ids.contains(&"moltis".to_string()), "engines: {ids:?}");
        assert_eq!(v["protocol"], "acp/1");
    }

    #[tokio::test]
    async fn acp_probe_rejects_unknown_engine() {
        let req = Request::builder().method("POST").uri("/rust/api/acp/probe")
            .header("content-type", "application/json")
            .body(Body::from(r#"{"engine":"nope"}"#)).unwrap();
        let res = app(AppState::contract_default()).oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn providers_match_the_golden_contract() {
        // 회귀 방지: /api/providers 가 golden/providers.json 과 같은 kind 를 내야 한다.
        // 예전에는 기본값이 anthropic 하드코딩이라 실제 UI(openrouter)와 어긋났다.
        let (_, v) = body_json(app(AppState::contract_default()), "/api/providers").await;
        let kinds: Vec<_> = v.as_array().unwrap().iter().map(|p| p["kind"].as_str().unwrap().to_string()).collect();
        let golden: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../../../golden/providers.json")).unwrap();
        let expected: Vec<String> = golden.iter().map(|p| p["kind"].as_str().unwrap().to_string()).collect();
        assert_eq!(kinds, expected);
    }

    /// 미구현 라우트는 조용히 404 가 아니라 **501 + 자기설명 본문**을 내야 한다.
    ///
    /// E1 계약(`ol_core::pending::NotImplemented`)의 필드 이름을 따른다:
    /// `error=not_implemented`, `owner`, `golden`, `path`.
    /// (이전 이름은 `not_ported_yet` 이었는데 계약과 달라 E2 프록시가 구분하지 못했다.)
    #[tokio::test]
    async fn unported_is_501_not_silent() {
        let (st, v) = body_json(app(AppState::contract_default()), "/api/chats/x").await;
        assert_eq!(st, StatusCode::NOT_IMPLEMENTED);
        assert_eq!(v["error"], "not_implemented");
        // 응답만 보고 "누가 무엇을 만들어야 하는지" 알 수 있어야 한다(PLAN §3).
        assert_eq!(v["owner"], "E2");
        assert!(v["golden"].as_str().unwrap().starts_with("golden/api/"));
        assert_eq!(v["path"], "/api/chats/x");
    }

    /// ★ Node 호환 경로가 **이중 등록**되어야 한다.
    ///
    /// `apps/web/src/app/api/**` 는 `${AGENT}/memory` 처럼 접두사 없이 호출한다.
    /// `/rust/api/memory` 만 있으면 Next 프록시가 501 을 받는다(실측).
    #[tokio::test]
    async fn node_compat_paths_are_alias_of_rust_api() {
        for (compat, rust) in [
            ("/memory", "/rust/api/memory"),
            ("/skills", "/rust/api/skills"),
            ("/capabilities", "/rust/api/capabilities"),
            ("/connectors", "/rust/api/connectors"),
            ("/edits", "/rust/api/edits"),
            ("/reminders", "/rust/api/reminders"),
            ("/voice/profiles", "/rust/api/voice/profiles"),
            ("/voice/perf", "/rust/api/voice/perf"),
            ("/voice/addressee", "/rust/api/voice/addressee"),
            ("/voice/voiceprint", "/rust/api/voice/voiceprint"),
            ("/voice/jev/status", "/rust/api/voice/jev/status"),
            ("/computer/permissions", "/rust/api/computer/permissions"),
        ] {
            let (a, b) = (app(AppState::contract_default()), app(AppState::contract_default()));
            let (sa, va) = body_json(a, compat).await;
            let (sb, vb) = body_json(b, rust).await;
            assert_eq!(sa, StatusCode::OK, "{compat} 는 200 이어야 한다(Next 프록시 호환)");
            assert_eq!(sa, sb, "{compat} vs {rust} 상태코드");
            assert_eq!(va, vb, "{compat} vs {rust} 본문");
        }
    }

    /// 쿼리 파라미터가 양쪽 경로에서 동일하게 동작해야 한다.
    #[tokio::test]
    async fn agent_query_works_on_compat_path() {
        let (s1, v1) = body_json(app(AppState::contract_default()), "/agents/models?agent=claude-code").await;
        let (s2, v2) = body_json(app(AppState::contract_default()), "/rust/api/agents/models?agent=claude-code").await;
        assert_eq!(s1, StatusCode::OK);
        assert_eq!((s1, v1), (s2, v2));
    }

    /// 경로별 owner 판정 — voice/skills/connectors 는 E4, agents/live 는 E3.
    #[tokio::test]
    async fn unported_owner_is_routed_by_path() {
        for (path, owner) in [
            ("/api/chats/x", "E2"),
            ("/voice/foo", "E4"),
            ("/skills/foo", "E4"),
            ("/connectors/x", "E4"),
            ("/agents/x", "E3"),
            ("/live/x", "E3"),
        ] {
            let (st, v) = body_json(app(AppState::contract_default()), path).await;
            assert_eq!(st, StatusCode::NOT_IMPLEMENTED, "{path}");
            assert_eq!(v["owner"], owner, "{path} 의 owner");
        }
    }
}
