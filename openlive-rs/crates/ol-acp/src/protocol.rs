// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! ol-acp::protocol — JSON-RPC 2.0 over stdio 파서/시리얼라이저.
//!
//! 순수 함수만 담는다. I/O 가 없고, `tokio` 에도 의존하지 않는다.
//! 계약 테스트의 대상이 되는 부분이다.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use ol_live::SseEvent;

/// 한 줄 JSON-RPC 메시지의 분류 결과.
#[derive(Debug, Clone, PartialEq)]
pub enum Inbound {
    /// `{"id":..,"result":..}` — 우리가 보낸 요청의 응답
    Result { id: u64, value: Value },
    /// `{"method":"session/update","params":{..}}` — 턴 중 스트리밍 업데이트
    Update(AcpUpdate),
    /// 다른 알림(로그 등) — 무시하되 보존
    Notification { method: String, params: Value },
    /// 에러
    Error { id: Value, message: String },
    /// 파싱 실패
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcpUpdate {
    #[serde(rename = "sessionId")]
    pub session_id: String,
    pub update: UpdateBody,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpdateBody {
    #[serde(rename = "sessionUpdate")]
    pub kind: String,
    #[serde(default)]
    pub content: Option<Content>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Content {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub text: Option<String>,
}

/// JSON-RPC 한 줄 → `Inbound`. 순수 함수(테스트 대상).
pub fn classify(line: &str) -> Inbound {
    let v: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => return Inbound::Invalid,
    };
    if let Some(err) = v.get("error") {
        return Inbound::Error {
            id: v.get("id").cloned().unwrap_or(Value::Null),
            message: err.get("message").and_then(|m| m.as_str()).unwrap_or("acp error").to_string(),
        };
    }
    if let Some(id) = v.get("id").and_then(|i| i.as_u64()) {
        return Inbound::Result { id, value: v.get("result").cloned().unwrap_or(Value::Null) };
    }
    let method = v.get("method").and_then(|m| m.as_str()).unwrap_or_default();
    if method == "session/update" {
        if let Some(p) = v.get("params") {
            if let Ok(u) = serde_json::from_value::<AcpUpdate>(p.clone()) {
                return Inbound::Update(u);
            }
        }
        return Inbound::Invalid;
    }
    Inbound::Notification { method: method.to_string(), params: v.get("params").cloned().unwrap_or(Value::Null) }
}

/// ACP 업데이트 → OpenLive SSE 이벤트 매핑 (Node live/session.ts 와 같은 의미).
pub fn to_sse(u: &AcpUpdate) -> Option<SseEvent> {
    let text = u.update.content.as_ref().and_then(|c| c.text.clone());
    match u.update.kind.as_str() {
        "agent_message_chunk" => text.map(|t| SseEvent::TextDelta { text: t }),
        "agent_thought_chunk" => text.map(|t| SseEvent::Status { text: t }),
        "tool_call" => Some(SseEvent::ToolStart {
            id: u.update.content.as_ref().map(|_| String::new()).unwrap_or_default(),
            tool: "tool_call".into(),
            summary: text,
        }),
        "tool_call_update" => Some(SseEvent::ToolDone { id: String::new() }),
        _ => None,
    }
}

/// 요청 JSON-RPC 봉투 생성 (순수).
pub fn request(id: u64, method: &str, params: Value) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string()
}

/// `stopReason` → `SseEvent::Done`/`Error`.
pub fn finish_from(stop_reason: &str) -> SseEvent {
    if stop_reason == "end_turn" || stop_reason == "max_tokens" {
        SseEvent::Done
    } else {
        SseEvent::Error { message: format!("stop: {stop_reason}"), code: None }
    }
}

/// whisper(기억 힌트)를 사용자 턴에 덧붙인다 — 순수 함수(계약 테스트 대상).
///
/// * `whisper` 가 비어 있으면 `text` 를 그대로 돌려준다.
/// * 그 외에는 `<memory>…</memory>` 블록을 뒤에 붙인다(에이전트는 참고자료로만 사용).
pub fn attach_memory(text: &str, whisper: &str) -> String {
    if whisper.trim().is_empty() {
        return text.to_string();
    }
    format!("{text}\n\n<memory>\n{whisper}\n</memory>")
}

#[cfg(test)]
mod tests {
    use super::*;

    // 아래 세 줄은 **실제 moltis --echo 출력**(2026-12-10 캡처).
    const INIT: &str = r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1,"agentCapabilities":{"loadSession":false},"authMethods":[],"agentInfo":{"name":"moltis","title":"Moltis","version":"20261023.01"}}}"#;
    const NEW: &str = r#"{"jsonrpc":"2.0","id":2,"result":{"sessionId":"acp:echo-1"}}"#;
    const THOUGHT: &str = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"acp:echo-1","update":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"echoing the prompt back"}}}}"#;
    const CHUNK: &str = r#"{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"acp:echo-1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"안녕"}}}}"#;
    const END: &str = r#"{"jsonrpc":"2.0","id":3,"result":{"stopReason":"end_turn"}}"#;

    #[test]
    fn init_result_is_classified() {
        match classify(INIT) {
            Inbound::Result { id, value } => {
                assert_eq!(id, 1);
                assert_eq!(value["agentInfo"]["name"], "moltis");
            }
            other => panic!("got {other:?}"),
        }
    }

    #[test]
    fn session_new_gives_session_id() {
        match classify(NEW) {
            Inbound::Result { id, value } => {
                assert_eq!(id, 2);
                assert_eq!(value["sessionId"], "acp:echo-1");
            }
            other => panic!("got {other:?}"),
        }
    }

    #[test]
    fn thought_chunk_maps_to_status() {
        match classify(THOUGHT) {
            Inbound::Update(u) => {
                assert_eq!(u.session_id, "acp:echo-1");
                assert_eq!(to_sse(&u), Some(SseEvent::Status { text: "echoing the prompt back".into() }));
            }
            other => panic!("got {other:?}"),
        }
    }

    #[test]
    fn message_chunk_maps_to_text_delta() {
        match classify(CHUNK) {
            Inbound::Update(u) => assert_eq!(to_sse(&u), Some(SseEvent::TextDelta { text: "안녕".into() })),
            other => panic!("got {other:?}"),
        }
    }

    #[test]
    fn end_turn_maps_to_done() {
        match classify(END) {
            Inbound::Result { value, .. } => {
                assert_eq!(finish_from(value["stopReason"].as_str().unwrap()), SseEvent::Done);
            }
            other => panic!("got {other:?}"),
        }
    }

    #[test]
    fn refusal_stop_is_error_not_done() {
        assert!(matches!(finish_from("refusal"), SseEvent::Error { .. }));
    }

    #[test]
    fn error_frame_is_surfaced() {
        match classify(r#"{"jsonrpc":"2.0","id":9,"error":{"code":-32601,"message":"no method"}}"#) {
            Inbound::Error { message, .. } => assert_eq!(message, "no method"),
            other => panic!("got {other:?}"),
        }
    }

    #[test]
    fn garbage_line_is_invalid_but_harmless() {
        assert_eq!(classify("not json"), Inbound::Invalid);
    }

    #[test]
    fn unknown_notification_is_kept() {
        match classify(r#"{"jsonrpc":"2.0","method":"log","params":{"x":1}}"#) {
            Inbound::Notification { method, .. } => assert_eq!(method, "log"),
            other => panic!("got {other:?}"),
        }
    }

    #[test]
    fn request_envelope_matches_acp_shape() {
        let r = request(7, "session/prompt", json!({"sessionId":"s","prompt":[{"type":"text","text":"hi"}]}));
        let v: Value = serde_json::from_str(&r).unwrap();
        assert_eq!(v["jsonrpc"], "2.0");
        assert_eq!(v["id"], 7);
        assert_eq!(v["method"], "session/prompt");
        assert_eq!(v["params"]["prompt"][0]["text"], "hi");
    }

    // ── ol-memory 배선 (회귀 방지) ─────────────
    #[test]
    fn no_whisper_leaves_prompt_untouched() {
        assert_eq!(attach_memory("안녕", ""), "안녕");
        assert_eq!(attach_memory("안녕", "   "), "안녕");
    }

    #[test]
    fn whisper_is_appended_as_memory_block() {
        let out = attach_memory("배포해줘", "⚡ [subconscious whisper]\n원：ci-1");
        assert!(out.contains("<memory>"));
        assert!(out.contains("배포해줘"));
        assert!(out.contains("ci-1"));
    }
}
