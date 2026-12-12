// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! ol-flow::engine — FlowEvent 처리.
//!
//! `FlowEvent` 시퀀스를 앞에서부터 처리하고, 툴 호출 단계(ToolStart → ToolDone)
//! 를 추적한다. 모든 함수는 순수하며 I/O 는 없다.

use ol_core::FlowEvent;

/// 한 처리 단계의 결과.
#[derive(Debug, Clone, PartialEq)]
pub struct FlowResult {
    /// 생성된 출력 이벤트들.
    pub events: Vec<FlowEvent>,
    /// 툴 호출이 보류 중인가.
    pub tool_pending: bool,
}

/// FlowEvent 처리 엔진.
pub struct FlowEngine {
    /// 누적된 이벤트.
    events: Vec<FlowEvent>,
    /// 진행 중인 툴 호출 (tool 이름 → 시작 여부).
    pending_tools: Vec<String>,
}

impl Default for FlowEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl FlowEngine {
    pub fn new() -> Self {
        Self { events: Vec::new(), pending_tools: Vec::new() }
    }

    /// FlowEvent 하나를 처리한다.
    pub fn step(&mut self, event: FlowEvent) -> FlowResult {
        self.events.push(event.clone());
        let mut tool_pending = !self.pending_tools.is_empty();

        match &event {
            FlowEvent::ToolStart { tool, .. } => {
                if !self.pending_tools.contains(tool) {
                    self.pending_tools.push(tool.clone());
                }
                tool_pending = true;
            }
            FlowEvent::ToolDone { tool, .. } => {
                self.pending_tools.retain(|t| t != tool);
                tool_pending = !self.pending_tools.is_empty();
            }
            FlowEvent::Done => {
                self.pending_tools.clear();
                tool_pending = false;
            }
            FlowEvent::Error { .. } => {
                self.pending_tools.clear();
                tool_pending = false;
            }
            _ => {}
        }

        FlowResult { events: self.events.clone(), tool_pending }
    }

    /// 누적된 이벤트 반환.
    pub fn events(&self) -> &[FlowEvent] {
        &self.events
    }

    /// 보류 중인 툴 목록 반환.
    pub fn pending_tools(&self) -> &[String] {
        &self.pending_tools
    }

    /// 리셋.
    pub fn reset(&mut self) {
        self.events.clear();
        self.pending_tools.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_start_then_done() {
        let mut eng = FlowEngine::new();
        let r = eng.step(FlowEvent::ToolStart { tool: "bash".into(), summary: Some("ls".into()) });
        assert!(r.tool_pending);
        assert_eq!(r.events.len(), 1);

        let r = eng.step(FlowEvent::ToolDone { tool: "bash".into(), ok: true, error: None });
        assert!(!r.tool_pending);
        assert_eq!(r.events.len(), 2);
    }

    #[test]
    fn done_clears_pending() {
        let mut eng = FlowEngine::new();
        eng.step(FlowEvent::ToolStart { tool: "bash".into(), summary: None });
        assert!(eng.pending_tools().len() == 1);
        eng.step(FlowEvent::Done);
        assert!(eng.pending_tools().is_empty());
    }

    #[test]
    fn error_clears_pending() {
        let mut eng = FlowEngine::new();
        eng.step(FlowEvent::ToolStart { tool: "bash".into(), summary: None });
        assert!(eng.pending_tools().len() == 1);
        eng.step(FlowEvent::Error { message: "fail".into(), code: None });
        assert!(eng.pending_tools().is_empty());
    }

    #[test]
    fn reset_clears_all() {
        let mut eng = FlowEngine::new();
        eng.step(FlowEvent::TextDelta { text: "hi".into() });
        eng.reset();
        assert!(eng.events().is_empty());
        assert!(eng.pending_tools().is_empty());
    }
}
