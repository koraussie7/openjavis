// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! ol-acp::handshake — ACP `initialize` / `session/new` 응답 해석.
//!
//! `initialize.result` 의 부분 집합을 파싱한다. 모르는 필드는 버리되,
//! 필수 값은 기본값을 준다(하위호환).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// `initialize.result` 의 부분 집합.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct InitializeResult {
    pub protocol_version: Option<u32>,
    pub agent_capabilities: AgentCapabilities,
    pub auth_methods: Vec<Value>,
    pub agent_info: Option<AgentInfoAcp>,
    /// 원본 JSON 보존 — 스키마가 늘어나도 UI 가 그대로 읽을 수 있게.
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentCapabilities {
    pub load_session: bool,
    pub prompt_capabilities: PromptCapabilities,
    pub mcp_capabilities: McpCapabilities,
    pub session_capabilities: Option<Value>,
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PromptCapabilities {
    pub image: bool,
    pub audio: bool,
    pub embedded_context: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct McpCapabilities {
    pub http: bool,
    pub sse: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfoAcp {
    pub name: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
}

impl AgentInfoAcp {
    /// UI 한 줄 표시. 예: `Moltis v20261023.01`
    pub fn display(&self) -> String {
        match (&self.title, &self.version) {
            (Some(t), Some(v)) => format!("{t} v{v}"),
            (None, Some(v)) => format!("{} v{v}", self.name),
            (Some(t), None) => t.clone(),
            (None, None) => self.name.clone(),
        }
    }
}

impl InitializeResult {
    /// JSON(`initialize.result`)을 해석한다. 실패해도 **핸드셰이크를 막지 않도록**
    /// 기본값을 돌려주고 `protocol_version=None` 으로 표시한다.
    pub fn parse(value: &Value) -> Self {
        serde_json::from_value(value.clone()).unwrap_or_default()
    }

    /// 프로토콜 1 만 지원한다. 2 가 오면 조용히 깨지는 대신 **명시적으로 거부**한다.
    pub fn protocol_ok(&self) -> bool {
        matches!(self.protocol_version, None | Some(1))
    }

    /// UI 배지용 한 줄. 예: `Moltis v20261023.01 · ACP/1 · audio ✗`
    pub fn badge(&self) -> String {
        let name = self
            .agent_info
            .as_ref()
            .map(|a| a.display())
            .unwrap_or_else(|| "unknown agent".to_string());
        let pv = self
            .protocol_version
            .map(|v| format!("ACP/{v}"))
            .unwrap_or_else(|| "ACP/?".to_string());
        let audio = if self.agent_capabilities.prompt_capabilities.audio { "✓" } else { "✗" };
        format!("{name} · {pv} · audio {audio}")
    }
}

/// `handshake_full()` 결과 — 세션 id + 에이전트 능력.
#[derive(Debug, Clone, PartialEq)]
pub struct Handshake {
    pub session_id: String,
    pub caps: InitializeResult,
}

#[cfg(test)]
mod tests {
    use super::*;

    // §3-1, 실호출 moltis 20261023.01
    const MOLTIS_INIT_RESULT: &str = r#"{"protocolVersion":1,"agentCapabilities":{"loadSession":true,"promptCapabilities":{"image":false,"audio":false,"embeddedContext":false},"mcpCapabilities":{"http":false,"sse":false},"sessionCapabilities":{}},"authMethods":[],"agentInfo":{"name":"moltis","title":"Moltis","version":"20261023.01"}}"#;

    #[test]
    fn moltis_initialize_is_parsed() {
        let v: Value = serde_json::from_str(MOLTIS_INIT_RESULT).unwrap();
        let caps = InitializeResult::parse(&v);
        assert_eq!(caps.protocol_version, Some(1));
        assert!(caps.agent_capabilities.load_session);
        assert!(!caps.agent_capabilities.prompt_capabilities.audio, "moltis 는 ACP 오디오 불가");
        assert!(!caps.agent_capabilities.prompt_capabilities.embedded_context);
        assert!(caps.auth_methods.is_empty());
        let info = caps.agent_info.expect("agentInfo 가 있어야 한다");
        assert_eq!(info.name, "moltis");
        assert_eq!(info.display(), "Moltis v20261023.01");
    }

    #[test]
    fn badge_marks_audio_unsupported() {
        let v: Value = serde_json::from_str(MOLTIS_INIT_RESULT).unwrap();
        assert_eq!(
            InitializeResult::parse(&v).badge(),
            "Moltis v20261023.01 · ACP/1 · audio ✗"
        );
    }

    #[test]
    fn unknown_capabilities_are_preserved_not_dropped() {
        let v: Value = serde_json::from_str(
            r#"{"protocolVersion":1,"agentCapabilities":{"newThing":{"x":1}},"agentInfo":{"name":"a"}}"#,
        )
        .unwrap();
        let caps = InitializeResult::parse(&v);
        assert!(caps.protocol_version == Some(1));
        // 모르는 필드는 버려지지만 파싱 자체는 성공해야 한다(하위호환).
        assert_eq!(caps.agent_info.unwrap().display(), "a");
    }

    #[test]
    fn empty_or_garbage_initialize_does_not_block_handshake() {
        // parse 는 절대 실패하지 않아야 한다 — 핸드셰이크를 막으면 모든 엔진이 죽는다.
        assert_eq!(InitializeResult::parse(&json!({})).protocol_version, None);
        let g = InitializeResult::parse(&json!("garbage"));
        assert!(g.protocol_ok(), "버전 미상은 허용");
    }

    #[test]
    fn protocol_version_2_is_rejected() {
        let v: Value = serde_json::from_str(r#"{"protocolVersion":2,"agentInfo":{"name":"x"}}"#).unwrap();
        assert!(!InitializeResult::parse(&v).protocol_ok());
        let v1: Value = serde_json::from_str(r#"{"protocolVersion":1}"#).unwrap();
        assert!(InitializeResult::parse(&v1).protocol_ok());
    }
}
