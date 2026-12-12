// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! OpenLive 핵심 타입 — **실제 Node 응답(golden/*.json)에서 추출한 스키마**.
//!
//! 원칙: 필드 이름은 TypeScript 응답과 1:1 이어야 UI 를 고치지 않는다.
//!       알 수 없는 필드는 무시하지 않고 보존한다(`extra`) — 드리프트 감지용.
pub mod pending;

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

// ══════════════════════════════════════════════════════════════════
// Phase 0 — 공유 계약 (4 에이전트가 **동시에** 의존하는 유일한 surface)
//
// 규칙: 이 트레이트의 시그니처는 E1 만 바꾼다. E2/E3/E4 는 구현만 한다.
//       함수를 하나 추가하려면 E1 에 요청해 "계약 변경" 커밋으로 처리한다.
// ══════════════════════════════════════════════════════════════════

use std::future::Future;
use std::pin::Pin;

/// 비동기 박싱 — 트레이트 객체로 다루기 위해 고정한다.
///
/// (Rust 1.75+ 의 `async fn in trait` 는 트레이트 객체와 호환되지 않아,
///  `dyn TurnRunner` 로 조립해야 하는 E2 를 위해 명시적 box 를 쓴다.)
pub type BoxFut<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// SSE 스트림 이벤트 — `ol-live::SseEvent` 의 계약 부분.
///
/// E3(ol-live)가 실제 타입을 정의하고, E2(ol-server)는 이 계약으로만 조립한다.
/// variant 추가는 계약 변경 — UI 렌더러가 모르는 이벤트를 조용히 무시하면 안 되기 때문.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FlowEvent {
    /// 에이전트의 텍스트 조각
    TextDelta { text: String },
    /// 툴 호출 시작 — `summary` 는 사용자용 한 줄
    ToolStart { tool: String, summary: Option<String> },
    /// 툴 호출 종료. `ok=false` 면 `error` 에 사유
    ToolDone { tool: String, ok: bool, error: Option<String> },
    /// 처리 중 상태(status line)
    Status { text: String },
    /// 턴 종료
    Done,
    /// 오류 — 스트림은 이 이벤트 뒤에 닫힌다
    Error { message: String, code: Option<String> },
}

/// 턴 실행기 — E3(ol-acp)가 구현, E2(ol-server)가 호출.
///
/// 동기 시그니처인 이유: 서버의 이벤트 루프(async) 안에서 `block_on` 하면
/// tokio 가 패닉한다("Cannot start a runtime from within a runtime").
/// 구현체는 내부적으로 전용 스레드+런타임을 쓰고, 이 경계는 동기로 유지한다.
pub trait TurnRunner: Send + Sync {
    /// 한 턴을 실행하고 최종 응답 텍스트를 돌려준다.
    ///
    /// `turn` 은 0-based 턴 번호(세션 누적 상태·기억 트리거용).
    /// 이벤트는 발생 순서대로 `emit` 으로 전달해야 한다(순서 보장은 구현 책임).
    fn run(&self, text: &str, turn: u64, emit: &mut dyn FnMut(FlowEvent)) -> Option<String>;

    /// 세션 종료 훅. 기본 구현은 no-op.
    ///
    /// 기억 파이프라인(E3 `ol-memory`)이나 정리 작업이 여기 붙는다.
    fn finish(&self) -> BoxFut<'_, ()> {
        Box::pin(async {})
    }

    /// UI 표시용 이름. 예: `claude-code`, `codex`
    fn provider(&self) -> &'static str;
}

/// 에이전트 모델 정보 — `GET /agents/models?agent=`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentModel {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default)]
    pub meta: Value,
}

/// 에이전트 프로바이더 — E3(ol-acp)가 구현, E2 가 4종을 조립.
pub trait AgentProvider: Send + Sync {
    /// 0-based 턴을 수행하는 러너를 만든다.
    fn turn_runner(&self, cwd: &str) -> Box<dyn TurnRunner>;

    /// 사용 가능한 모델 목록. 에이전트 CLI 를 spawn 할 수 있으므로 느릴 수 있다.
    fn list_models(&self) -> BoxFut<'_, Result<Vec<AgentModel>, String>>;

    /// 프로바이더 식별자(`claude-code`, `codex`, `moltis`, `echo`)
    fn id(&self) -> &'static str;
}

/// TTS/STT 엔진 능력 — `GET /voice/engines` 의 항목(= golden/api/voice_engines.json)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceVariant {
    pub id: String,
    /// 정렬·표시용 이름
    pub name: String,
    #[serde(default, alias = "legacyId")]
    pub legacy_id: Option<String>,
    pub runnable: bool,
    pub installed: bool,
    #[serde(default)]
    pub languages: Vec<String>,
    /// golden 은 마스킹 시 `"<NUMBER>"` 문자열을 쓰므로 숫자/문자열 둘 다 받는다.
    /// (마스킹 없이 캡처하면 값이 호스트마다 달라 golden 이 무의미해진다.)
    #[serde(default, deserialize_with = "de_u64_or_masked")]
    pub size_bytes: u64,
    #[serde(default)]
    pub quality: String,
    #[serde(default)]
    pub license: Option<String>,
}

/// 카탈로그 패밀리 — `VoiceCatalog` 의 항목.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceFamily {
    pub family: String,
    /// `tts` | `asr` | `speaker` | `addressee`
    pub kind: String,
    pub name: String,
    pub variants: Vec<VoiceVariant>,
}

/// 음성 엔진 제공자 — E4(ol-voice)가 구현.
///
/// `run_chain` 같은 **순수 규칙**은 이 트레이트 밖에 있다(결정론적이어야 하므로).
/// 이 트레이트는 "지금 무엇이 가능한가"라는 **상태 조회**와 **합성 실행**만 담당한다.
pub trait VoiceEngineProvider: Send + Sync {
    /// 이 호스트에서 쓸 수 있는 엔진 카탈로그.
    fn catalog(&self) -> BoxFut<'_, Vec<VoiceFamily>>;

    /// 텍스트 → 오디오. 실패하면 사유 문자열.
    ///
    /// 엔진 선택(사다리)은 호출측이 `ol_voice::resolve_tts_chain` 으로 결정해
    /// `engine` 으로 넘긴다 — 이 트레이트는 **한 엔진만** 책임진다.
    fn synthesize(
        &self,
        engine: &str,
        text: &str,
        voice: Option<&str>,
    ) -> BoxFut<'_, Result<Vec<u8>, String>>;

    /// 오디오 → 텍스트.
    fn transcribe(&self, engine: &str, audio: &[u8]) -> BoxFut<'_, Result<String, String>>;
}

// ── 조회 응답 계약 ─────────────────────────────────────────
// 아래는 golden/api/*.json 실측 스키마. E4/E2 가 각자 만들지만 형태는 여기서 고정한다.

/// `GET /memory` — 컨텍스트 예산 현황
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryStats {
    pub budget: u64,
    pub used: u64,
    pub max: u64,
    #[serde(default)]
    pub notes: Vec<Value>,
}

/// `GET /edits`, `GET /reminders` — 공통 봉투
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemList {
    pub items: Vec<Value>,
}

/// `GET /skills`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillList {
    #[serde(default)]
    pub dir: Option<String>,
    #[serde(default)]
    pub problems: Vec<String>,
    pub skills: Vec<Value>,
}

/// `GET /connectors`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectorList {
    pub connectors: Vec<Value>,
    #[serde(default)]
    pub problems: Vec<String>,
}

/// `42` 또는 `"<NUMBER>"`(마스킹 토큰) 를 받아 u64 로. 마스킹된 값은 0.
///
/// golden 은 비결정적 숫자를 `<NUMBER>` 문자열로 마스킹한다(`scripts/capture-golden.mjs`).
/// 계약 타입이 이를 수용하지 못하면 카탈로그 전체가 역직렬화 실패한다(실제로 발생).
fn de_u64_or_masked<'de, D>(d: D) -> Result<u64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::{self, Deserialize};
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum NumOrMasked {
        Num(u64),
        Masked(String),
        Float(f64),
    }
    match NumOrMasked::deserialize(d)? {
        NumOrMasked::Num(n) => Ok(n),
        NumOrMasked::Masked(_) => Ok(0), // 마스킹됨 = 값 미상
        NumOrMasked::Float(f) => Ok(f as u64),
    }
}

#[cfg(test)]
mod contract_tests {
    use super::*;

    /// 계약 JSON 은 golden 과 **키 이름이 같아야** 한다(UI 무수정).
    #[test]
    fn memory_stats_matches_golden_shape() {
        let g: Value = serde_json::from_str(
            include_str!("../../../golden/api/memory.json"),
        )
        .unwrap();
        let body: Value = serde_json::from_str(g["body"].as_str().unwrap()).unwrap();
        let parsed: MemoryStats = serde_json::from_value(body.clone()).unwrap();
        assert_eq!(parsed.budget, 2000);
        // 역직렬화 후 다시 JSON 으로 만들어도 키 집합이 보존되어야 한다.
        let back = serde_json::to_value(&parsed).unwrap();
        let mut a: Vec<&String> = body.as_object().unwrap().keys().collect();
        let mut b: Vec<&String> = back.as_object().unwrap().keys().collect();
        a.sort();
        b.sort();
        assert_eq!(a, b);
    }

    #[test]
    fn voice_catalog_roundtrip_from_golden() {
        let g: Value =
            serde_json::from_str(include_str!("../../../golden/api/voice_engines.json")).unwrap();
        let body: &str = g["body"].as_str().unwrap();
        let fams: Vec<VoiceFamily> = serde_json::from_str(body).unwrap();
        assert!(!fams.is_empty());
        // kind 는 tts/asr 둘 다 존재해야 한다.
        assert!(fams.iter().any(|f| f.kind == "tts"));
        assert!(fams.iter().any(|f| f.kind == "asr"));
        // variant 의 필수 필드가 살아 있어야 한다.
        let v = &fams[0].variants[0];
        assert!(!v.id.is_empty());
    }

    #[test]
    fn flow_event_serializes_with_snake_case_type() {
        let e = FlowEvent::ToolStart {
            tool: "bash".into(),
            summary: Some("ls".into()),
        };
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["type"], "tool_start");
        assert_eq!(v["tool"], "bash");
    }

    #[test]
    fn flow_event_roundtrip_all_variants() {
        let all = [
            FlowEvent::TextDelta { text: "a".into() },
            FlowEvent::ToolStart { tool: "t".into(), summary: None },
            FlowEvent::ToolDone { tool: "t".into(), ok: true, error: None },
            FlowEvent::Status { text: "s".into() },
            FlowEvent::Done,
            FlowEvent::Error { message: "e".into(), code: None },
        ];
        for e in all {
            let s = serde_json::to_string(&e).unwrap();
            let back: FlowEvent = serde_json::from_str(&s).unwrap();
            assert_eq!(back, e);
        }
    }

    /// 계약은 **추가 필드를 버리지 않는다** — 서버가 새 필드를 보내도 UI/Rust 가 깨지지 않게.
    #[test]
    fn unknown_fields_are_tolerated() {
        let m: MemoryStats = serde_json::from_str(
            r#"{"budget":1,"used":0,"max":2,"notes":[],"futureField":true}"#,
        )
        .unwrap();
        assert_eq!(m.max, 2);
    }
}
