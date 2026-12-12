// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! ol-cap — Capabilities / connectors / skills registry (E4 전담).
//!
//! OpenLive 가 연동할 수 있는 외부 기능(음성, 화면 제어, 파일 시스템 등)과
//! 커넥터(MCP 등), 재사용 가능 스킬을 등록·조회한다.

pub mod capabilities;
pub mod connectors;
pub mod skills;

pub use capabilities::{Capability, CapabilityKind, CapabilityRegistry};
pub use connectors::{Connector, ConnectorRegistry};
pub use skills::{Skill, SkillRegistry};
