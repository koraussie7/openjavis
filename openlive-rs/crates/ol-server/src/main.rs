// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! ol-server — Node(hono) 라우트의 Rust 대체 골격 (P1).
//!
//! 목표: UI 가 바라보는 응답 형태를 **골든 데이터와 동일**하게 제공한다.
//! 이 단계에서는 저장소/모델 호출을 아직 하지 않고, 계약(스키마)만 확정한다.
use axum::{
    extract::{ws::{Message, WebSocket, WebSocketUpgrade}, Query, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use ol_core::{AgentInfo, FlowConfig, Health, Provider, Settings};
use ol_acp::{AcpCommand, AcpRunner};
use ol_remote::RemoteHost;
use ol_live::{LiveSession, EchoRunner, upgrade_allowed, parse_client_msg, encode};
use serde_json::Value;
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
}

impl AppState {
    /// 계약 확정용 기본값 — 필드 존재/타입을 UI 와 맞춘다.
    pub fn contract_default() -> Self {
        Self {
            health: Health { ok: true },
            providers: vec![Provider {
                id: "anthropic".into(),
                name: "Anthropic".into(),
                kind: "anthropic".into(),
                key_last4: "".into(),
                has_key: false,
                is_default: true,
            }],
            settings: Settings {
                live_effort: "medium".into(),
                live_provider_id: "anthropic".into(),
                live_model: "claude-sonnet-4-5".into(),
                default_agent: "".into(),
                default_agent_model: "".into(),
                default_agent_effort: "".into(),
                cohere_key: String::new(),
                extra: Default::default(),
            },
            agents: vec![
                AgentInfo {
                    id: "codex".into(),
                    label: "Codex".into(),
                    installed: false,
                    cred_state: "none".into(),
                    version: "".into(),
                    wizard: true,
                    login_command: "".into(),
                    can_install: true,
                    install_command: "npm install -g @openai/codex".into(),
                    can_uninstall: false,
                    can_logout: false,
                    can_update: false,
                    hidden: false,
                    sessions: "".into(),
                    home: "".into(),
                },
                AgentInfo {
                    id: "claude".into(),
                    label: "Claude Code".into(),
                    installed: false,
                    cred_state: "none".into(),
                    version: "".into(),
                    wizard: true,
                    login_command: "claude auth login".into(),
                    can_install: true,
                    install_command: "npm install -g @anthropic-ai/claude-code".into(),
                    can_uninstall: true,
                    can_logout: true,
                    can_update: true,
                    hidden: false,
                    sessions: "~/.claude".into(),
                    home: "".into(),
                },
            ],
            flow: FlowConfig { config: Value::Null },
            voice_engines: Value::Array(vec![]),
            remote: std::sync::Arc::new(RemoteHost::new()),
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

// ── 원격 지원(Slipstream) ───────────────────────────────
// MIT: slipstream 을 **프로세스로 실행**할 뿐 링크하지 않는다.
async fn remote_state(State(s): State<Arc<AppState>>) -> Json<ol_remote::RemoteState> {
    Json(s.remote.state().await)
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
async fn not_yet_ported() -> impl IntoResponse {
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(serde_json::json!({ "error": "not_ported_yet", "phase": "P2" })),
    )
}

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
        .route("/rust/api/remote/state", get(remote_state))
        .route("/rust/api/remote/info", get(remote_info))
        // ── 원격 제어 명령 (TS 앱의 /api/remote/* 프록시가 호출한다) ─────────────
        // UI: apps/web/src/components/settings/RemoteSettings.tsx
        // 프록시: apps/web/src/app/api/remote/{start,stop,join,leave}/route.ts
        .route("/rust/api/remote/start", post(remote_start))
        .route("/rust/api/remote/stop", post(remote_stop))
        .route("/rust/api/remote/join", post(remote_join))
        .route("/rust/api/remote/leave", post(remote_leave))
        .route("/rust/live", get(live_ws_public))
        .fallback(not_yet_ported)
        .layer(CorsLayer::permissive())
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
        let (_, v) = body_json(app(AppState::contract_default()), "/api/agents").await;
        let ids: Vec<_> = v.as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap().to_string()).collect();
        assert!(ids.contains(&"codex".to_string()));
        assert!(ids.contains(&"claude".to_string()));
    }

    #[tokio::test]
    async fn unported_is_501_not_silent() {
        let (st, v) = body_json(app(AppState::contract_default()), "/api/chats/x").await;
        assert_eq!(st, StatusCode::NOT_IMPLEMENTED);
        assert_eq!(v["error"], "not_ported_yet");
    }
}
