// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! OpenLive 핵심 타입 — **실제 Node 응답(golden/*.json)에서 추출한 스키마**.
//!
//! 원칙: 필드 이름은 TypeScript 응답과 1:1 이어야 UI 를 고치지 않는다.
//!       알 수 없는 필드는 무시하지 않고 보존한다(`extra`) — 드리프트 감지용.
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// GET /api/health
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Health {
    pub ok: bool,
}

/// GET /api/providers 의 항목
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub key_last4: String,
    pub has_key: bool,
    pub is_default: bool,
}

/// GET /api/settings
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub live_effort: String,
    pub live_provider_id: String,
    pub live_model: String,
    pub default_agent: String,
    pub default_agent_model: String,
    pub default_agent_effort: String,
    /// 관측된 응답에 등장하는 키(마스킹된 값)
    /// Node 는 값이 없을 때도 `cohereKey` 키를 포함해 내보낸다(항상 직렬화).
    #[serde(default)]
    pub cohere_key: String,
    /// 스키마 확장 대비
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, Value>,
}

/// GET /api/agents 의 항목
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub id: String,
    pub label: String,
    pub installed: bool,
    pub cred_state: String,
    #[serde(default)]
    pub version: String,
    pub wizard: bool,
    #[serde(default)]
    pub login_command: String,
    pub can_install: bool,
    #[serde(default)]
    pub install_command: String,
    pub can_uninstall: bool,
    pub can_logout: bool,
    pub can_update: bool,
    pub hidden: bool,
    #[serde(default)]
    pub sessions: String,
    #[serde(default)]
    pub home: String,
}

/// GET /api/flow/config — config 는 중첩이 깊고 자주 변하므로 `Value` 로 보존한다.
/// (P5 플로우 이식 시 구체 타입으로 승격)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FlowConfig {
    pub config: Value,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn golden(name: &str) -> String {
        // golden/ 은 저장소 루트(openjavis_rust/golden)에 있다.
        let p = format!("{}/../../golden/{}", env!("CARGO_MANIFEST_DIR"), name);
        std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("golden {p}: {e}"))
    }

    #[test]
    fn health_matches_golden() {
        let v: Health = serde_json::from_str(&golden("health.json")).unwrap();
        assert!(v.ok);
    }

    #[test]
    fn providers_match_golden() {
        let v: Vec<Provider> = serde_json::from_str(&golden("providers.json")).unwrap();
        assert!(!v.is_empty(), "providers 목록이 비어 있으면 안 된다");
        assert!(v.iter().all(|p| !p.id.is_empty() && !p.kind.is_empty()));
    }

    #[test]
    fn settings_match_golden() {
        let v: Settings = serde_json::from_str(&golden("settings.json")).unwrap();
        assert!(!v.live_provider_id.is_empty() || !v.default_agent.is_empty());
    }

    #[test]
    fn agents_match_golden() {
        let v: Vec<AgentInfo> = serde_json::from_str(&golden("agents.json")).unwrap();
        assert!(!v.is_empty());
        assert!(v.iter().any(|a| a.id == "codex" || a.id == "claude"));
    }

    #[test]
    fn flow_config_matches_golden() {
        let v: FlowConfig = serde_json::from_str(&golden("flow_config.json")).unwrap();
        assert!(v.config.is_object());
    }

    #[test]
    fn roundtrip_preserves_fields() {
        let raw = golden("providers.json");
        let typed: Vec<Provider> = serde_json::from_str(&raw).unwrap();
        let back = serde_json::to_value(&typed).unwrap();
        let orig: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(back, orig, "직렬화 왕복이 원본과 달라졌다");
    }
}
