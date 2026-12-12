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

pub mod client;
pub mod handshake;
pub mod protocol;
pub mod runner;

// 공개 API 재수출
pub use client::{AcpClient, AcpCommand};
pub use handshake::{AgentCapabilities, AgentInfoAcp, Handshake, InitializeResult, McpCapabilities, PromptCapabilities};
pub use protocol::{AcpUpdate, attach_memory, classify, finish_from, request, to_sse, Inbound, UpdateBody, Content};
pub use runner::AcpRunner;
