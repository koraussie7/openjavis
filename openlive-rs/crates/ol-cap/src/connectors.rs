// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! ol-cap::connectors — 커넥터 등록소.
//!
//! MCP(Model Context Protocol), 파일 시스템, 데이터베이스 등 외부 데이터
//! 소스와의 연결 정보를 관리한다.

use serde::{Deserialize, Serialize};

/// 커넥터 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectorKind {
    /// MCP 서버
    Mcp,
    /// 로컬 파일 시스템
    FileSystem,
    /// 데이터베이스
    Database,
    /// HTTP API
    HttpApi,
}

/// 커넥터 등록 항목.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Connector {
    pub id: String,
    pub kind: ConnectorKind,
    pub name: String,
    #[serde(default)]
    pub endpoint: String,
    #[serde(default)]
    pub enabled: bool,
}

/// 커넥터 등록소.
#[derive(Debug, Clone, Default)]
pub struct ConnectorRegistry {
    connectors: Vec<Connector>,
}

impl ConnectorRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, conn: Connector) {
        if !self.connectors.iter().any(|c| c.id == conn.id) {
            self.connectors.push(conn);
        }
    }

    pub fn find(&self, id: &str) -> Option<&Connector> {
        self.connectors.iter().find(|c| c.id == id)
    }

    pub fn by_kind(&self, kind: ConnectorKind) -> Vec<&Connector> {
        self.connectors.iter().filter(|c| c.kind == kind).collect()
    }

    pub fn all(&self) -> &[Connector] {
        &self.connectors
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_and_find() {
        let mut reg = ConnectorRegistry::new();
        reg.register(Connector { id: "mcp-1".into(), kind: ConnectorKind::Mcp, name: "MCP Server".into(), endpoint: "stdio".into(), enabled: true });
        assert!(reg.find("mcp-1").is_some());
    }

    #[test]
    fn by_kind_filters() {
        let mut reg = ConnectorRegistry::new();
        reg.register(Connector { id: "fs-1".into(), kind: ConnectorKind::FileSystem, name: "FS".into(), endpoint: "/tmp".into(), enabled: true });
        reg.register(Connector { id: "mcp-1".into(), kind: ConnectorKind::Mcp, name: "MCP".into(), endpoint: "stdio".into(), enabled: true });
        let fs = reg.by_kind(ConnectorKind::FileSystem);
        assert_eq!(fs.len(), 1);
        assert_eq!(fs[0].id, "fs-1");
    }
}
