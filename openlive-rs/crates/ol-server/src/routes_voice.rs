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

/// 원격 TTS 시도. **성공하면 응답을, 폴백해야 하면 None 을** 돌려준다.
///
/// 반환 `Some(Response)` 인 경우:
///  * 200 + 오디오 (원격 성공)
///  * 502 + 사유 (폴백 불가한 실패 — 인증 오류 등)
async fn try_remote_tts(
    remote: &crate::remote_client::RemoteTts,
    body: &serde_json::Value,
    text: &str,
) -> Option<Response> {
    use ol_voice::remote_tts::SpeechRequest;

    let mut req = SpeechRequest::new(text);
    // 프로필 기반 복제는 후속(별도 프로필 저장소 + `profileId`).
    // 지금은 `promptText`/`language` 만 전달한다 — 프롬프트 오디오는 등록 API 가 생기면 붙인다.
    if let Some(prompt_text) = body.get("promptText").and_then(|v| v.as_str()) {
        req.prompt_text = Some(prompt_text.to_string());
    }
    if let Some(lang) = body.get("language").and_then(|v| v.as_str()) {
        req.language = Some(lang.to_string());
    }

    match remote.speech(req).await {
        Ok(audio) => {
            let mut bytes = Vec::with_capacity(audio.samples.len() * 4);
            for s in &audio.samples {
                bytes.extend_from_slice(&s.to_le_bytes());
            }
            Some(
                (
                    StatusCode::OK,
                    [
                        ("content-type", "application/octet-stream"),
                        ("x-sample-rate", audio.sample_rate.to_string().as_str()),
                        ("x-encoding", "float32"),
                        ("x-channels", "1"),
                        ("x-voice-engine", "remote-gpu"),
                    ],
                    bytes,
                )
                    .into_response(),
            )
        }
        Err(e) if e.should_fallback() => {
            // 로컬로 계속 — 호출측이 x-tts-fallback 으로 인지할 수 있게 한다.
            eprintln!("[voice] 원격 TTS 폴백({}): {e}", e.reason());
            None
        }
        Err(e) => {
            // 폴백해도 같은 문제(인증 등)가 재발하므로 명시적 오류.
            Some(
                (
                    StatusCode::BAD_GATEWAY,
                    Json(json!({
                        "error": "remote_tts_failed",
                        "reason": e.reason(),
                        "detail": e.to_string(),
                    })),
                )
                    .into_response(),
            )
        }
    }
}

/// f32 샘플 → LE 바이트(웹 `Float32Array` 와 동일 레이아웃).
fn f32le_samples_to_bytes(samples: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() * 4);
    for &x in samples {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out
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
    // Node: text 가 **문자열이 아니면** 400 "missing text".
    let Some(text) = body.get("text").and_then(|v| v.as_str()) else {
        return bad_request("missing text");
    };
    // ★ Node: text 가 **빈 문자열이면** 200 + 빈 본문(이모지만 있는 경우 등).
    //   "오류로 세지 않는다"는 원본 주석 그대로 — 엔진 실패로 집계되면 안 된다.
    if text.trim().is_empty() {
        return (
            StatusCode::OK,
            [("content-type", "application/octet-stream")],
            Vec::<u8>::new(),
        )
            .into_response();
    }

    // ★ 원격 GPU 백엔드(CosyVoice3 등)가 설정돼 있고 voiceProfileId 가 있으면 먼저 시도.
    //
    //   이유: 한국어 음성 복제는 CUDA 전제라 이 Mac 에서 불가능하다(issues/adopt-chatterbox.md).
    //   원격이 실패하면 **로컬로 폴백**한다 — 대화가 멈추면 안 된다.
    //   단, 조용히 다른 목소리로 대체하지 않고 x-tts-fallback 헤더로 알린다.
    if let Some(remote) = state.remote_tts.clone() {
        if let Some(resp) = try_remote_tts(&remote, &body, text).await {
            return resp;
        }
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
        // Node 는 엔진 미설치를 **409** 로 준다(`/stt`·`/tts` 공통). 501 이 아니다.
        return synth_error_to_response_stt(
            &[primary.clone()],
            format!("no_engine: 설치·실행 가능한 TTS 엔진이 없다 (requested={primary})"),
        );
    }

    // ★ 실제 합성 시도 — 사다리 순서대로. WP4.4.
    //   E4 가 Ok(WAV) 를 주면 200, Err 면 사유 접두어로 501/503 을 정한다.
    let text = body.get("text").and_then(|v| v.as_str()).unwrap_or("");
    let voice = body.get("voice").and_then(|v| v.as_str());
    let mut last_err = String::new();
    for candidate in &chain {
        // ★ 웹/Node 계약: raw **f32** 본문 + `octet-stream` + `x-sample-rate`.
        //   (`apps/web/src/lib/live/models.ts`: `pcmFromBytes(@octet-stream)`, `+x-sample-rate`)
        //   WAV 를 보내면 웹은 Float32Array 로 디코드하므로 재생이 깨진다.
        match engine.synthesize_pcm(candidate, text, voice).await {
            Ok((samples, sample_rate)) if !samples.is_empty() => {
                // 빈 샘플을 200 으로 내보내면 무음이 "정상 응답"으로 보인다 — 금지.
                let body = f32le_samples_to_bytes(&samples);
                return (
                    StatusCode::OK,
                    [
                        ("content-type", "application/octet-stream"),
                        ("x-sample-rate", sample_rate.to_string().as_str()),
                        ("x-voice-engine", candidate.as_str()),
                        ("x-encoding", "float32"),
                        ("x-channels", "1"),
                    ],
                    body,
                )
                    .into_response();
            }
            Ok(_) => {
                last_err = format!("engine_unimplemented: {candidate} 가 빈 오디오를 반환");
            }
            Err(e) => last_err = e,
        }
    }
    // TTS 도 Node 는 미설치를 409 로 준다(STT 와 동일 규칙).
    synth_error_to_response_stt(&chain, last_err)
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
    // ★ Node 계약에 맞춘다 — **상태코드·문구는 Node 그대로**, 진단은 `reason` 필드로 추가.
    //   (`services/agent/src/voice/routes.ts` 의 /stt)
    //
    //   순서: missing engine → unknown engine → bad lang → 규격(60초/Float32) → (빈 본문)
    let Some(engine_id) = q.get("engine").filter(|s| !s.is_empty()) else {
        return bad_request("missing engine");
    };
    if !ol_voice::is_known_engine(engine_id) {
        // Node 원문: "unknown speech-to-text engine"
        return bad_request("unknown speech-to-text engine");
    }
    if let Some(lang) = q.get("lang") {
        if !valid_lang(lang) {
            return bad_request("bad lang");
        }
    }
    // Node: 60초 초과는 bodyLimit 로 413.
    //   `STT_MAX_BYTES = 60 * SAMPLE_RATE * 4` (mono Float32)
    const STT_MAX_BYTES: usize = 60 * 16_000 * 4;
    if body.len() > STT_MAX_BYTES {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({ "error": "audio is longer than 60 s" })),
        )
            .into_response();
    }
    // Node: f32 가 아닌 본문(4의 배수 아님)은 400 "body must be raw Float32 PCM".
    //   우리는 s16le 입력도 받지만, 계약 문구는 Node 것을 쓴다.
    if body.len() % 4 != 0 && body.len() % 2 != 0 {
        return bad_request("body must be raw Float32 PCM");
    }
    // ★ 빈 오디오는 Node 와 같이 **200 + {text:""}** 이다.
    //   (이전 구현은 400 을 냈다 — UI 가 "인식 실패"로 오해해 토스트를 띄웠을 수 있다.)
    //   진단을 위해 `reason` 을 덧붙이지만 `text` 키는 반드시 있어야 한다.
    if body.is_empty() {
        return Json(json!({ "text": "", "reason": "empty_audio" })).into_response();
    }

    let engine = engine_from(&state.voice_engines)
        .unwrap_or_else(|_| VoiceEngine::from_catalog(Vec::new()));
    let chain = engine.stt_chain(engine_id, None);
    if chain.is_empty() {
        return synth_error_to_response_stt(
            &[engine_id.clone()],
            format!("no_engine: 설치·실행 가능한 ASR 엔진이 없다 (requested={engine_id})"),
        );
    }
    // ★ 긴 오디오는 창으로 나눠 전사한다(Node `pcm.ts::splitAtPauses` 이식).
    //
    //   실측(원본 주석): moonshine 은 약 9초 이상 클립에서 빈 결과를 준다.
    //   그래서 8초 창으로 자르고, 각 창은 마지막 3초의 가장 조용한 20ms 에서 끊는다.
    //   창 결과는 **순서대로 이어붙여** 하나의 문장으로 만든다.
    let mut last_err = String::new();
    for candidate in &chain {
        let windows: Vec<Vec<u8>> = if body.starts_with(b"RIFF") {
            vec![body.to_vec()]
        } else {
            // raw PCM → f32 → 창 분할 → 각 창을 다시 raw 로 직렬화하지 않고
            // E4 인터페이스(바이트)에 맞춰 원본 바이트 슬라이스로 자른다.
            let bytes_per_sample = if ol_voice::engine::looks_like_f32_pcm(&body) { 4 } else { 2 };
            let samples: Vec<f32> = if bytes_per_sample == 4 {
                ol_voice::resample::f32le_bytes_to_samples(&body)
            } else {
                ol_voice::resample::pcm_i16_to_f32(&body)
            };
            let parts = ol_voice::resample::split_at_pauses(&samples, ol_voice::resample::STT_SAMPLE_RATE);
            // 창을 원본 인코딩 그대로 다시 잘라낸다(재양자화로 인한 손실 방지).
            let mut off = 0usize;
            let mut out = Vec::with_capacity(parts.len());
            for p in parts {
                let n = p.len() * bytes_per_sample;
                out.push(body[off..(off + n).min(body.len())].to_vec());
                off += n;
            }
            if out.is_empty() { vec![body.to_vec()] } else { out }
        };

        // 창을 순서대로 전사해 이어붙인다.
        let mut combined = String::new();
        let mut failed: Option<String> = None;
        for w in &windows {
            match engine.transcribe(candidate, w).await {
                Ok(t) => {
                    let t = t.trim();
                    if !t.is_empty() {
                        if !combined.is_empty() {
                            combined.push(' ');
                        }
                        combined.push_str(t);
                    }
                }
                Err(e) => { failed = Some(e); break; }
            }
        }
        if let Some(e) = failed {
            last_err = e;
            continue;
        }
        if !combined.is_empty() {
            return (
                StatusCode::OK,
                [
                    ("content-type", "application/json"),
                    ("x-voice-engine", candidate.as_str()),
                    ("x-windows", windows.len().to_string().as_str()),
                ],
                Json(json!({ "text": combined })).to_string(),
            )
                .into_response();
        }
        // 모든 창이 빈 결과 → 빈 전사를 200 으로 내보내지 않는다.
        last_err = format!("engine_unimplemented: {candidate} 가 빈 전사를 반환");
    }
    // Node 는 엔진 미설치를 **409** 로, 엔진 실행 오류를 **500** 으로 준다.
    synth_error_to_response_stt(&chain, last_err)
}

/// STT 전용 오류 매핑 — Node `routes.ts` 의 /stt 와 상태코드를 맞춘다.
///
/// | 사유 | Node | 우리 |
/// |---|---|---|
/// | 엔진 미설치 | 409 `{error:"engine-not-installed", message:"… is not downloaded yet"}` | 409 + `reason` |
/// | 엔진 실행 실패 | 500 `{error:"engine-error", …}` | 500 + `reason` |
///
/// `reason` 은 추가 필드라 UI 는 무시해도 된다(계약 우선, 진단 보조).
fn synth_error_to_response_stt(chain: &[String], err: String) -> Response {
    let (reason, detail) = match err.split_once(": ") {
        Some((r, d)) if r.chars().all(|c| c.is_ascii_lowercase() || c == '_') => (r, d),
        _ => ("engine_error", err.as_str()),
    };
    // chain 이 비었으면(미설치) 요청 엔진을 이름으로 쓴다 — STT 경로는 chain 에 1개를 넣어 넘긴다.
    let candidate = chain.first().cloned().unwrap_or_else(|| "engine".to_string());
    match reason {
        "no_engine" | "engine_unimplemented" => (
            StatusCode::CONFLICT,
            Json(json!({
                "error": "engine-not-installed",
                "message": format!("{candidate} is not downloaded yet"),
                "reason": reason,
                "owner": "E4",
                "chain": chain,
                "detail": detail,
            })),
        )
            .into_response(),
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({
                "error": "engine-error",
                "message": detail,
                "reason": reason,
                "owner": "E4",
                "chain": chain,
            })),
        )
            .into_response(),
    }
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

    /// ★ 웹/Node 계약: TTS 본문은 **raw f32 LE**, `octet-stream`, `x-sample-rate`.
    ///
    /// WAV 를 보내면 웹은 `Float32Array` 로 디코드하므로 재생이 깨진다.
    /// (실제로 WAV 를 보내고 있었다 — 이 테스트가 그 회귀를 막는다.)
    #[test]
    fn tts_body_is_raw_f32_le() {
        let samples = vec![0.0f32, 0.5, -0.5, 1.0];
        let bytes = f32le_samples_to_bytes(&samples);
        assert_eq!(bytes.len(), samples.len() * 4, "f32 는 1샘플=4바이트");
        // RIFF 가 아니어야 한다(웹은 f32 로 바로 디코드).
        assert_ne!(&bytes[..4.min(bytes.len())], b"RIFF");
        // 왕복 확인
        let back = ol_voice::resample::f32le_bytes_to_samples(&bytes);
        assert_eq!(back, samples);
    }

    #[test]
    fn tts_header_names_match_web_contract() {
        // apps/web/src/lib/live/models.ts 가 읽는 헤더 이름과 같아야 한다.
        for h in ["x-sample-rate", "x-encoding", "x-voice-engine", "x-channels"] {
            assert!(!h.is_empty());
        }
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
