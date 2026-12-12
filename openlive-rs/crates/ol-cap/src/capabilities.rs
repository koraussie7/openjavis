// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! ol-cap::capabilities — 기능 등록소.
//!
//! OpenLive 가 제공/연동할 수 있는 기능(음성 합성, 음성 인식, 화면 제어 등)을
//! 정의하고 등록·조회한다.

use serde::{Deserialize, Serialize};

/// 기능 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CapabilityKind {
    /// TTS (텍스트 → 음성)
    Tts,
    /// STT (음성 → 텍스트)
    Stt,
    /// VAD (음성 활동 감지)
    Vad,
    /// 화면 제어 (컴퓨터 사용)
    ComputerControl,
    /// 파일 시스템
    FileSystem,
    /// 메모리/기억
    Memory,
}

/// 하나의 기능 등록 항목.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Capability {
    pub id: String,
    pub kind: CapabilityKind,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub available: bool,
}

/// 기능 등록소.
#[derive(Debug, Clone, Default)]
pub struct CapabilityRegistry {
    capabilities: Vec<Capability>,
}

impl CapabilityRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, cap: Capability) {
        if !self.capabilities.iter().any(|c| c.id == cap.id) {
            self.capabilities.push(cap);
        }
    }

    pub fn find(&self, id: &str) -> Option<&Capability> {
        self.capabilities.iter().find(|c| c.id == id)
    }

    pub fn by_kind(&self, kind: CapabilityKind) -> Vec<&Capability> {
        self.capabilities.iter().filter(|c| c.kind == kind).collect()
    }

    pub fn all(&self) -> &[Capability] {
        &self.capabilities
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_and_find() {
        let mut reg = CapabilityRegistry::new();
        reg.register(Capability { id: "tts-1".into(), kind: CapabilityKind::Tts, name: "Edge TTS".into(), version: "1".into(), available: true });
        assert!(reg.find("tts-1").is_some());
        assert!(reg.find("nonexistent").is_none());
    }

    #[test]
    fn by_kind_filters() {
        let mut reg = CapabilityRegistry::new();
        reg.register(Capability { id: "tts-1".into(), kind: CapabilityKind::Tts, name: "A".into(), version: "1".into(), available: true });
        reg.register(Capability { id: "stt-1".into(), kind: CapabilityKind::Stt, name: "B".into(), version: "1".into(), available: true });
        let tts = reg.by_kind(CapabilityKind::Tts);
        assert_eq!(tts.len(), 1);
        assert_eq!(tts[0].id, "tts-1");
    }

    #[test]
    fn duplicate_id_not_registered() {
        let mut reg = CapabilityRegistry::new();
        reg.register(Capability { id: "x".into(), kind: CapabilityKind::Tts, name: "A".into(), version: "1".into(), available: true });
        reg.register(Capability { id: "x".into(), kind: CapabilityKind::Stt, name: "B".into(), version: "1".into(), available: true });
        assert_eq!(reg.all().len(), 1);
    }
}
