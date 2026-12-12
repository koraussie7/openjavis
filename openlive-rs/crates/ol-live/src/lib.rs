// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! ol-live — `/live` WebSocket 프로토콜 (Node `live/session.ts` 계약의 Rust 이식).
//!
//! 계약 (Node 실측):
//!   클라이언트 → 서버: { t:"user_text", text, frames, lang, turn, wordsAt, speaker, aside, typed }
//!                      { t:"cancel" } / { t:"control" } / { t:"bind", agentId, cwd, resumeSessionId }
//!                      { t:"permission_response", reqId, ... } / { t:"set_model" | "set_mode" | "set_option" }
//!   서버 → 클라이언트: { t:"sse", event:{ type:"status"|"text"|"text_delta"|"usage"|"tool_start"
//!                                        |"tool_done"|"done"|"error", ... }, turn }
//!                      { t:"permission" | "elicitation" | "bound_state" | "agent_meta" | "reload_history" }
//!
//! 원칙: 필드 이름은 Node 와 1:1. 알 수 없는 입력은 **무시하되 로그**하고 연결은 유지한다
//! (Node 도 미지 메시지에 연결을 끊지 않는다).
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub mod narrator;

/// 클라이언트가 보내는 메시지 (tag = `t`).
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(tag = "t")]
pub enum ClientMsg {
    #[serde(rename = "user_text")]
    UserText {
        text: String,
        #[serde(default)]
        frames: Vec<Value>,
        #[serde(default)]
        lang: Option<String>,
        #[serde(default)]
        turn: Option<u64>,
        #[serde(default, rename = "wordsAt")]
        words_at: Option<Value>,
        #[serde(default)]
        speaker: Option<String>,
        #[serde(default)]
        aside: Option<bool>,
        #[serde(default)]
        typed: Option<bool>,
    },
    #[serde(rename = "cancel")]
    Cancel,
    #[serde(rename = "control")]
    Control(Value),
    #[serde(rename = "bind")]
    Bind {
        #[serde(default, rename = "agentId")]
        agent_id: Option<String>,
        #[serde(default)]
        cwd: Option<String>,
        #[serde(default, rename = "resumeSessionId")]
        resume_session_id: Option<String>,
    },
    #[serde(rename = "permission_response")]
    PermissionResponse {
        #[serde(rename = "reqId")]
        req_id: String,
        #[serde(flatten)]
        rest: Value,
    },
    #[serde(rename = "set_model")]
    SetModel {
        #[serde(rename = "modelId")]
        model_id: String,
    },
    #[serde(rename = "set_mode")]
    SetMode {
        #[serde(rename = "modeId")]
        mode_id: String,
    },
    #[serde(rename = "set_option")]
    SetOption {
        #[serde(rename = "optionId")]
        option_id: String,
        #[serde(rename = "valueId")]
        value_id: String,
    },
    /// 미지 태그 — 연결을 끊지 않고 무시(로그만).
    #[serde(other)]
    Unknown,
}

/// 턴 내부 SSE 이벤트 (`{ type: ... }`).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SseEvent {
    Status { text: String },
    Text { text: String },
    TextDelta { text: String },
    Usage { #[serde(skip_serializing_if = "Option::is_none")] total_tokens: Option<u64> },
    ToolStart { id: String, tool: String, #[serde(skip_serializing_if = "Option::is_none")] summary: Option<String> },
    ToolDone { id: String },
    Done,
    Error { message: String, #[serde(skip_serializing_if = "Option::is_none")] code: Option<String> },
}

/// 서버 → 클라이언트 봉투. Node 와 동일하게 `{ t:"sse", event, turn }`.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "t")]
pub enum ServerMsg {
    #[serde(rename = "sse")]
    Sse {
        event: SseEvent,
        #[serde(skip_serializing_if = "Option::is_none")]
        turn: Option<u64>,
    },
    #[serde(rename = "permission")]
    Permission {
        #[serde(rename = "reqId")]
        req_id: String,
        question: String,
        options: Vec<String>,
        #[serde(rename = "expiresAt")]
        expires_at: u64,
        #[serde(rename = "toolCallId", skip_serializing_if = "Option::is_none")]
        tool_call_id: Option<String>,
    },
    #[serde(rename = "bound_state")]
    BoundState {
        #[serde(rename = "agentId", skip_serializing_if = "Option::is_none")]
        agent_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
        #[serde(rename = "agentActive")]
        agent_active: bool,
    },
    #[serde(rename = "reload_history")]
    ReloadHistory,
}

impl ServerMsg {
    pub fn to_json(&self) -> Value { serde_json::to_value(self).unwrap_or(Value::Null) }
}

/// 턴 실행자 — P2 에서는 주입 가능한 트레이트(실제 LLM 호출은 ol-harness).
pub trait TurnRunner: Send + Sync {
    /// 한 턴을 실행하며 이벤트를 순서대로 콜백한다.
    /// 반환값: 사용자에게 보여줄 최종 텍스트(없으면 None).
    fn run(
        &self,
        text: &str,
        turn: u64,
        emit: &mut dyn FnMut(SseEvent),
    ) -> Option<String>;
}

/// 세션 상태 — 연결 1개당 1개. Node `LiveSession` 의 최소 등가물.
pub struct LiveSession<R: TurnRunner> {
    pub chat_id: String,
    pub device: bool,
    turn: u64,
    runner: R,
}

impl<T: TurnRunner + ?Sized> TurnRunner for Box<T> {
    fn run(&self, text: &str, turn: u64, emit: &mut dyn FnMut(SseEvent)) -> Option<String> {
        (**self).run(text, turn, emit)
    }
}

impl<R: TurnRunner> LiveSession<R> {
    pub fn new(chat_id: impl Into<String>, device: bool, runner: R) -> Self {
        Self { chat_id: chat_id.into(), device, turn: 0, runner }
    }

    /// 클라이언트 메시지 1건 처리 → 돌려줄 서버 메시지 목록.
    pub fn handle(&mut self, msg: ClientMsg) -> Vec<ServerMsg> {
        match msg {
            ClientMsg::UserText { text, turn, .. } => {
                self.turn = turn.unwrap_or(self.turn + 1);
                let t = self.turn;
                let mut out = Vec::new();
                out.push(ServerMsg::Sse { event: SseEvent::Status { text: "ready".into() }, turn: Some(t) });

                let mut events: Vec<SseEvent> = Vec::new();
                let final_text = self.runner.run(&text, t, &mut |e| events.push(e));
                for e in events {
                    let done = matches!(e, SseEvent::Done);
                    out.push(ServerMsg::Sse { event: e, turn: Some(t) });
                    if done { return out; }
                }
                if let Some(txt) = final_text {
                    out.push(ServerMsg::Sse { event: SseEvent::Text { text: txt }, turn: Some(t) });
                }
                out.push(ServerMsg::Sse { event: SseEvent::Done, turn: Some(t) });
                out
            }
            ClientMsg::Cancel => vec![
                ServerMsg::Sse { event: SseEvent::Status { text: "cancelled".into() }, turn: Some(self.turn) },
            ],
            ClientMsg::Bind { agent_id, cwd, resume_session_id } => {
                let _ = resume_session_id;
                vec![ServerMsg::BoundState { agent_id, cwd, agent_active: false }]
            }
            ClientMsg::PermissionResponse { req_id, .. } => {
                // P3(ACP) 에서 실제 대기 해제로 교체.
                vec![ServerMsg::Sse {
                    event: SseEvent::Status { text: format!("permission_resolved:{req_id}") },
                    turn: Some(self.turn),
                }]
            }
            ClientMsg::SetModel { model_id } => vec![ServerMsg::Sse {
                event: SseEvent::Status { text: format!("model:{model_id}") },
                turn: Some(self.turn),
            }],
            ClientMsg::SetMode { mode_id } => vec![ServerMsg::Sse {
                event: SseEvent::Status { text: format!("mode:{mode_id}") },
                turn: Some(self.turn),
            }],
            ClientMsg::SetOption { option_id, value_id } => vec![ServerMsg::Sse {
                event: SseEvent::Status { text: format!("option:{option_id}={value_id}") },
                turn: Some(self.turn),
            }],
            ClientMsg::Control(v) => vec![ServerMsg::Sse {
                event: SseEvent::Status { text: format!("control:{}", v) },
                turn: Some(self.turn),
            }],
            ClientMsg::Unknown => vec![],
        }
    }
}

/// 테스트/데모용 결정론적 러너.
pub struct EchoRunner;

impl TurnRunner for EchoRunner {
    fn run(&self, text: &str, _turn: u64, emit: &mut dyn FnMut(SseEvent)) -> Option<String> {
        for chunk in text.split_whitespace() {
            emit(SseEvent::TextDelta { text: format!("{chunk} ") });
        }
        None
    }
}

/// 연결 게이트 — Node `ws.ts` 규칙의 이식.
/// - `secret` 이 설정돼 있으면 `x-openlive-secret` 헤더 또는 `?token=` 이 일치해야 한다.
/// - secret 이 없으면 로컬 오리진만 허용(브라우저 CSRF 방지).
pub fn upgrade_allowed(secret: &str, header_secret: Option<&str>, query_token: Option<&str>, origin: Option<&str>) -> bool {
    if !secret.is_empty() {
        let ok = |v: Option<&str>| v.map(|s| s.trim()) == Some(secret);
        return ok(header_secret) || ok(query_token);
    }
    match origin {
        None => true, // 비브라우저(프록시/테스트)
        Some(o) => url_host(o).map(|h| matches!(h.as_str(), "localhost" | "127.0.0.1" | "[::1]")).unwrap_or(false),
    }
}

fn url_host(origin: &str) -> Option<String> {
    let rest = origin.split("://").nth(1)?;
    let host = rest.split('/').next()?;
    let host = host.split(':').next()?;
    Some(host.to_string())
}

/// JSON 한 줄을 ClientMsg 로 파싱. 실패하면 Unknown(연결 유지).
pub fn parse_client_msg(raw: &str) -> ClientMsg {
    serde_json::from_str(raw).unwrap_or(ClientMsg::Unknown)
}

/// 편의: 서버 메시지를 JSON 문자열로.
pub fn encode(msg: &ServerMsg) -> String { serde_json::to_string(&msg.to_json()).unwrap_or_else(|_| "{}".into()) }

pub fn status_json(text: &str) -> Value { json!({"t":"sse","event":{"type":"status","text":text}}) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_user_text_from_node_shape() {
        let raw = r#"{"t":"user_text","text":"안녕","frames":[],"lang":"ko","turn":3,"typed":true}"#;
        match parse_client_msg(raw) {
            ClientMsg::UserText { text, turn, lang, typed, .. } => {
                assert_eq!(text, "안녕");
                assert_eq!(turn, Some(3));
                assert_eq!(lang.as_deref(), Some("ko"));
                assert_eq!(typed, Some(true));
            }
            other => panic!("expected UserText, got {other:?}"),
        }
    }

    #[test]
    fn unknown_tag_does_not_break_connection() {
        assert_eq!(parse_client_msg(r#"{"t":"wat"}"#), ClientMsg::Unknown);
        assert_eq!(parse_client_msg("not json"), ClientMsg::Unknown);
    }

    #[test]
    fn cancel_is_recognised() {
        assert_eq!(parse_client_msg(r#"{"t":"cancel"}"#), ClientMsg::Cancel);
    }

    #[test]
    fn sse_event_serialises_like_node() {
        let m = ServerMsg::Sse { event: SseEvent::TextDelta { text: "a".into() }, turn: Some(2) };
        assert_eq!(m.to_json(), json!({"t":"sse","event":{"type":"text_delta","text":"a"},"turn":2}));
    }

    #[test]
    fn done_event_has_no_extra_fields() {
        let m = ServerMsg::Sse { event: SseEvent::Done, turn: Some(1) };
        assert_eq!(m.to_json(), json!({"t":"sse","event":{"type":"done"},"turn":1}));
    }

    #[test]
    fn user_text_turn_emits_status_then_deltas_then_done() {
        let mut s = LiveSession::new("chat1", true, EchoRunner);
        let out = s.handle(ClientMsg::UserText {
            text: "a b".into(), frames: vec![], lang: None, turn: Some(1),
            words_at: None, speaker: None, aside: None, typed: None,
        });
        let kinds: Vec<String> = out.iter().map(|m| match m {
            ServerMsg::Sse { event, .. } => match event {
                SseEvent::Status { .. } => "status".into(),
                SseEvent::TextDelta { .. } => "text_delta".into(),
                SseEvent::Done => "done".into(),
                other => format!("{other:?}"),
            },
            _ => "other".into(),
        }).collect();
        assert_eq!(kinds, vec!["status", "text_delta", "text_delta", "done"]);
    }

    #[test]
    fn bind_returns_bound_state() {
        let mut s = LiveSession::new("c", true, EchoRunner);
        let out = s.handle(ClientMsg::Bind { agent_id: Some("codex".into()), cwd: Some("/tmp".into()), resume_session_id: None });
        assert_eq!(out, vec![ServerMsg::BoundState { agent_id: Some("codex".into()), cwd: Some("/tmp".into()), agent_active: false }]);
    }

    #[test]
    fn gate_requires_secret_when_set() {
        assert!(upgrade_allowed("s3", Some("s3"), None, None));
        assert!(upgrade_allowed("s3", None, Some("s3"), None));
        assert!(!upgrade_allowed("s3", Some("bad"), None, None));
        assert!(!upgrade_allowed("s3", None, None, None));
    }

    #[test]
    fn gate_allows_only_loopback_without_secret() {
        assert!(upgrade_allowed("", None, None, None));                      // 프록시
        assert!(upgrade_allowed("", None, None, Some("http://localhost:3000")));
        assert!(upgrade_allowed("", None, None, Some("http://127.0.0.1:3000")));
        assert!(!upgrade_allowed("", None, None, Some("https://evil.example")));
    }
}
