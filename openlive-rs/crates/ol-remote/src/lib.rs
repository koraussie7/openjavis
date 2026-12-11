// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! ol-remote — Slipstream(원격 지원) 연동 (MIT).
//!
//! 실측(2026-12-10, Slipstream v0.44.0):
//!   `slipstream host` 출력:
//!     INFO endpoint bound endpoint=<endpoint-id>
//!     hosting; endpoint <endpoint-id>
//!     PASSWORD <1회용 비밀번호>
//!     server   NotConfigured
//!   `slipstream info` 출력:
//!     settings dir : …/Application Support/dev.Slipstream.Slipstream
//!     endpoint id  : <64 hex>
//!     server       : https://public.slipstreamremote.com (built-in public station)
//!
//! 설계: **프로세스를 링크하지 않는다**(MIT 유지, 사용자에게 별도 설치 안내 가능).
//!       여기서는 (a) host 프로세스 관리, (b) 출력 파싱, (c) 상태 모델만 제공한다.
use serde::{Deserialize, Serialize};

/// 원격 지원 세션 상태 — OpenLive UI 가 그대로 표시한다.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteState {
    pub running: bool,
    /// 지원받는 쪽 ID(사용자가 상대에게 알려주는 9자리/엔드포인트)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    /// 1회용 비밀번호 — **응답에 포함**(사용자가 알려줘야 함). 세션마다 회전.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// 마지막 오류(있으면)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// 접속(technician) 모드 — 지원하는 쪽. host 와 동시에 쓰지 않는다.
    /// UI 가 이 값을 항상 읽으므로 생략하지 않는다.
    #[serde(default)]
    pub connecting: bool,
    /// 접속 대상 9자리 ID
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// 이 접속이 화면을 띄우는지(gui) 아닌지(headless)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
}

impl RemoteState {
    /// 사용자가 상대에게 전달할 정보가 준비됐는가.
    pub fn ready(&self) -> bool { self.running && self.endpoint.is_some() && self.password.is_some() }
}

/// `host` 출력 한 줄을 상태에 반영. 순수 함수(테스트 대상).
pub fn absorb_line(state: &mut RemoteState, line: &str) {
    let line = line.trim();
    if line.is_empty() { return; }
    if let Some(rest) = line.split("hosting; endpoint ").nth(1) {
        state.running = true;
        state.endpoint = Some(rest.trim().to_string());
        return;
    }
    // `INFO endpoint bound endpoint=<id>` — hosting 줄 이전에도 ID 를 얻을 수 있다.
    if let Some(rest) = line.split("endpoint bound endpoint=").nth(1) {
        let id = rest.split_whitespace().next().unwrap_or("").to_string();
        if !id.is_empty() { state.endpoint = Some(id); }
        return;
    }
    // --- connect(접속) 출력 ---
    // "Connected" / "Connection established" → 접속 완료
    if line.contains("Connected") && !line.contains("Disconnected") {
        state.connecting = true;
        return;
    }
    if line.contains("Disconnected") || line.contains("Connection closed") {
        state.connecting = false;
        return;
    }
    if let Some(rest) = line.strip_prefix("PASSWORD ") {
        state.password = Some(rest.trim().to_string());
        return;
    }
    if let Some(rest) = line.strip_prefix("server") {
        let v = rest.trim().trim_start_matches(':').trim();
        if !v.is_empty() { state.server = Some(v.to_string()); }
        return;
    }
    if line.contains("ERROR") || line.contains("error:") {
        state.error = Some(line.to_string());
    }
}

/// `info` 출력에서 endpoint/서버 추출. 순수 함수.
pub fn parse_info(raw: &str) -> (Option<String>, Option<String>) {
    let mut endpoint = None;
    let mut server = None;
    for line in raw.lines() {
        if let Some(rest) = line.split("endpoint id").nth(1) {
            let v = rest.trim().trim_start_matches(':').trim();
            if !v.is_empty() && v != "(not registered yet)" { endpoint = Some(v.to_string()); }
        } else if let Some(rest) = line.split("server").nth(1) {
            let v = rest.trim().trim_start_matches(':').trim();
            if v.starts_with("http") { server = Some(v.to_string()); }
        }
    }
    (endpoint, server)
}

/// 9자리 숫자 형태로 보기 좋게(슬립스트림은 엔드포인트 hex 를 주기도 한다).
pub fn display_code(endpoint: &str) -> String {
    let hex: String = endpoint.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.is_empty() { return endpoint.to_string(); }
    let digits: String = hex.chars().map(|c| (c.to_digit(16).unwrap() % 10).to_string()).collect();
    let take = digits.chars().take(9).collect::<String>();
    if take.len() == 9 { format!("{} {} {}", &take[0..3], &take[3..6], &take[6..9]) } else { endpoint.to_string() }
}

/// 접속 방식.
///
/// - `Headless` — `slipstream connect <id>`: 창 없이 통계만(테스트/진단).
/// - `Gui`      — `slipstream --connect <id>`: **화면이 보이는** 실제 원격 제어.
///                Slipstream GUI 가 Metal 로 렌더한다(실측: `backend=Metal`).
///                우리가 렌더러를 새로 만들지 않는다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ConnectMode {
    #[default]
    Headless,
    Gui,
}

#[cfg(test)]
mod tests {
    use super::*;

    // 아래는 **실제 slipstream host 출력**(2026-12-10 캡처).
    const REAL_HOST_OUT: &str = "\
2026-12-10 11:53:15  INFO endpoint bound endpoint=a6570ced57954f65570dc2ff075297444ba7b528a04b9b2ab08f2c83d5067758
hosting; endpoint a6570ced57954f65570dc2ff075297444ba7b528a04b9b2ab08f2c83d5067758
PASSWORD db3ytj
server   NotConfigured";

    const REAL_INFO_OUT: &str = "\
settings dir : /Users/brianyeon/Library/Application Support/dev.Slipstream.Slipstream
device name  : My Computer
endpoint id  : 061dd7862ba2ada3ce00b09f80072d36c377de2e3e597b56b1e96e15ace69131
device id    : (not registered yet)
server       : https://public.slipstreamremote.com (built-in public station)";

    #[test]
    fn absorbs_real_host_output() {
        let mut s = RemoteState::default();
        for line in REAL_HOST_OUT.lines() { absorb_line(&mut s, line); }
        assert!(s.running);
        assert_eq!(s.endpoint.as_deref(), Some("a6570ced57954f65570dc2ff075297444ba7b528a04b9b2ab08f2c83d5067758"));
        assert_eq!(s.password.as_deref(), Some("db3ytj"));
        assert_eq!(s.server.as_deref(), Some("NotConfigured"));
        assert!(s.ready());
    }

    #[test]
    fn is_not_ready_until_both_endpoint_and_password() {
        let mut s = RemoteState::default();
        absorb_line(&mut s, "hosting; endpoint abc");
        assert!(!s.ready(), "비밀번호 없이는 ready 가 아니다");
        absorb_line(&mut s, "PASSWORD x1y2");
        assert!(s.ready());
    }

    #[test]
    fn info_parses_endpoint_and_server() {
        let (ep, srv) = parse_info(REAL_INFO_OUT);
        assert_eq!(ep.as_deref(), Some("061dd7862ba2ada3ce00b09f80072d36c377de2e3e597b56b1e96e15ace69131"));
        assert_eq!(srv.as_deref(), Some("https://public.slipstreamremote.com (built-in public station)"));
    }

    #[test]
    fn unregistered_device_is_not_an_endpoint() {
        let raw = "endpoint id  : (not registered yet)";
        assert_eq!(parse_info(raw).0, None);
    }

    #[test]
    fn error_line_is_surfaced() {
        let mut s = RemoteState::default();
        absorb_line(&mut s, "ERROR failed to bind endpoint");
        assert!(s.error.is_some());
        assert!(!s.running);
    }

    #[test]
    fn blank_lines_are_ignored() {
        let mut s = RemoteState::default();
        absorb_line(&mut s, "   ");
        assert_eq!(s, RemoteState::default());
    }

    #[test]
    fn display_code_is_grouped_9_digits() {
        let c = display_code("a6570ced57954f65570dc2ff075297444ba7b528a04b9b2ab08f2c83d5067758");
        assert_eq!(c.len(), 11, "3-3-3 + 공백 2개");
        assert_eq!(c.matches(' ').count(), 2);
    }

    #[test]
    fn display_code_falls_back_for_non_hex() {
        assert_eq!(display_code("short"), "short");
    }

    // --- join(접속) — 형식 검증은 프로세스를 띄우기 전에 끝나야 한다 ---
    #[tokio::test]
    async fn join_rejects_non_numeric_id() {
        let h = RemoteHost::new();
        assert!(h.join("12ab", None, 10, ConnectMode::Headless).await.is_err());
        assert!(h.join("12345678", None, 10, ConnectMode::Headless).await.is_err(), "8자리");
        assert!(h.join("1234567890", None, 10, ConnectMode::Headless).await.is_err(), "10자리");
    }

    #[tokio::test]
    async fn join_rejects_out_of_range_seconds() {
        let h = RemoteHost::new();
        assert!(h.join("123456789", None, 0, ConnectMode::Headless).await.is_err());
        assert!(h.join("123456789", None, 3601, ConnectMode::Headless).await.is_err());
    }

    #[test]
    fn connect_output_sets_connection_state() {
        let mut s = RemoteState::default();
        absorb_line(&mut s, "Connected to room 123456789");
        assert!(s.connecting);
        absorb_line(&mut s, "Disconnected");
        assert!(!s.connecting);
    }

    #[tokio::test]
    async fn leave_when_not_connected_is_a_no_op() {
        let h = RemoteHost::new();
        let s = h.leave().await;
        assert!(!s.connecting);
        assert!(s.target.is_none());
    }
}

// ─────────────────────────────────────────────────────────────
// host 프로세스 관리 (tokio)
// ─────────────────────────────────────────────────────────────
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

/// 바이너리 경로 결정: `SLIPSTREAM_BIN` → `~/.openjavis/bin/Slipstream.app/Contents/MacOS/slipstream` → PATH.
pub fn resolve_bin() -> Result<PathBuf, String> {
    if let Ok(p) = std::env::var("SLIPSTREAM_BIN") {
        let pb = PathBuf::from(p);
        if pb.exists() { return Ok(pb); }
        return Err(format!("SLIPSTREAM_BIN 이 존재하지 않습니다: {}", pb.display()));
    }
    if let Ok(home) = std::env::var("HOME") {
        let pb = PathBuf::from(home).join(".openjavis/bin/Slipstream.app/Contents/MacOS/slipstream");
        if pb.exists() { return Ok(pb); }
    }
    Ok(PathBuf::from("slipstream")) // PATH 에 있으면 실행
}

/// 진행 중인 host 세션. 종료 시 자식 프로세스도 정리한다.
pub struct RemoteHost {
    state: Arc<Mutex<RemoteState>>,
    child: Arc<Mutex<Option<Child>>>,
    /// 접속(connect) 프로세스 — host 와 별개로 관리한다.
    join: Arc<Mutex<Option<Child>>>,
}

impl RemoteHost {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(RemoteState::default())),
            child: Arc::new(Mutex::new(None)),
            join: Arc::new(Mutex::new(None)),
        }
    }

    /// 현재 상태. 접속 프로세스가 이미 끝났다면 `connecting` 을 내리고 그 사실을 남긴다.
    /// (UI 가 "연결됨"을 계속 보여주는 것을 막는다 — 실패한 ID는 수 초 만에 죽는다.)
    pub async fn state(&self) -> RemoteState {
        {
            let mut j = self.join.lock().await;
            if let Some(ch) = j.as_mut() {
                if let Ok(Some(code)) = ch.try_wait() {
                    let mut s = self.state.lock().await;
                    if s.connecting {
                        s.connecting = false;
                        s.error = Some(format!("접속이 종료되었습니다 (exit {code})"));
                    }
                    *j = None;
                }
            }
        }
        self.state.lock().await.clone()
    }

    /// host 시작. 이미 실행 중이면 현재 상태를 그대로 돌려준다.
    pub async fn start(&self) -> Result<RemoteState, String> {
        {
            let mut c = self.child.lock().await;
            if let Some(ch) = c.as_mut() {
                if ch.try_wait().ok().flatten().is_none() {
                    return Ok(self.state.lock().await.clone());
                }
                *c = None;
            }
        }
        let bin = resolve_bin()?;
        let mut child = Command::new(&bin)
            .arg("host")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("slipstream 실행 실패({}): {e}", bin.display()))?;

        let pid = child.id();
        {
            let mut s = self.state.lock().await;
            *s = RemoteState { running: true, pid, ..Default::default() };
        }
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        *self.child.lock().await = Some(child);

        if let Some(out) = stdout {
            let state = self.state.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(out).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    absorb_line(&mut *state.lock().await, &line);
                }
            });
        }
        if let Some(err) = stderr {
            let state = self.state.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(err).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if line.contains("ERROR") || line.contains("error") {
                        absorb_line(&mut *state.lock().await, &line);
                    }
                }
            });
        }
        Ok(self.state.lock().await.clone())
    }

    /// 접속(technician). `slipstream connect <ID> --password <PW> --seconds N` 을 실행한다.
    ///
    /// MIT 유지: 프로세스를 실행할 뿐 링크하지 않는다(host 와 동일한 규칙).
    /// `seconds` 가 지나면 slipstream 이 스스로 종료하고, 우리는 출력에서 통계를 읽는다.
    pub async fn join(&self, id: &str, password: Option<&str>, seconds: u32, mode: ConnectMode) -> Result<RemoteState, String> {
        let id = id.trim();
        // 9자리 숫자만 받는다 — 이 값이 그대로 argv 로 들어가므로 형식을 강제한다.
        if id.len() != 9 || !id.chars().all(|c| c.is_ascii_digit()) {
            return Err("ID 는 9자리 숫자여야 합니다".into());
        }
        if seconds == 0 || seconds > 3600 {
            return Err("seconds 는 1..=3600 이어야 합니다".into());
        }
        {
            let mut j = self.join.lock().await;
            if let Some(ch) = j.as_mut() {
                if ch.try_wait().ok().flatten().is_none() {
                    return Err("이미 접속 중입니다".into());
                }
                *j = None;
            }
        }
        let bin = resolve_bin()?;
        let mut cmd = Command::new(&bin);
        match mode {
            // 창 없이 통계만 — 테스트/진단용.
            ConnectMode::Headless => {
                cmd.arg("connect").arg(id).arg("--seconds").arg(seconds.to_string());
                if let Some(pw) = password.filter(|p| !p.is_empty()) { cmd.arg("--password").arg(pw); }
            }
            // 실제 원격 제어 창. GUI 가 스스로 뜨고 Metal 로 렌더한다.
            ConnectMode::Gui => {
                cmd.arg("--connect").arg(id);
                if let Some(pw) = password.filter(|p| !p.is_empty()) { cmd.arg("--password").arg(pw); }
            }
        }
        cmd.stdout(std::process::Stdio::piped())
           .stderr(std::process::Stdio::piped())
           .kill_on_drop(true);
        let mut child = cmd.spawn().map_err(|e| format!("slipstream connect 실패({}): {e}", bin.display()))?;
        let pid = child.id();
        {
            let mut s = self.state.lock().await;
            s.connecting = true;
            s.target = Some(id.to_string());
            s.pid = pid;
            s.error = None;
            s.mode = Some(match mode { ConnectMode::Gui => "gui".into(), ConnectMode::Headless => "headless".into() });
        }
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        *self.join.lock().await = Some(child);

        // 출력은 host 와 같은 규칙으로 흡수하되, 통계 줄은 error 로 승격하지 않는다.
        if let Some(out) = stdout {
            let state = self.state.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(out).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let mut s = state.lock().await;
                    absorb_line(&mut s, &line);
                    if line.contains("statistics") || line.contains("fps") {
                        // 접속 통계는 정상 출력이므로 오류로 보이지 않게 지운다.
                        s.error = None;
                    }
                }
            });
        }
        if let Some(err) = stderr {
            let state = self.state.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(err).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if line.contains("ERROR") || line.contains("error") {
                        absorb_line(&mut *state.lock().await, &line);
                    }
                }
            });
        }
        Ok(self.state.lock().await.clone())
    }

    /// 접속 종료.
    pub async fn leave(&self) -> RemoteState {
        if let Some(mut ch) = self.join.lock().await.take() {
            let _ = ch.start_kill();
            let _ = ch.wait().await;
        }
        let mut s = self.state.lock().await;
        s.connecting = false;
        s.target = None;
        s.pid = None;
        s.mode = None;
        s.clone()
    }

    /// host 종료. 상태를 리셋한다.
    pub async fn stop(&self) -> RemoteState {
        if let Some(mut ch) = self.child.lock().await.take() {
            let _ = ch.start_kill();
            let _ = ch.wait().await;
        }
        let mut s = self.state.lock().await;
        *s = RemoteState::default();
        s.clone()
    }

    /// `slipstream info` 를 실행해 endpoint/서버를 읽는다(이미 설정된 ID 표시용).
    pub async fn info(&self) -> Result<RemoteState, String> {
        let bin = resolve_bin()?;
        let out = Command::new(&bin).arg("info").output().await
            .map_err(|e| format!("slipstream info 실패: {e}"))?;
        let raw = String::from_utf8_lossy(&out.stdout).to_string();
        let (endpoint, server) = parse_info(&raw);
        Ok(RemoteState { running: false, endpoint, password: None, server, pid: None, error: None, connecting: false, target: None, mode: None })
    }
}

impl Default for RemoteHost { fn default() -> Self { Self::new() } }
