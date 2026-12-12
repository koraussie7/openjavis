// ⛔ OpenLive Rust 단일 거처: openlive-rs. 이 파일을 다른 저장소·폴더에 복사하지 마라.
//! 연상 엔진 — `subconscious-skill/.subconscious/memory/associator.py` 의 이식.
//!
//! 파이프라인 Stage 2. 새 기억과 기존 기억 사이에 **관계 그래프**를 만든다.
//! 파일 I/O 가 없도록 `MemoryIndex` 를 인자로 받는 순수 함수로 설계했다
//! (Python 원본은 `Storage` 를 통해 직접 읽고 씀).

use crate::schema::{MemoryIndex, MemoryRelation, RelationType};
use crate::MemoryType;

/// 태그 완전 일치 가중치
pub const WEIGHT_EXACT_TAG_MATCH: f64 = 0.8;
/// 태그 부분 일치 가중치
pub const WEIGHT_PARTIAL_TAG_MATCH: f64 = 0.5;
/// 같은 프로젝트 가중치
pub const WEIGHT_SAME_PROJECT: f64 = 0.6;
/// 키워드 일치 가중치
pub const WEIGHT_KEYWORD_MATCH: f64 = 0.4;
/// 약한 관계 가중치
pub const WEIGHT_WEAK: f64 = 0.2;

/// 한 번의 매칭 결과 — `MatchResult`.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchResult {
    pub target_id: String,
    pub relation_type: RelationType,
    pub strength: f64,
    pub description: String,
}

/// 연상 엔진 — `Associator`.
pub struct Associator<'a> {
    index: &'a MemoryIndex,
}

impl<'a> Associator<'a> {
    pub fn new(index: &'a MemoryIndex) -> Self {
        Self { index }
    }

    /// 한 기억에 대해 연상을 수행하고, 새 관계를 반환한다(호출측이 저장).
    pub fn associate(
        &self,
        source_id: &str,
        source_text: &str,
        source_tags: Option<&[String]>,
        source_project: &str,
    ) -> Vec<MemoryRelation> {
        let mut matches: Vec<MatchResult> = Vec::new();
        if let Some(tags) = source_tags {
            matches.extend(self.match_by_tags(source_id, tags));
        }
        if !source_project.is_empty() {
            matches.extend(self.match_by_project(source_id, source_project));
        }
        if !source_text.is_empty() {
            matches.extend(self.match_by_keywords(source_id, source_text));
        }
        self.merge_matches(matches)
            .into_iter()
            .map(|m| MemoryRelation {
                source_id: source_id.to_string(),
                target_id: m.target_id,
                relation_type: m.relation_type,
                strength: m.strength,
                description: m.description,
                ..Default::default()
            })
            .collect()
    }

    fn active_entries<'b>(
        &'b self,
        source_id: &'b str,
    ) -> impl Iterator<Item = &'b crate::schema::MemoryIndexEntry> + 'b {
        self.index
            .entries
            .iter()
            .filter(move |e| e.memory_id != source_id && !e.archived)
    }

    fn match_by_tags(&self, source_id: &str, tags: &[String]) -> Vec<MatchResult> {
        let tag_set: std::collections::BTreeSet<String> =
            tags.iter().map(|t| t.to_lowercase()).collect();
        let mut out = Vec::new();
        for entry in self.active_entries(source_id) {
            let entry_tags: std::collections::BTreeSet<String> =
                entry.tags.iter().map(|t| t.to_lowercase()).collect();
            let common: Vec<&String> = tag_set.intersection(&entry_tags).collect();
            if common.is_empty() {
                continue;
            }
            let (strength, desc) = if tag_set == entry_tags {
                (
                    WEIGHT_EXACT_TAG_MATCH,
                    format!("태그 완전 일치: {}", join(&common)),
                )
            } else {
                let denom = tag_set.len().max(entry_tags.len()).max(1) as f64;
                let ratio = common.len() as f64 / denom;
                (
                    WEIGHT_PARTIAL_TAG_MATCH * ratio,
                    format!("태그 겹침: {}", join(&common)),
                )
            };
            out.push(MatchResult {
                target_id: entry.memory_id.clone(),
                relation_type: RelationType::Similar,
                strength: round2(strength),
                description: desc,
            });
        }
        out
    }

    fn match_by_project(&self, source_id: &str, project: &str) -> Vec<MatchResult> {
        let project_lower = project.to_lowercase();
        let mut out = Vec::new();
        for entry in self.active_entries(source_id) {
            if entry.title.to_lowercase().contains(&project_lower) {
                out.push(MatchResult {
                    target_id: entry.memory_id.clone(),
                    relation_type: RelationType::Temporal,
                    strength: WEIGHT_SAME_PROJECT,
                    description: format!("같은 프로젝트: {}", project),
                });
            }
        }
        out
    }

    fn match_by_keywords(&self, source_id: &str, text: &str) -> Vec<MatchResult> {
        let words = keywords(text);
        if words.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for entry in self.active_entries(source_id) {
            let title_lower = entry.title.to_lowercase();
            let hit = words.iter().filter(|w| title_lower.contains(*w)).count();
            if hit >= 2 {
                out.push(MatchResult {
                    target_id: entry.memory_id.clone(),
                    relation_type: RelationType::Similar,
                    strength: round2(WEIGHT_KEYWORD_MATCH * (hit as f64 / 4.0).min(1.0)),
                    description: format!("키워드 겹침: {} 개", hit),
                });
            }
        }
        out
    }

    /// 같은 target 에 대해 가장 강한 관계만 남긴다.
    fn merge_matches(&self, matches: Vec<MatchResult>) -> Vec<MatchResult> {
        let mut merged: std::collections::BTreeMap<String, MatchResult> =
            std::collections::BTreeMap::new();
        for m in matches {
            merged
                .entry(m.target_id.clone())
                .and_modify(|cur| {
                    if m.strength > cur.strength {
                        *cur = m.clone();
                    }
                })
                .or_insert(m);
        }
        merged.into_values().collect()
    }
}

fn join(v: &[&String]) -> String {
    let mut s: Vec<&str> = v.iter().map(|x| x.as_str()).collect();
    s.sort_unstable();
    s.join(", ")
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// 아주 단순한 키워드 추출: 소문자화 후 공백 분리, 2글자 이상, 중복 제거.
fn keywords(text: &str) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
        .filter(|w| w.chars().count() >= 2)
        .filter(|w| seen.insert(w.to_string()))
        .map(|w| w.to_string())
        .collect()
}

/// 편의: 기억 유형별 인덱스 제목 규칙을 한 곳에 모음(원본 Storage 와 동일).
pub fn title_for(memory_type: MemoryType, summary: &str, concept: &str, pattern: &str) -> String {
    match memory_type {
        MemoryType::Episodic => summary.chars().take(80).collect(),
        MemoryType::Semantic => concept.to_string(),
        MemoryType::Procedural => pattern.to_string(),
    }
}
