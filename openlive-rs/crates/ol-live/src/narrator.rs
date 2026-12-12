// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! ol-live::narrator — 턴 출력 내레이터.
//!
//! `TurnRunner` 가 방출하는 `SseEvent` 시퀀스를 사용자 표시용 텍스트로 변환한다.
//! 스트리밍 중 중간 누적, 툴콜 상태 추적, 턴 완료 시 최종 텍스트 확정을 담당한다.

use crate::SseEvent;

/// 턴 출력 내레이터. `SseEvent` 시퀀스를 순서대로 소비해 최종 텍스트를 확정한다.
pub struct Narrator {
    /// 누적된 텍스트 델타.
    buf: String,
    /// 툴 시작/완료 추적.
    tool_states: Vec<(String, bool)>, // (tool_id, done)
    /// 최종 텍스트 (turn 완료 후 확정).
    final_text: Option<String>,
}

impl Default for Narrator {
    fn default() -> Self {
        Self::new()
    }
}

impl Narrator {
    pub fn new() -> Self {
        Self { buf: String::new(), tool_states: Vec::new(), final_text: None }
    }

    /// `SseEvent` 하나 소비. 반환값은 클라이언트에 즉시 보낼 표시 텍스트(없으면 None).
    pub fn narrate(&mut self, event: &SseEvent) -> Option<String> {
        match event {
            SseEvent::TextDelta { text } => {
                self.buf.push_str(text);
                Some(text.clone())
            }
            SseEvent::Text { text } => {
                self.buf.push_str(text);
                Some(text.clone())
            }
            SseEvent::Status { text } => Some(format!("▸ {text}")),
            SseEvent::ToolStart { id, tool, summary } => {
                self.tool_states.push((id.clone(), false));
                let s = summary.as_deref().unwrap_or(tool);
                Some(format!("⚡ {tool} {s}"))
            }
            SseEvent::ToolDone { id } => {
                if let Some(pos) = self.tool_states.iter().position(|(i, _)| i == id) {
                    self.tool_states[pos].1 = true;
                }
                Some(format!("✅ [툴 완료: {id}]"))
            }
            SseEvent::Done => {
                let final_txt = std::mem::take(&mut self.buf);
                self.final_text = if final_txt.is_empty() { None } else { Some(final_txt.clone()) };
                None // Done 는 표시 텍스트 없음(클라이언트가 done 이벤트 자체로 처리)
            }
            SseEvent::Error { message, code } => {
                Some(format!("❌ {message}{}", code.as_deref().map(|c| format!(" ({c})")).unwrap_or_default()))
            }
            SseEvent::Usage { total_tokens } => {
                Some(format!("🔢 토큰: {}", total_tokens.map(|t| t.to_string()).unwrap_or_else(|| "-".into())))
            }
        }
    }

    /// 턴 완료 시 누적된 최종 텍스트 반환.
    pub fn final_text(&self) -> Option<&str> {
        self.final_text.as_deref()
    }

    /// 누적 버퍼 반환(진행 중 텍스트).
    pub fn buffer(&self) -> &str {
        &self.buf
    }

    /// 툴 상태 요약.
    pub fn tool_summary(&self) -> String {
        let done_count = self.tool_states.iter().filter(|(_, d)| *d).count();
        let total = self.tool_states.len();
        format!("툴 {done_count}/{total} 완료")
    }

    /// 내레이터 리셋(다음 턴 재사용).
    pub fn reset(&mut self) {
        self.buf.clear();
        self.tool_states.clear();
        self.final_text = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_delta_accumulates() {
        let mut n = Narrator::new();
        assert_eq!(n.narrate(&SseEvent::TextDelta { text: "안녕 ".into() }), Some("안녕 ".into()));
        assert_eq!(n.narrate(&SseEvent::TextDelta { text: "하세요".into() }), Some("하세요".into()));
        assert_eq!(n.buffer(), "안녕 하세요");
    }

    #[test]
    fn status_and_done() {
        let mut n = Narrator::new();
        assert_eq!(
            n.narrate(&SseEvent::Status { text: "thinking".into() }),
            Some("▸ thinking".into())
        );
        assert_eq!(n.narrate(&SseEvent::Done), None);
        assert_eq!(n.final_text(), None); // 델타가 없으므로 최종 텍스트 없음
    }

    #[test]
    fn tool_start_done_tracked() {
        let mut n = Narrator::new();
        assert!(n.narrate(&SseEvent::ToolStart { id: "t1".into(), tool: "bash".into(), summary: Some("ls".into()) }).is_some());
        assert_eq!(n.tool_summary(), "툴 0/1 완료");
        assert!(n.narrate(&SseEvent::ToolDone { id: "t1".into() }).is_some());
        assert_eq!(n.tool_summary(), "툴 1/1 완료");
    }

    #[test]
    fn final_text_captured_on_done() {
        let mut n = Narrator::new();
        n.narrate(&SseEvent::TextDelta { text: "최종 ".into() });
        n.narrate(&SseEvent::TextDelta { text: "답변".into() });
        n.narrate(&SseEvent::Done);
        assert_eq!(n.final_text(), Some("최종 답변"));
    }

    #[test]
    fn error_is_formatted() {
        let mut n = Narrator::new();
        let out = n.narrate(&SseEvent::Error { message: "timeout".into(), code: Some("et".into()) });
        assert_eq!(out, Some("❌ timeout (et)".into()));
    }

    #[test]
    fn reset_clears_state() {
        let mut n = Narrator::new();
        n.narrate(&SseEvent::TextDelta { text: "임시".into() });
        n.reset();
        assert_eq!(n.buffer(), "");
        assert_eq!(n.final_text(), None);
        assert_eq!(n.tool_summary(), "툴 0/0 완료");
    }
}
