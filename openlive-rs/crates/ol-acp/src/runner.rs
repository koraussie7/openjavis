// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! ol-acp::runner — `TurnRunner` 구현.
//!
//! `AcpRunner` 는 `AcpClient` 를 감싸서 동기 `TurnRunner` 계약을 만족시킨다.
//! tokio 런타임을 전용 스레드에서 돌리고, 이벤트는 mpsc 채널로 순서대로 emit 한다.
//! ol-memory 와 배선되어 턴 기록·응축을 수행한다.

use super::client::AcpClient;
use ol_live::SseEvent;
use ol_live::TurnRunner;
use ol_memory::MemoryHooks;
use std::sync::Arc;
use tokio::sync::Mutex as AsyncMutex;

/// `AcpRunner` — `TurnRunner` 구현. tokio 런타임을 자체 보유해 동기 계약을 만족시킨다.
pub struct AcpRunner {
    cmd: super::client::AcpCommand,
    cwd: String,
    client: Arc<AsyncMutex<Option<AcpClient>>>,
    /// 선택적 기억 훅. `None` 이면 기존과 완전히 동일하게 동작한다(무회귀).
    memory: Option<Arc<std::sync::Mutex<MemoryHooks>>>,
}

impl AcpRunner {
    pub fn new(cmd: super::client::AcpCommand, cwd: impl Into<String>) -> Self {
        Self {
            cmd,
            cwd: cwd.into(),
            client: Arc::new(AsyncMutex::new(None)),
            memory: None,
        }
    }

    /// 기억 훅을 붙인 러너. 첫 턴에 whisper 1회 주입, 턴마다 기록,
    /// 러너 드롭(=세션 종료) 시 파이프라인 실행.
    pub fn with_memory(
        cmd: super::client::AcpCommand,
        cwd: impl Into<String>,
        hooks: MemoryHooks,
    ) -> Self {
        let mut r = Self::new(cmd, cwd);
        r.memory = Some(Arc::new(std::sync::Mutex::new(hooks)));
        r
    }

    fn client_arc(&self) -> Arc<AsyncMutex<Option<AcpClient>>> {
        self.client.clone()
    }

    fn memory(&self) -> Option<Arc<std::sync::Mutex<MemoryHooks>>> {
        self.memory.clone()
    }
}

impl TurnRunner for AcpRunner {
    fn run(
        &self,
        text: &str,
        turn: u64,
        emit: &mut dyn FnMut(SseEvent),
    ) -> Option<String> {
        let _ = turn; // AcpRunner 는 세션당 클라이언트를 1개 유지하므로 turn 은 클라이언트 내에서 관리
        let text = text.to_string();
        let user_text = text.clone(); // 클로저 이동 후 기록 시 재사용
        // 턴 시작 시 기억 훅에서 whisper(기억 힌트)를 주입받아 프롬프트에 덧붙인다.
        let suffix_for_thread = self
            .memory
            .as_ref()
            .and_then(|h| h.lock().ok().map(|mut g| g.start_session()))
            .unwrap_or_default();
        let client = self.client_arc();

        // 중요: 서버 이벤트 루프(async) 안에서 `block_on` 하면 tokio 가 패닉한다
        // ("Cannot start a runtime from within a runtime"). 그래서 **전용 스레드**에서
        // 자기 런타임을 돌리고, 이벤트는 채널로 받아 순서대로 emit 한다.
        enum Item {
            Sse(SseEvent),
            Finished(String),
            Failed(String),
        }
        let (tx, rx) = std::sync::mpsc::channel::<Item>();
        let cmd = self.cmd.clone();
        let cwd = self.cwd.clone();
        let memory = self.memory();

        std::thread::spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(r) => r,
                Err(e) => {
                    let _ = tx.send(Item::Failed(e.to_string()));
                    return;
                }
            };
            let res = rt.block_on(async {
                let mut slot = client.lock().await;
                if slot.is_none() {
                    *slot = Some(
                    AcpClient::spawn(&cmd)
                        .await
                        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, format!("acp client spawn failed: {e}")))?,
                );
                }
                let mut collected = String::new();
                let c = slot.as_mut().unwrap();
                let r = c
                    .prompt_turn_hooked(&cwd, &text, &suffix_for_thread, |e| {
                        if let SseEvent::TextDelta { text } = &e {
                            collected.push_str(text);
                        }
                        let _ = tx.send(Item::Sse(e));
                    })
                    .await;
                r.map(|_| collected)
            });
            match res {
                Ok(collected) => {
                    let _ = tx.send(Item::Finished(collected));
                }
                Err(e) => {
                    let _ = tx.send(Item::Failed(format!("acp: {e}")));
                }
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
                            if let Some(s) = summary {
                                tool_summary.push_str(&format!("{tool}: {s} "));
                            } else {
                                tool_summary.push_str(tool);
                                tool_summary.push(' ');
                            }
                        }
                        _ => {}
                    }
                    emit(e);
                }
                Item::Finished(t) => {
                    if !t.is_empty() {
                        collected = t;
                    }
                }
                Item::Failed(msg) => {
                    emit(SseEvent::Error {
                        message: msg,
                        code: Some("acp_error".into()),
                    });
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

#[cfg(test)]
mod tests {
    use super::*;
    use ol_memory::WhisperMode;

    #[test]
    fn acp_runner_with_memory_records_and_condenses() {
        let hooks = MemoryHooks::new("openlive", WhisperMode::Off);
        let shared = Arc::new(std::sync::Mutex::new(hooks));
        for _ in 0..3 {
            shared.lock().unwrap().record_turn(
                "결제 모듈 분리 결정, 테스트도 추가",
                "분리했고 통합 테스트를 작성했습니다.",
                "",
            );
        }
        {
            let mut r = AcpRunner::with_memory(
                crate::AcpCommand::moltis_echo(),
                "/tmp",
                MemoryHooks::new("openlive", WhisperMode::Off),
            );
            r.memory = Some(shared.clone());
            assert!(r.memory().is_some());
        } // ← 여기서 end_session 실행
        let guard = shared.lock().unwrap();
        assert!(guard.index().condensations.len() >= 1, "세션 종료 시 응축이 일어나야 한다");
    }
}
