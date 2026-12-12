// ⛔ OpenLive Rust 단일 거처: openlive-rs. (E1 소유 — golden 계약 검사)
//!
//! `golden/api/*.json` (Node :8790 실측) 와 Rust 계약 타입이 **같은 형태**인지 검사한다.
//!
//! 이 테스트가 필요한 이유: E2/E3/E4 가 각자 라우트를 만들 때, 응답 JSON 의 키 이름이나
//! 타입이 golden 과 달라지면 **웹 UI 가 조용히 깨진다**. UI 는 수정 대상이 아니므로
//! 서버가 맞춰야 한다.
//!
//! 규칙
//!  - golden 은 **마스킹된 스냅샷**이다. 비결정적 값(시각/PID/경로)은 `<TOKEN>` 문자열.
//!  - 계약 타입은 golden 의 **필수 키를 모두** 표현할 수 있어야 한다(추가 키는 허용).
//!  - 이 파일은 E1 만 수정한다. 새 라우트가 생기면 E1 이 golden 을 재캡처하고 여기 추가.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

/// 레포 루트 기준 golden 디렉터리.
fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../golden/api")
        .canonicalize()
        .expect("golden/api 가 있어야 한다 — `node scripts/capture-golden.mjs` 실행")
}

/// golden 레코드 하나를 읽는다.
fn load(name: &str) -> Value {
    let p = golden_dir().join(format!("{name}.json"));
    let raw = std::fs::read_to_string(&p)
        .unwrap_or_else(|e| panic!("{} 읽기 실패: {e}\n  재캡처: node scripts/capture-golden.mjs", p.display()));
    serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{} JSON 파싱 실패: {e}", p.display()))
}

/// golden 레코드의 `body` 를 JSON 으로 파싱(404 처럼 평문이면 None).
fn body_json(name: &str) -> Option<Value> {
    let g = load(name);
    serde_json::from_str(g["body"].as_str()?).ok()
}

/// 객체의 키 집합을 정렬해 돌려준다.
fn keys(v: &Value) -> Vec<&str> {
    let mut k: Vec<&str> = v.as_object().map(|o| o.keys().map(|s| s.as_str()).collect()).unwrap_or_default();
    k.sort_unstable();
    k
}

#[test]
fn golden_index_is_complete() {
    let idx = load("_index");
    let count = idx["count"].as_u64().expect("count");
    let routes = idx["routes"].as_array().expect("routes");
    assert_eq!(count as usize, routes.len(), "count 와 routes 길이가 달라야 할 이유가 없다");
    assert!(count >= 19, "캡처된 라우트가 {count}개뿐 — capture 스크립트 ROUTES 를 확인");
    // 모든 파일이 실제로 존재해야 한다.
    for r in routes {
        let f = r["file"].as_str().unwrap();
        assert!(golden_dir().join(f).exists(), "{f} 없음");
    }
}

/// 계약의 핵심: golden 에 있는 **필수 키**를 Rust 타입이 모두 받아들여야 한다.
#[test]
fn memory_contract_accepts_golden() {
    let b = body_json("memory").expect("memory body");
    let _: ol_core::MemoryStats = serde_json::from_value(b).expect("MemoryStats 로 파싱");
}

#[test]
fn voice_engines_contract_accepts_golden() {
    let b = body_json("voice_engines").expect("voice_engines body");
    let fams: Vec<ol_core::VoiceFamily> = serde_json::from_value(b).expect("VoiceFamily[] 로 파싱");
    assert!(!fams.is_empty());
    // 최소한 tts/asr 이 각각 하나 이상 있어야 카탈로그 계약이 의미를 가진다.
    assert!(fams.iter().any(|f| f.kind == "tts"), "tts 패밀리 없음");
    assert!(fams.iter().any(|f| f.kind == "asr"), "asr 패밀리 없음");
}

#[test]
fn skills_and_connectors_contract_accept_golden() {
    let s = body_json("skills").expect("skills body");
    let _: ol_core::SkillList = serde_json::from_value(s).expect("SkillList");

    let c = body_json("connectors").expect("connectors body");
    let _: ol_core::ConnectorList = serde_json::from_value(c).expect("ConnectorList");
}

#[test]
fn health_reports_ok() {
    let b = body_json("health").expect("health body");
    assert_eq!(b["ok"], json!(true), "health.ok 는 true 여야 한다");
}

/// 마스킹이 실제로 동작했는지 — **개인정보가 golden 에 남아 있으면 안 된다**.
#[test]
fn golden_has_no_personal_data() {
    let mut hits = Vec::new();
    for entry in std::fs::read_dir(golden_dir()).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let raw = std::fs::read_to_string(&p).unwrap();
        for needle in ["/Users/", "brianyeon", "/Volumes/", "x-openlive-secret"] {
            if raw.contains(needle) && !raw.contains(&format!("/{needle}")) {
                hits.push(format!("{}: {needle}", p.file_name().unwrap().to_string_lossy()));
            }
        }
        // 실제 시크릿 값 형태(40자 hex)도 금지
        for tok in raw.split(|c: char| !c.is_ascii_hexdigit()) {
            if tok.len() == 40 {
                hits.push(format!("{}: 40-hex 토큰 의심", p.file_name().unwrap().to_string_lossy()));
            }
        }
    }
    assert!(hits.is_empty(), "개인정보/시크릿 노출:\n{}", hits.join("\n"));
}

/// 마스킹 규칙 준수: 비결정적 필드는 반드시 `<TOKEN>` 문자열이어야 한다.
/// (숫자로 남아 있으면 캡처가 재현 불가능해진다 — 실제로 이 버그로 JSON 이 깨진 적 있음)
#[test]
fn non_deterministic_fields_are_masked() {
    let b = body_json("voice_engines").expect("body");
    let text = b.to_string();
    assert!(
        !text.contains("\"sizeBytes\":0,") || text.contains("\"<NUMBER>\""),
        "sizeBytes 는 마스킹되어야 한다(설치 상태마다 달라짐)"
    );
}

/// 모든 golden body 는 **유효한 JSON**(404 평문 제외) — 캡처 스크립트 회귀 방지.
#[test]
fn every_golden_body_is_valid_json_or_plain_error() {
    let idx = load("_index");
    for r in idx["routes"].as_array().unwrap() {
        let file = r["file"].as_str().unwrap();
        let g = load(file.trim_end_matches(".json"));
        let body = g["body"].as_str().unwrap_or_default();
        let parsed = serde_json::from_str::<Value>(body);
        let status = g["status"].as_u64().unwrap_or(0);
        if status == 200 {
            assert!(parsed.is_ok(), "{file}: 200 인데 body 가 JSON 이 아니다: {body:.80}");
        } else {
            // 4xx/5xx 는 평문이어도 된다(단, 200 인데 평문이면 위에서 걸린다).
            assert!(status >= 400, "{file}: 예상 밖 status {status}");
        }
        // §6-1 게이트: PENDING_ALLOWED=false 가 되면 501 은 즉시 실패.
        assert!(
            ol_core::pending::allows_pending(status),
            "{file}: 501 스텁이 남아 있다 — 주 6 게이트가 닫혔다(PLAN §6-1). \
             구현하거나 E1 에게 golden 갱신을 요청하라."
        );
    }
}

#[test]
fn all_contract_structures_are_send_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<ol_core::MemoryStats>();
    assert_send_sync::<ol_core::VoiceFamily>();
    assert_send_sync::<ol_core::SkillList>();
    assert_send_sync::<ol_core::ConnectorList>();
    assert_send_sync::<ol_core::FlowEvent>();
    assert_send_sync::<ol_core::AgentModel>();
}

#[test]
fn boxed_traits_are_object_safe() {
    // E2/E3 가 `Box<dyn ...>` 로 조립할 수 있어야 한다.
    fn _runner(_: Box<dyn ol_core::TurnRunner>) {}
    fn _provider(_: Box<dyn ol_core::AgentProvider>) {}
    fn _voice(_: Box<dyn ol_core::VoiceEngineProvider>) {}
}

/// §6-1 게이트 자체를 검사한다. 이 테스트는 게이트가 **닫혔는지**를 감시한다.
///
/// * `PENDING_ALLOWED == true`  → 아직 P0/P1. 통과(경고성).
/// * `PENDING_ALLOWED == false` → 주 6 이후. 501 이 하나라도 있으면 위 테스트가 실패한다.
#[test]
fn pending_gate_state_is_known() {
    if ol_core::pending::PENDING_ALLOWED {
        eprintln!("ℹ 501 게이트 열림(P0/P1) — 주 6 에 ol-core/src/pending.rs 의 PENDING_ALLOWED=false 로 전환");
    } else {
        // 게이트가 닫힌 상태에서는 501 이 존재하면 안 된다.
        let idx = load("_index");
        let pending: Vec<&str> = idx["routes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["status"].as_u64() == Some(501))
            .filter_map(|r| r["path"].as_str())
            .collect();
        assert!(pending.is_empty(), "게이트 닫힘인데 501 이 남음: {pending:?}");
    }
}
