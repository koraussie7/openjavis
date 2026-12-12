// ⛔ OpenLive Rust 단일 거처: openlive-rs. 이 파일을 다른 저장소·폴더에 복사하지 마라.
//! 중요도 가중치 모델 — `subconscious-skill/.subconscious/models/importance.py` 의 1:1 이식.
//!
//! 기억의 생존 주기를 결정한다. **무엇을 기억하고 무엇을 잊을지.**

/// 새 기억의 초기 기초 점수
pub const WEIGHT_BASE_INITIAL: f64 = 0.5;
/// 반복 1회당 빈도 가산
pub const WEIGHT_FREQUENCY_PER_OCCUR: f64 = 0.05;
/// 빈도 가산 상한
pub const WEIGHT_FREQUENCY_CAP: f64 = 0.3;
/// 사용자 명시 확인 가산
pub const WEIGHT_CONFIRMED: f64 = 0.15;
/// 높은 관련성 가산
pub const WEIGHT_RELEVANCE_HIGH: f64 = 0.3;
/// 중간 관련성 가산
pub const WEIGHT_RELEVANCE_MED: f64 = 0.15;
/// 낮은 관련성 가산
pub const WEIGHT_RELEVANCE_LOW: f64 = 0.05;
/// 기본 감쇠량
pub const DECAY_RATE_DEFAULT: f64 = 0.05;
/// 아카이브 임계값
pub const ARCHIVE_THRESHOLD: f64 = 0.1;
/// 참조되었을 때의 가산
pub const BOOST_ON_REFERENCE: f64 = 0.1;

/// 새 기억의 초기 기초 점수.
pub fn calc_base_initial() -> f64 {
    WEIGHT_BASE_INITIAL
}

/// 발생 횟수로부터 빈도 가산.
pub fn calc_frequency_bonus(count: u64) -> f64 {
    (count as f64 * WEIGHT_FREQUENCY_PER_OCCUR).min(WEIGHT_FREQUENCY_CAP)
}

/// 관련성 가산.
///
/// * `keyword_matches` — 키워드 매칭 수
/// * `project_overlap` — 같은 프로젝트인지
/// * `recent_days` — 최근 며칠 이내인지(없으면 검사하지 않음)
pub fn calc_relevance_bonus(
    keyword_matches: usize,
    project_overlap: bool,
    recent_days: Option<u64>,
) -> f64 {
    let mut score = if keyword_matches >= 3 {
        WEIGHT_RELEVANCE_HIGH
    } else if keyword_matches >= 1 {
        WEIGHT_RELEVANCE_MED
    } else {
        WEIGHT_RELEVANCE_LOW
    };
    if project_overlap {
        score += 0.1;
    }
    if matches!(recent_days, Some(d) if d <= 7) {
        score += 0.1;
    }
    score.min(0.5)
}

/// 아카이브해야 하는가(임계값 미만).
pub fn should_archive(total_score: f64) -> bool {
    total_score < ARCHIVE_THRESHOLD
}

/// 한 번 감쇠. `pinned` 면 무효.
pub fn apply_decay(current_base: f64, pinned: bool, decay_rate: f64) -> f64 {
    if pinned {
        return current_base;
    }
    (current_base - decay_rate).max(0.0)
}

/// 참조되었을 때의 가산.
pub fn apply_reference_boost(current_base: f64) -> f64 {
    (current_base + BOOST_ON_REFERENCE).min(1.0)
}
