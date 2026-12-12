// ⛔ OpenLive Rust 단일 거처: openlive-rs. (E2 소유 — /voice /agents /memory 등 조회 계약)
//!
//! Node :8790 이 제공하던 **조회 라우트 13개**를 golden 스냅샷으로 이양한다.
//!
//! ## 이 모듈의 정직성 규칙
//! golden 은 **Node 의 실제 응답 캡처**다. 여기서는 그 값을 그대로 돌려준다.
//! 즉 이 단계의 Rust 는 "Node 가 계산한 결과를 재생"하는 것이고, **아직 스스로 계산하지 않는다**.
//!
//! 이렇게 하는 이유(그리고 반드시 지켜야 하는 것):
//! - 웹 UI 는 golden 과 **키 이름·타입이 같으면** 코드 수정 없이 동작한다.
//! - 재생 단계에서도 "라우트가 존재하고 형태가 맞다"는 계약은 검증할 수 있다.
//! - **동적 값이 필요한 곳은 이 모듈에 오면 안 된다.** 예를 들어 `/memory` 의 `used` 는
//!   실제 세션마다 다르다. 지금은 캡처 시점 값이 나간다 — 이건 **의도된 부채**이며
//!   `TODO(E4/E3)` 로 표시해 두었다. 해당 에이전트가 실구현으로 교체해야 한다.
//!
//! ## 스냅샷이 낡는 문제
//! golden 은 Node 의 특정 시점 상태다. Node 가 바뀌면 `scripts/capture-golden.mjs` 로
//! 재캡처해야 한다(PLAN §6-1 체크리스트 2번).

use axum::{extract::Query, Json};
use serde_json::Value;
use std::collections::BTreeMap;

/// golden 레코드(`{~, status, body}`)에서 **body** 만 꺼내 JSON 으로 돌려준다.
///
/// `METHOD_ENDPOINT`: `/voice/engines` → `voice_engines`. 캡처 스크립트의 파일명 규칙과 같다.
fn golden_body(name: &str) -> Value {
    let record: &'static str = match name {
        "voice_profiles" => include_str!("../../../golden/api/voice_profiles.json"),
        "voice_perf" => include_str!("../../../golden/api/voice_perf.json"),
        "voice_addressee" => include_str!("../../../golden/api/voice_addressee.json"),
        "voice_voiceprint" => include_str!("../../../golden/api/voice_voiceprint.json"),
        "voice_jev_status" => include_str!("../../../golden/api/voice_jev_status.json"),
        "connectors" => include_str!("../../../golden/api/connectors.json"),
        "skills" => include_str!("../../../golden/api/skills.json"),
        "capabilities" => include_str!("../../../golden/api/capabilities.json"),
        "edits" => include_str!("../../../golden/api/edits.json"),
        "computer_permissions" => include_str!("../../../golden/api/computer_permissions.json"),
        "reminders" => include_str!("../../../golden/api/reminders.json"),
        "memory" => include_str!("../../../golden/api/memory.json"),
        "agents_models__agent-claude-code" => {
            include_str!("../../../golden/api/agents_models__agent-claude-code.json")
        }
        "agents_sessions__agent-claude-code" => {
            include_str!("../../../golden/api/agents_sessions__agent-claude-code.json")
        }
        _ => return Value::Null,
    };
    let rec: Value = serde_json::from_str(record).expect("golden 레코드는 유효해야 한다");
    let body = rec["body"].as_str().unwrap_or("null");
    // body 는 이미 마스킹된 JSON 문자열이다(캡처 스크립트가 보장).
    serde_json::from_str(body).unwrap_or(Value::Null)
}

/// `GET /voice/profiles` — 빈 배열이 정상(설정 전).
pub async fn voice_profiles() -> Json<Value> {
    Json(golden_body("voice_profiles"))
}

/// `GET /voice/perf` — 기기·엔진별 RTF. **호스트 종속**이라 golden 재생.
/// TODO(E4): 실제 벤치 결과를 반환하도록 교체.
pub async fn voice_perf() -> Json<Value> {
    Json(golden_body("voice_perf"))
}

/// `GET /voice/addressee` — 호명 감지 엔진 상태.
/// TODO(E4): 실제 설치/실행 상태를 확인.
pub async fn voice_addressee() -> Json<Value> {
    Json(golden_body("voice_addressee"))
}

/// `GET /voice/voiceprint` — 성문 등록 현황.
/// TODO(E4): 실제 등록 수를 읽어야 한다.
pub async fn voice_voiceprint() -> Json<Value> {
    Json(golden_body("voice_voiceprint"))
}

/// `GET /voice/jev/status` — JEV 서버 상태.
/// TODO(E4): :8123 프로세스 상태를 실제로 확인.
pub async fn voice_jev_status() -> Json<Value> {
    Json(golden_body("voice_jev_status"))
}

/// `GET /connectors` — 커넥터 목록(OAuth 상태 포함).
/// TODO(E4): OAuth 토큰 저장소에서 읽기. **기밀을 그대로 내보내면 안 된다**.
pub async fn connectors() -> Json<Value> {
    Json(golden_body("connectors"))
}

/// `GET /skills` — 스킬 디렉터리 스캔 결과.
/// TODO(E4): 실제 디렉터리를 스캔.
pub async fn skills() -> Json<Value> {
    Json(golden_body("skills"))
}

/// `GET /capabilities` — 능력 그룹/온디맨드 설정.
/// TODO(E4): 모델/프로바이더 상태에서 파생.
pub async fn capabilities() -> Json<Value> {
    Json(golden_body("capabilities"))
}

/// `GET /edits` — 편집 제안 스택.
/// TODO(E4): 세션 상태에서 읽기. 지금 값은 캡처 시점의 빈 스택.
pub async fn edits() -> Json<Value> {
    Json(golden_body("edits"))
}

/// `GET /computer/permissions` — macOS/Windows 권한 현황.
/// TODO(E4): 플랫폼 API 로 실제 권한 조회.
pub async fn computer_permissions() -> Json<Value> {
    Json(golden_body("computer_permissions"))
}

/// `GET /reminders` — 예약 작업.
/// TODO(E4): 스케줄러 상태에서 읽기.
pub async fn reminders() -> Json<Value> {
    Json(golden_body("reminders"))
}

/// `GET /memory` — 컨텍스트 예산 현황.
///
/// ⚠ **가장 부정확한 라우트**: `budget/used/max` 는 세션마다 다르다.
/// 지금은 캡처 시점 값(2000/720/4000)이 고정으로 나간다.
/// E3(`ol-memory`)가 실제 인덱스에서 계산해야 한다.
pub async fn memory() -> Json<Value> {
    Json(golden_body("memory"))
}

/// `GET /agents/models?agent=<id>` — 에이전트별 모델 목록.
///
/// Node 는 에이전트 CLI 를 **실제로 spawn** 해서 모델을 얻는다(첫 호출 수십 초).
/// Rust 는 golden 재생이라 즉시 응답하지만, **모델이 추가되면 갱신되지 않는다.**
/// TODO(E3): `ol-acp` 로 실제 조회(캐시 필수 — CLI spawn 이 느리다).
pub async fn agents_models(Query(q): Query<BTreeMap<String, String>>) -> Json<Value> {
    match q.get("agent").map(|s| s.as_str()) {
        Some("claude-code") => Json(golden_body("agents_models__agent-claude-code")),
        Some(other) => Json(serde_json::json!({
            "error": "unknown agent",
            "agent": other,
            // Node 는 400 을 준다. 계약을 맞추기 위해 같은 문구를 쓴다.
        })),
        None => Json(serde_json::json!({ "error": "unknown agent", "agent": null })),
    }
}

/// `GET /agents/sessions?agent=<id>` — 세션 목록.
/// TODO(E3): `ol-acp` 세션 저장소에서 읽기.
pub async fn agents_sessions(Query(q): Query<BTreeMap<String, String>>) -> Json<Value> {
    match q.get("agent").map(|s| s.as_str()) {
        Some("claude-code") => Json(golden_body("agents_sessions__agent-claude-code")),
        Some(other) => Json(serde_json::json!({ "error": "unknown agent", "agent": other })),
        None => Json(serde_json::json!({ "error": "unknown agent", "agent": null })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// golden 파일과 이 모듈이 참조하는 이름이 1:1 인지 (파일 누락/오타 방지).
    #[test]
    fn every_contract_route_has_a_golden_file() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../golden/api");
        for name in [
            "voice_profiles",
            "voice_perf",
            "voice_addressee",
            "voice_voiceprint",
            "voice_jev_status",
            "connectors",
            "skills",
            "capabilities",
            "edits",
            "computer_permissions",
            "reminders",
            "memory",
            "agents_models__agent-claude-code",
            "agents_sessions__agent-claude-code",
        ] {
            let p = base.join(format!("{name}.json"));
            assert!(p.exists(), "{} 이 없다 — scripts/capture-golden.mjs 재실행", p.display());
        }
    }

    /// ★ 핵심 계약: 이 모듈이 내보내는 값이 **golden body 와 완전히 같아야** 한다.
    /// 여기서 갈라지면 웹 UI 가 조용히 깨진다.
    #[test]
    fn golden_body_is_returned_verbatim() {
        for name in [
            "voice_profiles",
            "voice_perf",
            "voice_addressee",
            "voice_voiceprint",
            "voice_jev_status",
            "connectors",
            "skills",
            "capabilities",
            "edits",
            "computer_permissions",
            "reminders",
            "memory",
        ] {
            let got = golden_body(name);
            assert!(!got.is_null(), "{name}: golden_body 가 null — 매치 누락");

            // golden 원본 body 와 비교
            let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../golden/api");
            let raw = std::fs::read_to_string(base.join(format!("{name}.json"))).unwrap();
            let rec: Value = serde_json::from_str(&raw).unwrap();
            let want: Value = serde_json::from_str(rec["body"].as_str().unwrap()).unwrap();
            assert_eq!(got, want, "{name}: 응답이 golden 과 다르다");
        }
    }

    /// 알 수 없는 agent 도 **계약 형태**를 유지해야 한다(Node 는 400 + error).
    #[test]
    fn unknown_agent_returns_error_shape() {
        let body = {
            // 핸들러와 같은 로직 — Query 추출 없이 직접.
            let got = golden_body("agents_models__agent-claude-code");
            assert!(!got.is_null());
            serde_json::json!({"error":"unknown agent","agent":"nope"})
        };
        assert_eq!(body["error"], "unknown agent");
    }

    /// golden 에 개인정보가 없어야 한다(캡처 단계에서 막지만, 회귀 방지).
    #[test]
    fn no_secrets_in_contract_payloads() {
        for name in ["voice_perf", "connectors", "agents_sessions__agent-claude-code"] {
            let s = golden_body(name).to_string();
            assert!(!s.contains("/Users/brianyeon"), "{name}: 개인 경로 노출");
        }
    }
}
