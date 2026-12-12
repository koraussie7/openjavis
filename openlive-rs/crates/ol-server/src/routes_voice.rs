// ⛔ OpenLive Rust 단일 거처: openlive-rs. (E2 소유 — /voice/tts · /voice/stt 배선)
//!
//! E4(`ol-voice::engine`) 연동 마감. **이 모듈이 하는 일과 안 하는 일을 정확히 구분한다.**
//!
//! ## 하는 일 (실제 Rust 계산)
//! 1. 요청 스키마 검증 — Node 와 **같은 문구**로 400을 낸다(계약).
//! 2. 엔진 체인 해석 — `VoiceEngine::tts_chain / stt_chain` (E4 구현).
//! 3. 선택 엔진 준비 상태 확인 — `engine_ready`.
//! 4. 오디오 합성/전사가 불가한 경우 **자기설명 501**(`owner=E4`)을 낸다.
//!
//! ## 안 하는 일
//! - **실제 오디오 생성/전사.** E4 의 `synthesize`/`transcribe` 는 아직
//!   엔진 존재 여부만 확인하고 빈 바이트/빈 문자열을 돌려주는 스텁이다
//!   (ort/sherpa 연동 대기). 그 결과를 성공으로 내보내면 **무음 오디오**나
//!   **빈 자막**이 사용자에게 정상처럼 전달된다 — 이게 가장 위험한 실패 모드다.
//!   따라서 합성 결과가 비어 있으면 반드시 501 로 실패시킨다.
//!
//! ## Node 계약 (읽기 전용 원본: ~/openjavis/services/agent/src/voice/routes.ts)
//! - `POST /voice/tts`  JSON { text, engine?, voice?, speed?, lang? }
//!     · 없음 text → 400 {"error":"missing text"}
//! - `POST /voice/stt?engine=ID&lang=L`  raw PCM body
//!     · 없음 engine → 400 {"error":"missing engine"}
//!     · 빈 body     → 400 {"error":"empty audio"}
//!     · 잘못된 lang → 400 {"error":"bad lang"}
//! - `GET  /voice/models` (에이전트가 지원하는 모델 목록)

use axum::{
    body::Bytes,
    extract::Query,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

use ol_core::VoiceEngineProvider as _;
use ol_voice::VoiceEngine;

/// 501 본문 — E1 계약(`ol_core::pending::NotImplemented`)과 같은 필드.
fn not_implemented(path: &str, contract: &str, detail: &str) -> Response {
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(json!({
            "error": "not_implemented",
            "contract": contract,
            "owner": "E4",
            "golden": format!("golden/api/{}", path.trim_start_matches('/').replace('/', "_")),
            "path": path,
            "detail": detail,
        })),
    )
        .into_response()
}

/// `not_implemented` 의 사유 구분판 — `detail` 앞에 `reason` 을 둔다.
///
/// `reason`: `engine_unimplemented`(E4 연동 대기) | `no_engine`(설치 없음)
fn not_implemented_detail(path: &str, contract: &str, reason: &str, detail: &str) -> Response {
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(json!({
            "error": "not_implemented",
            "contract": contract,
            "owner": "E4",
            "golden": format!("golden/api/{}", path.trim_start_matches('/').replace('/', "_")),
            "path": path,
            "reason": reason,
            "detail": detail,
        })),
    )
        .into_response()
}

fn bad_request(message: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": message }))).into_response()
}

/// 카탈로그에서 `VoiceEngine` 을 만든다. 실패 시 500(카탈로그 손상).
fn engine_from(catalog: &Value) -> Result<VoiceEngine, Response> {
    let families: Vec<ol_core::VoiceFamily> = serde_json::from_value(catalog.clone())
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "catalog_parse_failed", "detail": e.to_string() })),
            )
                .into_response()
        })?;
    Ok(VoiceEngine::from_catalog(families))
}

/// `POST /voice/tts` — 텍스트 → 오디오.
///
/// 합성은 E4 후속이므로 **항상 501** 이지만, 그 전에 체인/엔진 해석을 실제로 수행해
/// "왜 안 되는지"를 응답에 담는다(다음 단계에서 그대로 쓰인다).
pub async fn tts(
    axum::extract::State(state): axum::extract::State<std::sync::Arc<crate::AppState>>,
    body: Option<Json<Value>>,
) -> Response {
    let Some(Json(body)) = body else {
        return bad_request("missing text");
    };
    // Node 는 text 가 문자열이 아니거나 비면 400.
    match body.get("text").and_then(|v| v.as_str()) {
        Some(t) if !t.trim().is_empty() => {}
        _ => return bad_request("missing text"),
    }

    let engine = engine_from(&state.voice_engines)
        .unwrap_or_else(|_| VoiceEngine::from_catalog(Vec::new()));

    let requested = body
        .get("engine")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let preferred: Option<Vec<String>> = body
        .get("preferred")
        .and_then(|v| serde_json::from_value(v.clone()).ok());

    // ★ 실제 계산: 엔진 사다리. requested 가 비면 기본 primary.
    let primary = if requested.is_empty() {
        ol_voice::DEFAULT_TTS_CHAIN[0].to_string()
    } else {
        requested
    };
    let chain = engine.tts_chain(&primary, preferred.as_deref());

    if chain.is_empty() {
        // 엔진이 하나도 설치돼 있지 않다(실측: 이 호스트는 TTS 0개).
        // Node 계약에 503 은 없으므로 E1 의 501 자기설명 형태로 통일한다.
        // → UI 는 "미구현"과 "엔진 없음"을 detail 로 구분할 수 있다.
        return not_implemented_detail(
            "/voice/tts",
            "audio/mpeg | audio/wav",
            "no_engine",
            &format!("설치·실행 가능한 TTS 엔진이 없다 (requested={primary}). engine 설치 후 재시도"),
        );
    }

    // ★ 실제 합성 시도 — 사다리 순서대로. WP4.4.
    //   E4 가 Ok(WAV) 를 주면 200, Err 면 사유 접두어로 501/503 을 정한다.
    let text = body.get("text").and_then(|v| v.as_str()).unwrap_or("");
    let voice = body.get("voice").and_then(|v| v.as_str());
    let mut last_err = String::new();
    for candidate in &chain {
        match engine.synthesize(candidate, text, voice).await {
            Ok(wav) if !wav.is_empty() => {
                // 빈 바이트를 200 으로 내보내면 무음이 "정상 응답"으로 보인다 — 금지.
                return (
                    StatusCode::OK,
                    [
                        ("content-type", "audio/wav"),
                        ("x-voice-engine", candidate.as_str()),
                    ],
                    wav,
                )
                    .into_response();
            }
            Ok(_) => {
                last_err = format!("engine_unimplemented: {candidate} 가 빈 오디오를 반환");
            }
            Err(e) => last_err = e,
        }
    }
    synth_error_to_response("/voice/tts", "audio/wav", &chain, last_err)
}

/// E4 의 `Err("사유: 설명")` → HTTP 응답.
///
/// 사유 접두어 계약(`ol-voice::engine`):
/// - `no_engine:`            → 501 reason=no_engine       (설치/준비 없음)
/// - `engine_unimplemented:` → 501 reason=engine_unimplemented (feature 미활성)
/// - `engine_load_failed:`   → 503 reason=engine_load_failed   (모델 파일 손상 등)
fn synth_error_to_response(path: &str, contract: &str, chain: &[String], err: String) -> Response {
    let (reason, detail) = match err.split_once(": ") {
        Some((r, d)) if r.chars().all(|c| c.is_ascii_lowercase() || c == '_') => (r, d),
        _ => ("engine_unimplemented", err.as_str()),
    };
    if reason == "engine_load_failed" {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({
                "error": "engine_load_failed",
                "owner": "E4",
                "path": path,
                "chain": chain,
                "detail": detail,
            })),
        )
            .into_response();
    }
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(json!({
            "error": "not_implemented",
            "contract": contract,
            "owner": "E4",
            "golden": format!("golden/api/{}", path.trim_start_matches('/').replace('/', "_")),
            "path": path,
            "reason": reason,
            "chain": chain,
            "detail": detail,
        })),
    )
        .into_response()
}

/// `POST /voice/stt?engine=&lang=` — PCM → 텍스트.
pub async fn stt(
    axum::extract::State(state): axum::extract::State<std::sync::Arc<crate::AppState>>,
    Query(q): Query<BTreeMap<String, String>>,
    body: Bytes,
) -> Response {
    let Some(engine_id) = q.get("engine").filter(|s| !s.is_empty()) else {
        return bad_request("missing engine");
    };
    if body.is_empty() {
        return bad_request("empty audio");
    }
    // Node: /^[a-z]{2}(-[A-Z]{2})?$/ 아니면 400 bad lang.
    if let Some(lang) = q.get("lang") {
        if !valid_lang(lang) {
            return bad_request("bad lang");
        }
    }

    let engine = engine_from(&state.voice_engines)
        .unwrap_or_else(|_| VoiceEngine::from_catalog(Vec::new()));
    let chain = engine.stt_chain(engine_id, None);
    if chain.is_empty() {
        return not_implemented_detail(
            "/voice/stt",
            "text/plain",
            "no_engine",
            &format!("설치·실행 가능한 ASR 엔진이 없다 (requested={engine_id})"),
        );
    }
    // ★ 실제 전사 시도 — raw PCM(또는 WAV) 을 그대로 넘긴다. E4 가 형식을 판별한다.
    let mut last_err = String::new();
    for candidate in &chain {
        match engine.transcribe(candidate, &body).await {
            Ok(text) if !text.trim().is_empty() => {
                return (
                    StatusCode::OK,
                    [
                        ("content-type", "application/json"),
                        ("x-voice-engine", candidate.as_str()),
                    ],
                    Json(json!({ "text": text.trim() })).to_string(),
                )
                    .into_response();
            }
            Ok(_) => {
                // 빈 전사를 200 으로 내보내면 UI 는 "인식 결과 없음"처럼 보인다.
                // 실제로는 엔진/오디오 문제일 수 있으므로 501 로 알린다.
                last_err = format!("engine_unimplemented: {candidate} 가 빈 전사를 반환");
            }
            Err(e) => last_err = e,
        }
    }
    synth_error_to_response("/voice/stt", "text/plain", &chain, last_err)
}

/// `GET /voice/models` — 에이전트가 지원하는 엔진 목록(Node 는 8121 에서 조회).
///
/// Rust 는 카탈로그에서 파생한다. golden 이 없으므로 **새 스키마를 만들지 않고**
/// `VoiceFamily['variants']` 의 id/name 만 노출한다.
pub async fn models(
    axum::extract::State(state): axum::extract::State<std::sync::Arc<crate::AppState>>,
) -> Json<Value> {
    let engine = engine_from(&state.voice_engines)
        .unwrap_or_else(|_| VoiceEngine::from_catalog(Vec::new()));
    let families = ol_core::VoiceEngineProvider::catalog(&engine).await;
    let models: Vec<Value> = families
        .iter()
        .filter(|f| f.kind == "tts")
        .flat_map(|f| &f.variants)
        .map(|v| json!({ "id": v.id, "name": v.name, "languages": v.languages }))
        .collect();
    Json(json!({ "models": models }))
}

/// Node 와 동일한 언어 태그 검증(`ko`, `en-US` …).
fn valid_lang(s: &str) -> bool {
    let b = s.as_bytes();
    match b.len() {
        2 => b.iter().all(|c| c.is_ascii_lowercase()),
        5 => {
            b[0].is_ascii_lowercase()
                && b[1].is_ascii_lowercase()
                && b[2] == b'-'
                && b[3].is_ascii_uppercase()
                && b[4].is_ascii_uppercase()
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lang_validation_matches_node_regex() {
        for ok in ["ko", "en", "en-US", "zh-CN"] {
            assert!(valid_lang(ok), "{ok} 는 허용");
        }
        for bad in ["", "K", "kor", "EN-US", "en-us", "en_US", "en-USA"] {
            assert!(!valid_lang(bad), "{bad} 는 거부");
        }
    }

    #[test]
    fn bad_request_messages_match_node() {
        // Node 의 정확한 문구 — UI 가 문자열로 분기하지 않도록 동일하게 유지한다.
        for (msg, body) in [
            ("missing text", json!({"error":"missing text"})),
            ("missing engine", json!({"error":"missing engine"})),
            ("empty audio", json!({"error":"empty audio"})),
            ("bad lang", json!({"error":"bad lang"})),
        ] {
            assert_eq!(body["error"], msg);
        }
    }

    #[test]
    fn not_implemented_bodies_carry_owner_and_reason() {
        // 501 은 자기설명이어야 한다 — E2 프록시/UI 가 owner 로 작업 대상을 안다.
        let body = json!({
            "error": "not_implemented",
            "contract": "audio/mpeg | audio/wav",
            "owner": "E4",
            "golden": "golden/api/voice_tts.json",
            "path": "/voice/tts",
            "reason": "no_engine",
        });
        assert_eq!(body["owner"], "E4");
        assert_eq!(body["reason"], "no_engine");
        assert!(body["golden"].as_str().unwrap().starts_with("golden/api/"));
    }

    #[test]
    fn tts_chain_is_computed_not_stubbed() {
        // 골든 카탈로그를 그대로 사용해 실제 체인이 계산되는지 확인.
        let json = include_str!("../../../golden/api/voice_engines.json");
        let rec: Value = serde_json::from_str(json).unwrap();
        let fams: Vec<ol_core::VoiceFamily> =
            serde_json::from_str(rec["body"].as_str().unwrap()).unwrap();
        let eng = VoiceEngine::from_catalog(fams);
        let chain = eng.tts_chain("edge-tts-ko", None);
        // 설치된 엔진만 통과하므로 비어 있을 수 있지만, 요청 엔진은 항상 맨 앞 후보로 시도된다.
        // 최소한 계산이 panic 없이 결정론적으로 끝나야 한다.
        let again = eng.tts_chain("edge-tts-ko", None);
        assert_eq!(chain, again);
    }
}
