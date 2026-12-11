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

#[cfg(test)]
mod tests {
    use super::*;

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
        self.call("initialize", json!({"protocolVersion":1,"clientCapabilities":{}}), |_| {}).await?;
        let new = self.call("session/new", json!({"cwd": cwd, "mcpServers": []}), |_| {}).await?;
        Ok(new.get("sessionId").and_then(|s| s.as_str()).unwrap_or_default().to_string())
    }
    /// initialize → session/new → session/prompt. 프롬프트 중 업데이트를 순서대로 콜백.
    pub async fn prompt_turn(
        &mut self,
        cwd: &str,
        text: &str,
        mut emit: impl FnMut(SseEvent),
    ) -> std::io::Result<()> {
        self.call("initialize", json!({"protocolVersion":1,"clientCapabilities":{}}), |_| {}).await?;
        let new = self.call("session/new", json!({"cwd": cwd, "mcpServers": []}), |_| {}).await?;
        let session_id = new.get("sessionId").and_then(|s| s.as_str()).unwrap_or_default().to_string();
        let end = self.call(
            "session/prompt",
            json!({"sessionId": session_id, "prompt": [{"type":"text","text":text}]}),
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
}

impl AcpRunner {
    pub fn new(cmd: AcpCommand, cwd: impl Into<String>) -> Self {
        Self {
            cmd,
            cwd: cwd.into(),
            client: std::sync::Arc::new(AsyncMutex::new(None)),
        }
    }

    fn client_arc(&self) -> std::sync::Arc<AsyncMutex<Option<AcpClient>>> {
        self.client.clone()
    }
}

impl TurnRunner for AcpRunner {
    fn run(&self, text: &str, _turn: u64, emit: &mut dyn FnMut(SseEvent)) -> Option<String> {
        // 중요: 서버 이벤트 루프(async) 안에서 `block_on` 하면 tokio 가 패닉한다
        // ("Cannot start a runtime from within a runtime"). 그래서 **전용 스레드**에서
        // 자기 런타임을 돌리고, 이벤트는 채널로 받아 순서대로 emit 한다.
        enum Item { Sse(SseEvent), Finished(String), Failed(String) }
        let (tx, rx) = std::sync::mpsc::channel::<Item>();
        let cmd = self.cmd.clone();
        let cwd = self.cwd.clone();
        let text = text.to_string();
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
                let r = c.prompt_turn(&cwd, &text, |e| {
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
        for item in rx {
            match item {
                Item::Sse(e) => { if let SseEvent::TextDelta { text } = &e { collected.push_str(text); } emit(e); }
                Item::Finished(t) => { if !t.is_empty() { collected = t; } }
                Item::Failed(msg) => {
                    emit(SseEvent::Error { message: msg, code: Some("acp_error".into()) });
                    return None;
                }
            }
        }
        Some(collected)
    }
}
