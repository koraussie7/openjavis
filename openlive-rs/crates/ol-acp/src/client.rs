// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! ol-acp::client — ACP 프로세스 클라이언트 (tokio stdio I/O).
//!
//! `AcpClient` 는 하나의 ACP 프로세스와 stdio 로 통신한다.
//! `Drop` 시 프로세스를 kill 한다.

use super::handshake::{Handshake, InitializeResult};
use ol_live::SseEvent;
use serde_json::{json, Value};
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
        if n == 0 {
            return Ok(None);
        }
        Ok(Some(buf.trim_end().to_string()))
    }

    /// JSON-RPC 호출. `emit` 으로 수신된 `session/update` 업데이트를 스트리밍한다.
    async fn call<F>(&mut self, method: &str, params: Value, mut emit: F) -> std::io::Result<Value>
    where
        F: FnMut(&super::protocol::AcpUpdate),
    {
        self.next_id += 1;
        let id = self.next_id;
        let line = super::protocol::request(id, method, params.clone());
        self.send_raw(line).await?;

        loop {
            let Some(raw) = self.read_line().await? else {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "acp process closed stdout",
                ));
            };
            match super::protocol::classify(&raw) {
                super::protocol::Inbound::Result { id: rid, value } if rid == id => {
                    return Ok(value);
                }
                super::protocol::Inbound::Update(u) => emit(&u),
                super::protocol::Inbound::Error { message, .. } => {
                    return Err(std::io::Error::new(std::io::ErrorKind::Other, message));
                }
                _ => continue,
            }
        }
    }

    /// `initialize` → `session/new`. 핸드셰이크 결과 반환.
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
        let new = self
            .call("session/new", json!({"cwd": cwd, "mcpServers": []}), |_| {})
            .await?;
        let session_id = new
            .get("sessionId")
            .and_then(|s| s.as_str())
            .unwrap_or_default()
            .to_string();
        Ok(Handshake { session_id, caps })
    }

    /// `initialize` → `session/new` → `session/prompt`. 프롬프트 중 업데이트를 순서대로 콜백.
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
        self.call("initialize", json!({"protocolVersion":1,"clientCapabilities":{}}), |_| {})
            .await?;
        let new = self.call("session/new", json!({"cwd": cwd, "mcpServers": []}), |_| {}).await?;
        let session_id = new
            .get("sessionId")
            .and_then(|s| s.as_str())
            .unwrap_or_default()
            .to_string();
        let prompt = super::protocol::attach_memory(text, prompt_suffix);
        let end = self.call(
            "session/prompt",
            json!({"sessionId": session_id, "prompt": [{"type":"text","text": prompt}]}),
            |u| {
                if let Some(e) = super::protocol::to_sse(u) {
                    emit(e);
                }
            },
        ).await?;
        emit(super::protocol::finish_from(
            end.get("stopReason").and_then(|s| s.as_str()).unwrap_or("end_turn"),
        ));
        Ok(())
    }

    /// 클라이언트 참조를 복제해 공유 상태로서 넘긴다. (테스트/러너용)
    pub fn into_arc(self) -> std::sync::Arc<AsyncMutex<Self>> {
        std::sync::Arc::new(AsyncMutex::new(self))
    }
}

impl Drop for AcpClient {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}
