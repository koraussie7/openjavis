// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! ol-flow — FlowEvent 스트림 처리 엔진 (E4 전담).
//!
//! `ol-core::FlowEvent` 를 소비해 툴 호출 파이프라인, 상태 전이, 스트림
//! 종결을 처리한다. 실제 실행(툴 호출 등)은 호출측 콜백이 담당한다.

pub mod engine;

pub use engine::{FlowEngine, FlowResult};
