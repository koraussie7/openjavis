// ⛔ OpenLive Rust 단일 거처: openlive-rs. 이 파일을 다른 저장소·폴더에 복사하지 마라.
//! 인코더 — `subconscious-skill/.subconscious/memory/encoder.py` 의 이식.
//!
//! 파이프라인 Stage 1. 세션 텍스트 → 구조화된 `EpisodicMemory`.
//! 원본과 같이 **휴리스틱만** 쓴다(LLM 호출 없음 = 토큰 0).

use crate::importance::calc_base_initial;
use crate::schema::{EpisodicMemory, ImportanceScore};

/// 트랜스크립트를 나눠 여러 기억으로 인코딩한다(원본 `encode_session`).
pub fn encode_session(
    transcript: &str,
    project: &str,
    user_tags: Option<&[String]>,
) -> Vec<EpisodicMemory> {
    let segments = split_transcript(transcript);
    let mut out = Vec::new();
    for seg in segments {
        if seg.trim().chars().count() < 20 {
            continue;
        }
        out.push(encode_simple(
            &take_chars(&seg, 120),
            &take_chars(&seg, 500),
            Some(extract_decisions(&seg)),
            &extract_outcome(&seg),
            project,
            user_tags,
        ));
    }
    out
}

/// 한 건의 기억을 직접 만든다(원본 `encode_simple`).
pub fn encode_simple(
    context: &str,
    summary: &str,
    decisions: Option<Vec<String>>,
    outcome: &str,
    project: &str,
    tags: Option<&[String]>,
) -> EpisodicMemory {
    let mut all_tags: Vec<String> = tags.map(|t| t.to_vec()).unwrap_or_default();
    all_tags.extend(auto_tags(summary));
    all_tags.sort();
    all_tags.dedup();

    EpisodicMemory {
        project: project.to_string(),
        context: context.trim().to_string(),
        summary: summary.trim().to_string(),
        key_decisions: decisions.unwrap_or_default(),
        outcome: outcome.trim().to_string(),
        tags: all_tags,
        importance: ImportanceScore {
            base: calc_base_initial(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// 빈 줄 또는 Markdown `## `/`### ` 기준 분할(원본 `_split_transcript`).
pub fn split_transcript(transcript: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in transcript.lines() {
        if line.trim().is_empty() && !current.is_empty() {
            segments.push(current.join("\n"));
            current.clear();
        } else if line.starts_with("## ") || line.starts_with("### ") {
            if !current.is_empty() {
                segments.push(current.join("\n"));
                current.clear();
            }
            current.push(line);
        } else {
            current.push(line);
        }
    }
    if !current.is_empty() {
        segments.push(current.join("\n"));
    }
    segments
}

/// 결정점 추출(원본 `_extract_decisions`).
pub fn extract_decisions(text: &str) -> Vec<String> {
    const KEYWORDS: &[&str] = &[
        "결정", "선택", "바꾸", "교체", "쓰기로", "선정", "채택", "폐기", "이전",
        "decide", "chose", "switch", "migrate",
    ];
    text.lines()
        .filter(|line| {
            let l = line.to_lowercase();
            KEYWORDS.iter().any(|k| l.contains(k))
        })
        .map(|line| take_chars(line.trim(), 200))
        .collect()
}

/// 결과/결론 추출(원본 `_extract_outcome`).
pub fn extract_outcome(text: &str) -> String {
    const KEYWORDS: &[&str] = &["결론", "결과", "최종", "그래서", "result", "conclusion"];
    for line in text.lines() {
        let l = line.to_lowercase();
        if KEYWORDS.iter().any(|k| l.contains(k)) {
            return take_chars(line.trim(), 300);
        }
    }
    String::new()
}

/// 자동 태그(원본 `_auto_tags`). 원본 중국어 키워드를 한국어/영어 혼용으로 옮겼다.
pub fn auto_tags(text: &str) -> Vec<String> {
    const TAG_MAP: &[(&str, &[&str])] = &[
        ("debug", &["디버그", "버그", "오류", "에러", "예외", "안 됨", "안됨", "bug", "error"]),
        ("arch", &["아키텍처", "설계", "리팩터", "리팩토링", "선정", "architect"]),
        ("test", &["테스트", "단위 테스트", "통합 테스트", "test"]),
        ("deploy", &["배포", "출시", "CI", "CD", "deploy"]),
        ("docs", &["문서", "README", "주석", "docs"]),
        ("security", &["보안", "권한", "인증", "암호화", "security"]),
        ("perf", &["성능", "최적화", "지연", "캐시", "perf"]),
    ];
    let lower = text.to_lowercase();
    TAG_MAP
        .iter()
        .filter(|(_, kws)| kws.iter().any(|k| lower.contains(&k.to_lowercase())))
        .map(|(tag, _)| tag.to_string())
        .collect()
}

fn take_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
