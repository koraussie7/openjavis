// ⛔ OpenLive Rust 단일 거처: openlive-rs. 이 파일을 다른 저장소·폴더에 복사하지 마라.
//! 응축 + 고정 + 망각 — `subconscious-skill/.subconscious/memory/consolidator.py` 의 이식.
//!
//! 원본은 `Storage` 를 직접 만지지만, 이식본은 **인덱스 변환 함수 + 순수 계산**으로 나눴다.
//! 저장은 호출측(ol-server/ol-acp 배선)이 담당한다.

use std::collections::BTreeMap;

use crate::importance::{
    apply_decay, apply_reference_boost, calc_frequency_bonus, should_archive, ARCHIVE_THRESHOLD,
    DECAY_RATE_DEFAULT,
};
use crate::patterns::{match_patterns, PatternTemplate};
use crate::schema::{
    CondensedInsight, MemoryIndex, MemoryIndexEntry, MemoryRelation, MemoryType,
    ProceduralMemory, RelationType,
};

/// 응축 결과 — 원본 `condense()` 반환값.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CondenseResult {
    pub insights: Vec<CondensedInsight>,
}

/// 고정/감쇠 통계 — 원본 `consolidate()` 반환값.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConsolidateStats {
    pub boosted: usize,
    pub decayed: usize,
    pub archived: usize,
}

/// 파이프라인 밖에서 응축만 실행한다(Stage 3).
///
/// * `summaries_of(id)` — 인덱스 항목 ID 로부터 요약 문자열을 얻는 클로저.
///   원본 `Storage.load_episodic/semantic/procedural` 에 대응.
pub fn condense<F>(
    index: &MemoryIndex,
    min_cluster: usize,
    mut summaries_of: F,
) -> Vec<CondensedInsight>
where
    F: FnMut(&str) -> Option<String>,
{
    let active: Vec<&MemoryIndexEntry> = index.entries.iter().filter(|e| !e.archived).collect();
    if active.len() < min_cluster {
        return Vec::new();
    }
    let tag_clusters = cluster_by_tags(&active, min_cluster);
    let relation_clusters = cluster_by_relations(&active, index, min_cluster);

    let mut seen: std::collections::BTreeSet<Vec<String>> = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for cluster in tag_clusters.into_iter().chain(relation_clusters) {
        let mut key = cluster.clone();
        key.sort();
        if !seen.insert(key) {
            continue;
        }
        let summaries: Vec<String> = cluster
            .iter()
            .filter_map(|id| summaries_of(id))
            .map(|s| s.chars().take(200).collect())
            .collect();
        if summaries.is_empty() {
            continue;
        }
        out.push(CondensedInsight {
            source_ids: cluster.clone(),
            cluster_size: cluster.len(),
            abstraction: generate_abstraction(&summaries),
            implication: generate_implication(&summaries),
            ..Default::default()
        });
    }
    out
}

fn cluster_by_tags(entries: &[&MemoryIndexEntry], min_size: usize) -> Vec<Vec<String>> {
    let mut tag_to_ids: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for e in entries {
        for tag in &e.tags {
            tag_to_ids
                .entry(tag.to_lowercase())
                .or_default()
                .push(e.memory_id.clone());
        }
    }
    tag_to_ids
        .into_values()
        .filter(|ids| ids.len() >= min_size)
        .map(|mut ids| {
            ids.sort();
            ids.dedup();
            ids
        })
        .collect()
}

fn cluster_by_relations(
    entries: &[&MemoryIndexEntry],
    index: &MemoryIndex,
    min_size: usize,
) -> Vec<Vec<String>> {
    let mut adj: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for rel in &index.relations {
        if rel.strength >= 0.5 {
            adj.entry(&rel.source_id).or_default().push(&rel.target_id);
            adj.entry(&rel.target_id).or_default().push(&rel.source_id);
        }
    }
    let mut visited: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut clusters = Vec::new();
    for entry in entries {
        if visited.contains(&entry.memory_id) {
            continue;
        }
        let component = dfs(&entry.memory_id, &adj, &mut visited);
        if component.len() >= min_size {
            clusters.push(component);
        }
    }
    clusters
}

fn dfs<'a>(
    start: &str,
    adj: &BTreeMap<&'a str, Vec<&'a str>>,
    visited: &mut std::collections::BTreeSet<String>,
) -> Vec<String> {
    let mut stack = vec![start.to_string()];
    let mut component = Vec::new();
    while let Some(cur) = stack.pop() {
        if !visited.insert(cur.clone()) {
            continue;
        }
        component.push(cur.clone());
        if let Some(neighbors) = adj.get(cur.as_str()) {
            for n in neighbors {
                if !visited.contains(*n) {
                    stack.push((*n).to_string());
                }
            }
        }
    }
    component.sort();
    component
}

fn generate_abstraction(summaries: &[String]) -> String {
    if summaries.is_empty() {
        return String::new();
    }
    let joined = summaries.iter().take(5).cloned().collect::<Vec<_>>().join(" ");
    let head: String = joined.chars().take(120).collect();
    format!("[응축] {} 개 동종 기억 — 주제: {}...", summaries.len(), head)
}

fn generate_implication(summaries: &[String]) -> String {
    match summaries.len() {
        n if n >= 5 => format!("이 패턴이 {}회 나타남 — 습관적 전략으로 고정할 것을 권장.", n),
        n if n >= 3 => format!("이 패턴이 {}회 나타남 — 주의 깊게 볼 만하다.", n),
        _ => "패턴 인식 중 — 더 많은 표본 필요.".to_string(),
    }
}

/// 전역 감쇠 + 참조 가산 (Stage 4 의 계산 부분).
///
/// `new_ids` — 이번 라운드에 새로 만든 기억 ID. 감쇠 대상에서 제외.
/// 각 항목의 `importance` 는 `entries` 와 **같은 순서**로 대응한다고 가정한다.
/// 호출측이 반환된 `(entry_id, new_base_score, archived)` 로 실제 기억을 갱신하면 된다.
pub fn consolidate_scores(
    entries: &[MemoryIndexEntry],
    new_ids: &[String],
    relations: &[MemoryRelation],
    base_of: impl Fn(&str) -> Option<f64>,
    pinned_of: impl Fn(&str) -> bool,
) -> (Vec<(String, f64, bool)>, ConsolidateStats) {
    let mut stats = ConsolidateStats::default();
    let mut updates = Vec::new();

    // 1) 새 기억에 의해 참조된 기존 기억 → 가산
    let mut boosted: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for rel in relations {
        if new_ids.contains(&rel.source_id) && !boosted.contains(&rel.target_id) {
            boosted.insert(rel.target_id.clone());
        }
    }
    for target in &boosted {
        if let Some(entry) = entries.iter().find(|e| &e.memory_id == target) {
            if entry.archived {
                continue;
            }
            if let Some(base) = base_of(target) {
                let new_base = apply_reference_boost(base);
                updates.push((target.clone(), new_base, false));
                stats.boosted += 1;
            }
        }
    }

    // 2) 전역 감쇠 (새 기억·이미 갱신된 기억 제외)
    for entry in entries {
        if new_ids.contains(&entry.memory_id) || entry.archived {
            continue;
        }
        if updates.iter().any(|(id, _, _)| id == &entry.memory_id) {
            continue;
        }
        if let Some(base) = base_of(&entry.memory_id) {
            let pinned = pinned_of(&entry.memory_id);
            let new_base = apply_decay(base, pinned, DECAY_RATE_DEFAULT);
            updates.push((entry.memory_id.clone(), new_base, false));
            stats.decayed += 1;
        }
    }

    // 3) 아카이브 판정 — 호출측이 이 값을 보고 실제 아카이브 여부를 결정한다.
    stats.archived = updates.iter().filter(|(_, base, _)| should_archive(*base)).count();
    (updates, stats)
}

/// 패턴 추출 — 원본 `extract_patterns()`.
///
/// `summaries` 는 `(memory_id, summary)` 쌍. 템플릿이 `min_occurrences` 이상 히트하면
/// `ProceduralMemory` 를 하나 만든다. 호출측이 인덱스에 저장해야 한다.
pub fn extract_patterns(
    summaries: &[(String, String)],
    templates: &[PatternTemplate],
) -> Vec<ProceduralMemory> {
    let mut found = Vec::new();
    for template in templates {
        let mut source_ids = Vec::new();
        for (id, summary) in summaries {
            if !match_patterns(summary, std::slice::from_ref(template)).is_empty() {
                source_ids.push(id.clone());
            }
        }
        let count = source_ids.len() as u64;
        if count >= template.min_occurrences {
            found.push(ProceduralMemory {
                pattern_name: template.name.clone(),
                trigger_conditions: template.triggers.clone(),
                frequency: count as i64,
                confidence: (count as f64 / 10.0).min(1.0),
                source_episodic_ids: source_ids,
                tags: vec![format!("{:?}", template.category), "pattern".into()],
                importance: crate::ImportanceScore {
                    base: template.weight,
                    frequency: calc_frequency_bonus(count),
                    ..Default::default()
                },
                ..Default::default()
            });
        }
    }
    found
}

/// 낮은 중요도 아카이브 임계값 (원본 `ARCHIVE_THRESHOLD` 재노출).
pub fn archive_threshold() -> f64 {
    ARCHIVE_THRESHOLD
}

/// 관계 강도에 따른 관계형 — Python `_cluster_by_relations` 임계값 상수 미러.
pub const STRONG_RELATION_THRESHOLD: f64 = 0.5;

/// 내부: `MemoryType` 별 인덱스 제목 — associator 의 `title_for` 와 동일 규칙.
pub fn entry_title(memory_type: MemoryType, summary: &str, concept: &str, pattern: &str) -> String {
    crate::associator::title_for(memory_type, summary, concept, pattern)
}

/// `RelationType` 을 강한 관계로 볼 수 있는지(관계 클러스터링용).
pub fn is_strong(rel: &MemoryRelation) -> bool {
    rel.strength >= STRONG_RELATION_THRESHOLD && rel.relation_type != RelationType::Contrast
}
