// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! ol-acp — ACP(Agent Client Protocol) 클라이언트: JSON-RPC 2.0 over stdio.
//!
//! 재사용 근거 (2026-12-10 실측):
//!   `moltis acp --echo` 로 `initialize → session/new → session/prompt → session/update` 왕복 확인.
//!   같은 프로토콜을 codex/claude 도 말하므로 **하나의 클라이언트로 셋 다** 다룬다.
//!   → `ol-harness`(프로바이더별 SSE/3 다이얼렉트 포팅)를 만들 필요가 없다.
//!
//! 설계: 프로세스 I/O 는 `AcpClient`(tokio) 를, 메시지 해석은 **순수 함수**(`classify`) 를 쓴다.
//!       순수 부분이 계약 테스트의 대상이다.
use ol_live::SseEvent;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// 한 줄 JSON-RPC 메시지의 분류 결과.
#[derive(Debug, Clone, PartialEq)]
pub enum Inbound {
    /// `{"id":..,"result":..}` — 우리가 보낸 요청의 응답
    Result { id: u64, value: Value },
    /// `{"method":"session/update","params":{..}}` — 턴 중 스트리밍 업데이트
    Update(AcpUpdate),
    /// 다른 알림(로그 등) — 무시하되 보존
    Notification { method: String, params: Value },
    /// 에러
    Error { id: Value, message: String },
    /// 파싱 실패
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcpUpdate {
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub update: UpdateBody,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpdateBody {
    #[serde(rename = "sessionUpdate")]
    pub kind: String,
    #[serde(default)]
    pub content: Option<Content>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Content {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub text: Option<String>,
}

/// JSON-RPC 한 줄 → `Inbound`. 순수 함수(테스트 대상).
pub fn classify(line: &str) -> Inbound {
    let v: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => return Inbound::Invalid,
    };
    if let Some(err) = v.get("error") {
        return Inbound::Error {
            id: v.get("id").cloned().unwrap_or(Value::Null),
            message: err.get("message").and_then(|m| m.as_str()).unwrap_or("acp error").to_string(),
        };
    }
    if let Some(id) = v.get("id").and_then(|i| i.as_u64()) {
        return Inbound::Result { id, value: v.get("result").cloned().unwrap_or(Value::Null) };
    }
    let method = v.get("method").and_then(|m| m.as_str()).unwrap_or_default();
    if method == "session/update" {
        if let Some(p) = v.get("params") {
            if let Ok(u) = serde_json::from_value::<AcpUpdate>(p.clone()) {
                return Inbound::Update(u);
            }
        }
        return Inbound::Invalid;
    }
    Inbound::Notification { method: method.to_string(), params: v.get("params").cloned().unwrap_or(Value::Null) }
}

/// ACP 업데이트 → OpenLive SSE 이벤트 매핑 (Node live/session.ts 와 같은 의미).
pub fn to_sse(u: &AcpUpdate) -> Option<SseEvent> {
    let text = u.update.content.as_ref().and_then(|c| c.text.clone());
    match u.update.kind.as_str() {
        "agent_message_chunk" => text.map(|t| SseEvent::TextDelta { text: t }),
        "agent_thought_chunk" => text.map(|t| SseEvent::Status { text: t }),
        "tool_call" => Some(SseEvent::ToolStart {
            id: u.update.content.as_ref().map(|_| String::new()).unwrap_or_default(),
            tool: "tool_call".into(),
            summary: text,
        }),
        "tool_call_update" => Some(SseEvent::ToolDone { id: String::new() }),
        _ => None,
    }
}

/// 요청 JSON-RPC 봉투 생성 (순수).
pub fn request(id: u64, method: &str, params: Value) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string()
}

/// `stopReason` → `SseEvent::Done`/`Error`.
pub fn finish_from(stop_reason: &str) -> SseEvent {
    if stop_reason == "end_turn" || stop_reason == "max_tokens" { SseEvent::Done }
    else { SseEvent::Error { message: format!("stop: {stop_reason}"), code: None } }
}
// ──────────────────────────────────────────────
// initialize 응답(agentCapabilities) 해석 — 문서 `issues/opencrabs-moltis-integration.md` §3-1
// ──────────────────────────────────────────────
/// `initialize.result` 의 부분 집합. **모르는 필드는 버리되 필수 값은 기본값을 준다**.
///
/// 왜 필요한가: 이전 `handshake()` 는 응답을 `?` 로 버려서
/// `promptCapabilities.audio=false` 같은 치명적 사실(moltis 에 ACP 로 오디오를 못 보냄)을
/// 알 수 없었다. UI 상태 표시와 음성 경로 설계가 이 값에 의존한다.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct InitializeResult {
    pub protocol_version: Option<u32>,
    pub agent_capabilities: AgentCapabilities,
    pub auth_methods: Vec<Value>,
    pub agent_info: Option<AgentInfoAcp>,
    /// 원본 JSON 보존 — 스키마가 늘어나도 UI 가 그대로 읽을 수 있게.
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentCapabilities {
    pub load_session: bool,
    pub prompt_capabilities: PromptCapabilities,
    pub mcp_capabilities: McpCapabilities,
    pub session_capabilities: Option<Value>,
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PromptCapabilities {
    pub image: bool,
    pub audio: bool,
    pub embedded_context: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct McpCapabilities {
    pub http: bool,
    pub sse: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfoAcp {
    pub name: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
}

impl AgentInfoAcp {
    /// UI 한 줄 표시. 예: `Moltis v20261023.01`
    pub fn display(&self) -> String {
        match (&self.title, &self.version) {
            (Some(t), Some(v)) => format!("{t} v{v}"),
            (None, Some(v)) => format!("{} v{v}", self.name),
            (Some(t), None) => t.clone(),
            (None, None) => self.name.clone(),
        }
    }
}

impl InitializeResult {
    /// JSON(`initialize.result`)을 해석한다. 실패해도 **핸드셰이크를 막지 않도록**
    /// 기본값을 돌려주고 `protocol_version=None` 으로 표시한다.
    pub fn parse(value: &Value) -> Self {
        serde_json::from_value(value.clone()).unwrap_or_default()
    }

    /// 프로토콜 1 만 지원한다. 2 가 오면 조용히 깨지는 대신 **명시적으로 거부**한다.
    pub fn protocol_ok(&self) -> bool {
        matches!(self.protocol_version, None | Some(1))
    }

    /// UI 배지용 한 줄. 예: `Moltis v20261023.01 · ACP/1 · audio ✗`
    pub fn badge(&self) -> String {
        let name = self
            .agent_info
            .as_ref()
            .map(|a| a.display())
            .unwrap_or_else(|| "unknown agent".to_string());
        let pv = self
            .protocol_version
            .map(|v| format!("ACP/{v}"))
            .unwrap_or_else(|| "ACP/?".to_string());
        let audio = if self.agent_capabilities.prompt_capabilities.audio { "✓" } else { "✗" };
        format!("{name} · {pv} · audio {audio}")
    }
}

/// whisper(기억 힌트)를 사용자 턴에 덧붙인다 — 순수 함수(계약 테스트 대상).
///
/// * `whisper` 가 비어 있으면 `text` 를 그대로 돌려준다.
/// * 그 외에는 `<memory>…</memory>` 블록을 뒤에 붙인다(에이전트는 참고자료로만 사용).
pub fn attach_memory(text: &str, whisper: &str) -> String {
    if whisper.trim().is_empty() {
        return text.to_string();
    }
    format!("{text}\n\n<memory>\n{whisper}\n</memory>")
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── initialize / agentCapabilities (§3-1, 실호출 moltis 20261023.01) ─────
    const MOLTIS_INIT_RESULT: &str = r#"{"protocolVersion":1,"agentCapabilities":{"loadSession":true,"promptCapabilities":{"image":false,"audio":false,"embeddedContext":false},"mcpCapabilities":{"http":false,"sse":false},"sessionCapabilities":{}},"authMethods":[],"agentInfo":{"name":"moltis","title":"Moltis","version":"20261023.01"}}"#;

    #[test]
    fn moltis_initialize_is_parsed() {
        let v: Value = serde_json::from_str(MOLTIS_INIT_RESULT).unwrap();
        let caps = InitializeResult::parse(&v);
        assert_eq!(caps.protocol_version, Some(1));
        assert!(caps.agent_capabilities.load_session);
        assert!(!caps.agent_capabilities.prompt_capabilities.audio, "moltis 는 ACP 오디오 불가");
        assert!(!caps.agent_capabilities.prompt_capabilities.embedded_context);
        assert!(caps.auth_methods.is_empty());
        let info = caps.agent_info.expect("agentInfo 가 있어야 한다");
        assert_eq!(info.name, "moltis");
        assert_eq!(info.display(), "Moltis v20261023.01");
    }

    #[test]
    fn badge_marks_audio_unsupported() {
        let v: Value = serde_json::from_str(MOLTIS_INIT_RESULT).unwrap();
        assert_eq!(
            InitializeResult::parse(&v).badge(),
            "Moltis v20261023.01 · ACP/1 · audio ✗"
        );
    }

    #[test]
    fn unknown_capabilities_are_preserved_not_dropped() {
        let v: Value = serde_json::from_str(
            r#"{"protocolVersion":1,"agentCapabilities":{"newThing":{"x":1}},"agentInfo":{"name":"a"}}"#,
        )
        .unwrap();
        let caps = InitializeResult::parse(&v);
        assert!(caps.protocol_version == Some(1));
        // 모르는 필드는 버려지지만 파싱 자체는 성공해야 한다(하위호환).
        assert_eq!(caps.agent_info.unwrap().display(), "a");
    }

    #[test]
    fn empty_or_garbage_initialize_does_not_block_handshake() {
        // parse 는 절대 실패하지 않아야 한다 — 핸드셰이크를 막으면 모든 엔진이 죽는다.
        assert_eq!(InitializeResult::parse(&json!({})).protocol_version, None);
        let g = InitializeResult::parse(&json!("garbage"));
        assert!(g.protocol_ok(), "버전 미상은 허용");
    }

    #[test]
    fn protocol_version_2_is_rejected() {
        let v: Value = serde_json::from_str(r#"{"protocolVersion":2,"agentInfo":{"name":"x"}}"#).unwrap();
        assert!(!InitializeResult::parse(&v).protocol_ok());
        let v1: Value = serde_json::from_str(r#"{"protocolVersion":1}"#).unwrap();
        assert!(InitializeResult::parse(&v1).protocol_ok());
    }

    // ── ol-memory 배선 (회귀 방지) ─────────────
    #[test]
    fn no_whisper_leaves_prompt_untouched() {
        assert_eq!(attach_memory("안녕", ""), "안녕");
        assert_eq!(attach_memory("안녕", "   "), "안녕");
    }

    #[test]
    fn whisper_is_appended_as_memory_block() {
        let out = attach_memory("배포해줘", "⚡ [subconscious whisper]\n원：ci-1");
        assert!(out.starts_with("배포해줘"));
        assert!(out.contains("<memory>"));
        assert!(out.contains("</memory>"));
        assert!(out.trim_end().ends_with("</memory>"));
    }

    #[test]
    fn runner_without_memory_keeps_old_shape() {
        // memory 훅이 없으면 기존 생성자와 동일한 필드 상태여야 한다(무회귀 보장).
        let r = AcpRunner::new(AcpCommand::moltis_echo(), "/tmp");
        assert!(r.memory().is_none());
    }

    #[test]
    fn runner_with_memory_holds_hooks() {
        use ol_memory::{MemoryHooks, WhisperMode};
        let r = AcpRunner::with_memory(
            AcpCommand::moltis_echo(),
            "/tmp",
            MemoryHooks::new("openlive", WhisperMode::Whisper),
        );
        assert!(r.memory().is_some());
    }

    #[test]
    fn drop_runs_end_session_pipeline() {
        use ol_memory::{MemoryHooks, WhisperMode};
        let hooks = MemoryHooks::new("openlive", WhisperMode::Off);
        let shared = std::sync::Arc::new(std::sync::Mutex::new(hooks));
        for _ in 0..3 {
            shared.lock().unwrap().record_turn(
                "결제 모듈 분리 결정, 테스트도 추가",
                "분리했고 통합 테스트를 작성했습니다.",
                "",
            );
        }
        {
            let mut r = AcpRunner::with_memory(
                AcpCommand::moltis_echo(),
                "/tmp",
                MemoryHooks::new("openlive", WhisperMode::Off),
            );
            // 러너는 자신의 훅을 들고 있으므로, 드롭 후 검증은 내부 상태로 확인한다.
            r.memory = Some(shared.clone());
            assert!(r.memory().is_some());
        } // ← 여기서 end_session 실행
        let guard = shared.lock().unwrap();
        assert!(guard.index().condensations.len() >= 1, "세션 종료 시 응축이 일어나야 한다");
    }


    // 아래 세 줄은 **실제 moltis --echo 출력**(2026-12-10 캡처).
    const INIT: &str = r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1,"agentCapabilities":{"loadSession":false},"authMethods":[],"agentInfo":{"name":"moltis","title":"Moltis","version":"20261023.01"}}}"#;
    const NEW: &str = r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"acp:echo-1"}}"#;
    const THOUGHT: &str = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"acp:echo-1","update":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"echoing the prompt back"}}}}"#;
    const CHUNK: &str = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"acp:echo-1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"안녕"}}}}"#;
    const END: &str = r#"{"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}"#;

    #[test]
    fn init_result_is_classified() {
        match classify(INIT) {
            Inbound::Result { id, value } => {
                assert_eq!(id, 1);
                assert_eq!(value["agentInfo"]["name"], "moltis");
            }
            other => panic!("got {other:?}"),
        }
    }

    #[test]
    fn session_new_gives_session_id() {
        match classify(NEW) {
            Inbound::Result { id, value } => {
                assert_eq!(id, 2);
                assert_eq!(value["sessionId"], "acp:echo-1");
            }
            other => panic!("got {other:?}"),
        }
    }

    #[test]
    fn thought_chunk_maps_to_status() {
        match classify(THOUGHT) {
            Inbound::Update(u) => {
                assert_eq!(u.session_id, "acp:echo-1");
                assert_eq!(to_sse(&u), Some(SseEvent::Status { text: "echoing the prompt back".into() }));
            }
            other => panic!("got {other:?}"),
        }
    }

    #[test]
    fn message_chunk_maps_to_text_delta() {
        match classify(CHUNK) {
            Inbound::Update(u) => assert_eq!(to_sse(&u), Some(SseEvent::TextDelta { text: "안녕".into() })),
            other => panic!("got {other:?}"),
        }
    }

    #[test]
    fn end_turn_maps_to_done() {
        match classify(END) {
            Inbound::Result { value, .. } => {
                assert_eq!(finish_from(value["stopReason"].as_str().unwrap()), SseEvent::Done);
            }
            other => panic!("got {other:?}"),
        }
    }

    #[test]
    fn refusal_stop_is_error_not_done() {
        assert!(matches!(finish_from("refusal"), SseEvent::Error { .. }));
    }

    #[test]
    fn error_frame_is_surfaced() {
        match classify(r#"{"jsonrpc":"2.0","id":9,"error":{"code":-32601,"message":"no method"}}"#) {
            Inbound::Error { message, .. } => assert_eq!(message, "no method"),
            other => panic!("got {other:?}"),
        }
    }

    #[test]
    fn garbage_line_is_invalid_but_harmless() {
        assert_eq!(classify("not json"), Inbound::Invalid);
    }

    #[test]
    fn unknown_notification_is_kept() {
        match classify(r#"{"jsonrpc":"2.0","method":"log","params":{"x":1}}"#) {
            Inbound::Notification { method, .. } => assert_eq!(method, "log"),
            other => panic!("got {other:?}"),
        }
    }

    #[test]
    fn request_envelope_matches_acp_shape() {
        let r = request(7, "session/prompt", json!({"sessionId":"s","prompt":[{"type":"text","text":"hi"}]}));
        let v: Value = serde_json::from_str(&r).unwrap();
        assert_eq!(v["jsonrpc"], "2.0");
        assert_eq!(v["id"], 7);
        assert_eq!(v["method"], "session/prompt");
        assert_eq!(v["params"]["prompt"][0]["text"], "hi");
    }
}

// ─────────────────────────────────────────────────────────────
// 프로세스 클라이언트 (tokio). 순수 파서(classify) 위에 얇게 얹는다.
// ─────────────────────────────────────────────────────────────
use ol_live::TurnRunner;
use std::path::PathBuf;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex as AsyncMutex;

/// ACP 에이전트 실행 명령. 예: `moltis acp`, `codex-acp`, `claude-agent-acp`.
#[derive(Debug, Clone)]
pub struct AcpCommand {
    pub program: PathBuf,
    pub args: Vec<String>,
}

impl AcpCommand {
    pub fn moltis() -> Self {
        Self { program: PathBuf::from("moltis"), args: vec!["acp".into()] }
    }
    /// 계약 테스트용 에코 에이전트.
    pub fn moltis_echo() -> Self {
        Self { program: PathBuf::from("moltis"), args: vec!["acp".into(), "--echo".into()] }
    }
    pub fn new(program: impl Into<PathBuf>, args: Vec<String>) -> Self {
        Self { program: program.into(), args }
    }
}

/// `handshake_full()` 결과 — 세션 id + 에이전트 능력.
#[derive(Debug, Clone, PartialEq)]
pub struct Handshake {
    pub session_id: String,
    pub caps: InitializeResult,
}

pub struct AcpClient {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl AcpClient {
    pub async fn spawn(cmd: &AcpCommand) -> std::io::Result<Self> {
        let mut child = Command::new(&cmd.program)
            .args(&cmd.args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let stdin = child.stdin.take().expect("stdin piped");
        let stdout = BufReader::new(child.stdout.take().expect("stdout piped"));
        Ok(Self { child, stdin, stdout, next_id: 0 })
    }

    async fn send_raw(&mut self, line: String) -> std::io::Result<()> {
        self.stdin.write_all(line.as_bytes()).await?;
        self.stdin.write_all(b"\n").await?;
        self.stdin.flush().await
    }

    async fn read_line(&mut self) -> std::io::Result<Option<String>> {
        let mut buf = String::new();
        let n = self.stdout.read_line(&mut buf).await?;
        if n == 0 { return Ok(None); }
        Ok(Some(buf.trim_end().to_string()))
    }

    /// 요청을 보내고 같은 id 의 응답을 기다린다. 그 사이 `session/update` 는 콜백으로 전달.
    async fn call(
        &mut self,
        method: &str,
        params: Value,
        mut on_update: impl FnMut(&AcpUpdate),
    ) -> std::io::Result<Value> {
        let id = { self.next_id += 1; self.next_id };
        self.send_raw(request(id, method, params)).await?;
        loop {
            let Some(line) = self.read_line().await? else {
                return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "acp closed"));
            };
            match classify(&line) {
                Inbound::Result { id: got, value } if got == id => return Ok(value),
                Inbound::Update(u) => on_update(&u),
                Inbound::Error { message, .. } => {
                    return Err(std::io::Error::other(message));
                }
                _ => {}
            }
        }
    }

    /// initialize → session/new 까지만. **프롬프트를 보내지 않는다**(과금/부작용 없음).
    ///
    /// UI 의 "연결 테스트"가 이걸 쓴다: 엔진이 설치돼 있고 ACP 를 말하는지만 확인한다.
    /// 반환값은 새 세션 id.
    pub async fn handshake(&mut self, cwd: &str) -> std::io::Result<String> {
        self.handshake_full(cwd).await.map(|h| h.session_id)
    }
    /// `handshake()` + `initialize` 응답. UI/프로브는 이쪽을 쓴다(§3-1).
    ///
    /// `protocolVersion` 이 1 이 아니면 `ErrorKind::Unsupported` 로 거부한다 —
    /// 2 가 왔을 때 조용히 동작하는 척하다 깨지는 것을 막는다.
    pub async fn handshake_full(&mut self, cwd: &str) -> std::io::Result<Handshake> {
        let init = self
            .call("initialize", json!({"protocolVersion":1,"clientCapabilities":{}}), |_| {})
            .await?;
        let caps = InitializeResult::parse(&init);
        if !caps.protocol_ok() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                format!("ACP protocolVersion 미지원: {:?} (지원: 1)", caps.protocol_version),
            ));
        }
        let new = self.call("session/new", json!({"cwd": cwd, "mcpServers": []}), |_| {}).await?;
        let session_id = new
            .get("sessionId")
            .and_then(|s| s.as_str())
            .unwrap_or_default()
            .to_string();
        Ok(Handshake { session_id, caps })
    }
    /// initialize → session/new → session/prompt. 프롬프트 중 업데이트를 순서대로 콜백.
    pub async fn prompt_turn(
        &mut self,
        cwd: &str,
        text: &str,
        emit: impl FnMut(SseEvent),
    ) -> std::io::Result<()> {
        self.prompt_turn_hooked(cwd, text, "", emit).await
    }
    /// `prompt_suffix`(기억 whisper)를 사용자 텍스트 **뒤**에 덧붙여 보낸다.
    ///
    /// 빈 문자열이면 원문 그대로 보내므로 기존 호출과 동작이 같다. 사용자에게는 보이지 않는
    /// `<memory>` 블록으로 감싼다.
    pub async fn prompt_turn_hooked(
        &mut self,
        cwd: &str,
        text: &str,
        prompt_suffix: &str,
        mut emit: impl FnMut(SseEvent),
    ) -> std::io::Result<()> {
        self.call("initialize", json!({"protocolVersion":1,"clientCapabilities":{}}), |_| {}).await?;
        let new = self.call("session/new", json!({"cwd": cwd, "mcpServers": []}), |_| {}).await?;
        let session_id = new.get("sessionId").and_then(|s| s.as_str()).unwrap_or_default().to_string();
        let prompt = attach_memory(text, prompt_suffix);
        let end = self.call(
            "session/prompt",
            json!({"sessionId": session_id, "prompt": [{"type":"text","text": prompt}]}),
            |u| { if let Some(e) = to_sse(u) { emit(e); } },
        ).await?;
        emit(finish_from(end.get("stopReason").and_then(|s| s.as_str()).unwrap_or("end_turn")));
        Ok(())
    }
}

impl Drop for AcpClient {
    fn drop(&mut self) { let _ = self.child.start_kill(); }
}

/// `AcpRunner` — `TurnRunner` 구현. tokio 런타임을 자체 보유해 동기 계약을 만족시킨다.
pub struct AcpRunner {
    cmd: AcpCommand,
    cwd: String,
    client: std::sync::Arc<AsyncMutex<Option<AcpClient>>>,
    /// 선택적 기억 훅. `None` 이면 기존과 완전히 동일하게 동작한다(무회귀).
    memory: Option<std::sync::Arc<std::sync::Mutex<ol_memory::MemoryHooks>>>,
}

impl AcpRunner {
    pub fn new(cmd: AcpCommand, cwd: impl Into<String>) -> Self {
        Self {
            cmd,
            cwd: cwd.into(),
            client: std::sync::Arc::new(AsyncMutex::new(None)),
            memory: None,
        }
    }
    /// 기억 훅을 붙인 러너. 첫 턴에 whisper 1회 주입, 턴마다 기록,
    /// 러너 드롭(=세션 종료) 시 파이프라인 실행.
    pub fn with_memory(
        cmd: AcpCommand,
        cwd: impl Into<String>,
        hooks: ol_memory::MemoryHooks,
    ) -> Self {
        let mut r = Self::new(cmd, cwd);
        r.memory = Some(std::sync::Arc::new(std::sync::Mutex::new(hooks)));
        r
    }

    fn client_arc(&self) -> std::sync::Arc<AsyncMutex<Option<AcpClient>>> {
        self.client.clone()
    }
    fn memory(&self) -> Option<std::sync::Arc<std::sync::Mutex<ol_memory::MemoryHooks>>> {
        self.memory.clone()
    }
}

impl TurnRunner for AcpRunner {
    fn run(&self, text: &str, _turn: u64, emit: &mut dyn FnMut(SseEvent)) -> Option<String> {
        // 기억 훅: 세션 첫 턴에 whisper 를 준비(1회). 턴이 끝나면 텍스트를 기록한다.
        let (suffix, memory) = match self.memory() {
            Some(h) => {
                let mut guard = h.lock().unwrap_or_else(|e| e.into_inner());
                (guard.start_session(), Some(h.clone()))
            }
            None => (String::new(), None),
        };

        // 중요: 서버 이벤트 루프(async) 안에서 `block_on` 하면 tokio 가 패닉한다
        // ("Cannot start a runtime from within a runtime"). 그래서 **전용 스레드**에서
        // 자기 런타임을 돌리고, 이벤트는 채널로 받아 순서대로 emit 한다.
        enum Item { Sse(SseEvent), Finished(String), Failed(String) }
        let (tx, rx) = std::sync::mpsc::channel::<Item>();
        let cmd = self.cmd.clone();
        let cwd = self.cwd.clone();
        let user_text = text.to_string();
        let text = text.to_string();
        let suffix_for_thread = suffix.clone();
        let client = self.client_arc();

        std::thread::spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(r) => r,
                Err(e) => { let _ = tx.send(Item::Failed(e.to_string())); return; }
            };
            let res = rt.block_on(async {
                let mut slot = client.lock().await;
                if slot.is_none() {
                    *slot = Some(AcpClient::spawn(&cmd).await?);
                }
                let mut collected = String::new();
                let c = slot.as_mut().unwrap();
                let r = c.prompt_turn_hooked(&cwd, &text, &suffix_for_thread, |e| {
                    if let SseEvent::TextDelta { text } = &e { collected.push_str(text); }
                    let _ = tx.send(Item::Sse(e));
                }).await;
                r.map(|_| collected)
            });
            match res {
                Ok(collected) => { let _ = tx.send(Item::Finished(collected)); }
                Err(e) => { let _ = tx.send(Item::Failed(format!("acp: {e}"))); }
            }
        });

        let mut collected = String::new();
        let mut tool_summary = String::new();
        for item in rx {
            match item {
                Item::Sse(e) => {
                    match &e {
                        SseEvent::TextDelta { text } => collected.push_str(text),
                        // 툴 원문은 저장하지 않는다 — 이름/요약만 패턴용으로 남긴다.
                        SseEvent::ToolStart { tool, summary, .. } => {
                            if let Some(s) = summary { tool_summary.push_str(&format!("{tool}: {s} ")); }
                            else { tool_summary.push_str(tool); tool_summary.push(' '); }
                        }
                        _ => {}
                    }
                    emit(e);
                }
                Item::Finished(t) => { if !t.is_empty() { collected = t; } }
                Item::Failed(msg) => {
                    emit(SseEvent::Error { message: msg, code: Some("acp_error".into()) });
                    return None;
                }
            }
        }

        // 턴 기록 — 사용자 발화 + 최종 응답 + 툴 요약.
        if let Some(h) = memory {
            if let Ok(mut guard) = h.lock() {
                guard.record_turn(&user_text, &collected, tool_summary.trim());
            }
        }
        Some(collected)
    }
}

impl Drop for AcpRunner {
    fn drop(&mut self) {
        // 세션 종료(TurnRunner 가 버려질 때) — 응축·감쇠·패턴 추출.
        if let Some(h) = &self.memory {
            if let Ok(mut guard) = h.lock() {
                let _report = guard.end_session();
            }
        }
    }
}
