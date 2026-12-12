// ⛔ OpenLive Rust 단일 거처: openlive-rs. 이 파일을 다른 저장소·폴더에 복사하지 마라.
//! 패턴 인식 규칙 — `subconscious-skill/.subconscious/models/patterns.py` 의 이식.
//!
//! "이런 상황을 전에 본 적 있다" 를 판정하는 템플릿.

use serde::{Deserialize, Serialize};

/// 패턴 범주 — `PatternCategory`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatternCategory {
    BugHunt,
    ArchDecision,
    CodeStyle,
    Pitfall,
    Workflow,
    Learning,
    Communication,
}

/// 행동 패턴 템플릿 — `PatternTemplate`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PatternTemplate {
    pub name: String,
    pub category: PatternCategory,
    pub description: String,
    /// 트리거 키워드/신호
    pub triggers: Vec<String>,
    /// 패턴으로 확정되기 위한 최소 발생 횟수
    pub min_occurrences: u64,
    /// 패턴의 중요도 기초값
    pub weight: f64,
}

/// 원본 `BUILTIN_PATTERNS` 와 동일한 5종.
pub fn builtin_patterns() -> Vec<PatternTemplate> {
    vec![
        PatternTemplate {
            name: "반복 디버깅 같은 모듈".into(),
            category: PatternCategory::BugHunt,
            description: "사용자가 같은 모듈/함수를 연속해서 디버깅 — 근본 원인이 남아 있을 수 있음".into(),
            triggers: vec!["안 먹", "안됨", "에러", "bug", "디버깅", "여전히", "또 나"].iter().map(|s| s.to_string()).collect(),
            min_occurrences: 2,
            weight: 0.6,
        },
        PatternTemplate {
            name: "아키텍처 결정 미기록".into(),
            category: PatternCategory::ArchDecision,
            description: "중요한 아키텍처/기술 선택을 했지만 이유를 남기지 않음".into(),
            triggers: vec!["선정", "바꾸", "교체", "쓰기로", "이전"].iter().map(|s| s.to_string()).collect(),
            min_occurrences: 1,
            weight: 0.5,
        },
        PatternTemplate {
            name: "같은 함정 반복".into(),
            category: PatternCategory::Pitfall,
            description: "서로 다른 시점에 같은 함정/오류를 만남".into(),
            triggers: vec!["또 까먹", "또 밟", "또 이거", "예전 문제"].iter().map(|s| s.to_string()).collect(),
            min_occurrences: 2,
            weight: 0.7,
        },
        PatternTemplate {
            name: "코딩 스타일 고정".into(),
            category: PatternCategory::CodeStyle,
            description: "비슷한 코드 패턴을 반복 — 개인 스타일이 형성됨".into(),
            triggers: vec!["나는 이게 좋", "습관", "항상 이렇게"].iter().map(|s| s.to_string()).collect(),
            min_occurrences: 3,
            weight: 0.3,
        },
        PatternTemplate {
            name: "새 영역 학습".into(),
            category: PatternCategory::Learning,
            description: "낯선 기술 스택/영역에 접촉 중".into(),
            triggers: vec!["처음 써", "안 써봤", "초보", "잘 몰라", "알아보"].iter().map(|s| s.to_string()).collect(),
            min_occurrences: 1,
            weight: 0.4,
        },
    ]
}

/// 텍스트를 패턴 매칭해 히트한 템플릿 목록을 돌려준다. 단순 키워드 매칭.
pub fn match_patterns(text: &str, patterns: &[PatternTemplate]) -> Vec<PatternTemplate> {
    let text_lower = text.to_lowercase();
    patterns
        .iter()
        .filter(|p| p.triggers.iter().any(|t| text_lower.contains(&t.to_lowercase())))
        .cloned()
        .collect()
}
