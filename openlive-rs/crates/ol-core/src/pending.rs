// ⛔ OpenLive Rust 단일 거처: openlive-rs. (E1 소유)
//! 501 스텁 규율 — `PLAN-4agents-parallel.md` §6-1.
//!
//! P0~P1 동안 미구현 라우트는 501 을 반환하고, `golden_diff` 는 이를 허용한다.
//! 주 6 게이트에서 [`PENDING_ALLOWED`] 를 `false` 로 바꾸면 **501 이 즉시 실패**가 된다.
//!
//! ```text
//! // P0/P1 (지금)
//! pub const PENDING_ALLOWED: bool = true;
//! // 주 6 게이트 — 이 한 줄이 WP2.4(ingress/launchd) 착수 허가다.
//! pub const PENDING_ALLOWED: bool = false;
//! ```
//!
//! 왜 상수가 아니라 빌드 플래그도 쓰나: 상수를 바꾸는 커밋은 **git 히스토리에 남는
//! 명시적 승인**이 된다. 환경변수는 CI 에서 조용히 켜질 수 있어 부적절하다.

use serde::{Deserialize, Serialize};

/// 501 을 허용하는가. **주 6 게이트에서 `false` 로 바꾼다.**
///
/// 이 값이 `true` 인 동안은 "Rust 가 아직 다 대답하지 못한다"는 뜻이다.
pub const PENDING_ALLOWED: bool = true;

/// 미구현 라우트의 계약 응답 — `501`.
///
/// `owner` 와 `golden` 을 함께 보내 **누가 무엇을 만들어야 하는지** 응답만 보고 알 수 있게 한다.
/// (E2 가 E3/E4 를 기다리며 프록시할 때 이 정보로 분기한다.)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NotImplemented {
    pub error: String,
    pub contract: String,
    pub owner: String,
    pub golden: String,
}

impl NotImplemented {
    /// 표준 501 본문을 만든다.
    pub fn new(contract: &str, owner: &str, golden: &str) -> Self {
        Self {
            error: "not_implemented".to_string(),
            contract: contract.to_string(),
            owner: owner.to_string(),
            golden: golden.to_string(),
        }
    }

    /// HTTP 상태 코드 — 항상 501.
    pub fn status() -> u16 {
        501
    }
}

/// golden status 가 501 일 때 **허용할지** 판정한다.
///
/// `PENDING_ALLOWED=true` 면 허용(true), `false` 면 불허(false).
pub fn allows_pending(status: u64) -> bool {
    status != 501 || PENDING_ALLOWED
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn not_implemented_body_is_self_describing() {
        let n = NotImplemented::new("VoiceFamily[]", "E4", "golden/api/voice_engines.json");
        let v = serde_json::to_value(&n).unwrap();
        assert_eq!(v["error"], "not_implemented");
        assert_eq!(v["owner"], "E4");
        assert_eq!(v["golden"], "golden/api/voice_engines.json");
        assert_eq!(NotImplemented::status(), 501);
    }

    #[test]
    fn pending_gate_currently_open() {
        // 주 6 에 이 테스트를 지우고 `false` 를 확인하는 테스트로 바꾼다.
        assert!(PENDING_ALLOWED, "게이트가 닫혔다면 이 테스트를 갱신해야 한다");
        assert!(allows_pending(501));
        assert!(allows_pending(200));
    }
}
