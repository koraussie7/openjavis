// ⛔ OpenLive Rust 단일 거처: openlive-rs. 이 파일을 다른 저장소·폴더에 복사하지 마라.
//! 세션 수명주기 훅 — Claude Code 의 `SessionStart`/`SessionEnd` hook 에 대응하는 API.
//!
//! Python 원본은 셸 hook + `Storage`(파일 I/O) 였지만, OpenLive Rust 는 **호출측이 시점을
//! 잡는 콜백**. 그래서 이 모듈은 파일을 만지지 않고, 인메모리 `MemoryIndex` 만 다룬다.
//!
//! ```text
//! 세션 시작:  hooks.start_session()  →  whisper 주입 텍스트(+) / SSE Status
//! 턴 종료:    hooks.record_turn(..)  →  EpisodicMemory + 관계
//! 세션 종료:  hooks.end_session()    →  인코딩·연상·응축·감쇠·패턴 · 통계
//! ```

use crate::associator::Associator;
use crate::consolidator::{condense, consolidate_scores, extract_patterns, ConsolidateStats};
use crate::encoder::encode_simple;
use crate::importance::calc_base_initial;
use crate::patterns::builtin_patterns;
use crate::schema::{
    EpisodicMemory, ImportanceScore, MemoryIndex, MemoryIndexEntry, MemoryRelation,
    MemoryType, ProceduralMemory,
};
use crate::whisper::{build_messages, WhisperSystem};
use crate::WhisperMode;

/// 세션 종료 통계 — 원본 파이프라인 로그(`[subconscious] 管道: ...`)의 등가물.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionReport {
    /// 기록된 에피소딕 기억 수
    pub recorded: usize,
    /// 새로 만든 관계 수
    pub associated: usize,
    /// 새 응축 insight 수
    pub condensed: usize,
    /// 새 프로그램 기억 수
    pub patterns: usize,
    pub consolidation: ConsolidateStats,
    /// 다음 세션에 주입할 whisper 텍스트(빈 문자열이면 없음)
    pub whisper: String,
}

/// 세션 수명주기 + 기억 인덱스를 함께 들고 다니는 단순 컨테이너.
///
/// 스레드 간 공유가 필요하면 호출측에서 `Arc<Mutex<MemoryHooks>>` 로 감싼다
/// (이 크레이트는 런타임/락 라이브러리에 의존하지 않는다).
pub struct MemoryHooks {
    index: MemoryIndex,
    project: String,
    /// 이번 세션에서 아직 저장 안 된 턴 텍스트(터미널/툴 출력 포함 가능)
    pending: Vec<String>,
    /// 이 세션에서 새로 만든 기억 ID
    new_ids: Vec<String>,
    /// 이 세션에서 만든 관계
    new_relations: Vec<MemoryRelation>,
    /// whisper 중복 방지용 — 세션을 넘어 유지된다.
    spoken: std::collections::BTreeSet<String>,
    mode: WhisperMode,
}

impl MemoryHooks {
    pub fn new(project: impl Into<String>, mode: WhisperMode) -> Self {
        Self {
            index: MemoryIndex::default(),
            project: project.into(),
            pending: Vec::new(),
            new_ids: Vec::new(),
            new_relations: Vec::new(),
            spoken: Default::default(),
            mode,
        }
    }

    /// 이미 존재하는 인덱스(예: `~/.claude/memory/memory_index.json`)로 시작한다.
    pub fn with_index(
        project: impl Into<String>,
        mode: WhisperMode,
        index: MemoryIndex,
    ) -> Self {
        let mut s = Self::new(project, mode);
        s.index = index;
        s
    }

    pub fn index(&self) -> &MemoryIndex {
        &self.index
    }

    pub fn mode(&self) -> WhisperMode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: WhisperMode) {
        self.mode = mode;
    }

    /// 세션 시작 — 이미 응축된 insight 중 아직 안 알린 것을 whisper 로 만든다.
    ///
    /// 반환된 텍스트는 호출측이 세션 첫 메시지로 주입하거나 `SseEvent::Status` 로 실어 보낸다.
    /// 빈 문자열이면 주입하지 않는다(수다 금지).
    pub fn start_session(&mut self) -> String {
        let items: Vec<(String, String, String, String)> = self
            .index
            .condensations
            .iter()
            .filter(|c| !self.spoken.contains(&c.insight_id))
            .take(3)
            .map(|c| {
                (
                    "condensed_insight".to_string(),
                    c.insight_id.clone(),
                    format!("{}개 기억을 응축", c.cluster_size),
                    c.implication.clone(),
                )
            })
            .collect();
        for (_, id, _, _) in &items {
            self.spoken.insert(id.clone());
        }
        let pkg = build_messages(&items);
        let mut w = WhisperSystem::new(pkg, self.mode);
        w.get_injection()
    }

    /// 턴 종료 — 사용자 발화 + 에이전트 응답을 한 건의 에피소딕 기억으로 기록한다.
    ///
    /// `tool_summary` 는 `tool_done` 이벤트를 축약한 것(선택). 툴 출력 원문은 저장하지 않는다.
    pub fn record_turn(&mut self, user_text: &str, assistant_text: &str, tool_summary: &str) -> String {
        let summary = compose_summary(user_text, assistant_text, tool_summary);
        if summary.trim().chars().count() < 20 {
            return String::new();
        }
        let mut mem: EpisodicMemory = encode_simple(
            &truncate(user_text, 120),
            &truncate(&summary, 500),
            None,
            &truncate(assistant_text, 300),
            &self.project,
            None,
        );
        mem.importance.base = calc_base_initial();

        let id = mem.memory_id.clone();
        let entry = MemoryIndexEntry {
            memory_id: id.clone(),
            memory_type: MemoryType::Episodic,
            title: truncate(&summary, 80),
            tags: mem.tags.clone(),
            importance_total: mem.importance.total(),
            timestamp: Some(mem.timestamp.clone()),
            archived: false,
        };

        // 연상은 새 기억을 넣기 전 인덱스 기준으로 계산(자기 자신 제외 규칙 보존).
        let rels = Associator::new(&self.index).associate(
            &id,
            &summary,
            Some(&mem.tags),
            &self.project,
        );

        self.index.entries.push(entry);
        self.index.relations.extend(rels.clone());
        self.new_relations.extend(rels);
        self.new_ids.push(id.clone());
        self.pending.push(mem.summary.clone());
        id
    }

    /// 세션 종료 — 파이프라인 실행.
    ///
    /// 1) 연상(이미 턴마다) 2) 응축 3) 감쇠/아카이브 4) 패턴 추출 5) 다음 whisper 준비.
    pub fn end_session(&mut self) -> SessionReport {
        let mut report = SessionReport::default();
        report.recorded = self.new_ids.len();
        report.associated = self.new_relations.len();

        // Stage 3: 응축 — 같은 태그 3건 이상. 요약은 인덱스 제목으로 대체(파일 I/O 없음).
        let summaries: std::collections::BTreeMap<String, String> = self
            .index
            .entries
            .iter()
            .map(|e| (e.memory_id.clone(), e.title.clone()))
            .collect();
        let insights = condense(&self.index, 3, |id| summaries.get(id).cloned());
        report.condensed = insights.len();
        for ins in insights {
            // 이미 같은 원본 집합을 응축한 적이 있으면 중복 저장하지 않는다.
            let exists = self
                .index
                .condensations
                .iter()
                .any(|c| same_set(&c.source_ids, &ins.source_ids));
            if !exists {
                self.index.condensations.push(ins);
            }
        }

        // Stage 4: 감쇠 + 참조 가산 (base 는 importance_total 로 근사 — 파일 재로드 없음).
        let entry_base: std::collections::BTreeMap<String, f64> = self
            .index
            .entries
            .iter()
            .map(|e| (e.memory_id.clone(), e.importance_total))
            .collect();
        let (updates, stats) = consolidate_scores(
            &self.index.entries,
            &self.new_ids,
            &self.index.relations,
            |id| entry_base.get(id).copied(),
            |_| false, // 핀 목록은 이후 파일 계층에서 로드
        );
        report.consolidation = stats.clone();
        for (id, base, _) in updates {
            if let Some(e) = self.index.entries.iter_mut().find(|e| e.memory_id == id) {
                e.importance_total = base;
                if base < crate::importance::ARCHIVE_THRESHOLD {
                    e.archived = true;
                }
            }
        }

        // 패턴 추출 → 프로그램 기억.
        let pairs: Vec<(String, String)> = self
            .index
            .entries
            .iter()
            .filter(|e| !e.archived)
            .map(|e| (e.memory_id.clone(), e.title.clone()))
            .collect();
        let patterns: Vec<ProceduralMemory> = extract_patterns(&pairs, &builtin_patterns());
        report.patterns = patterns.len();
        for p in patterns {
            if !self.index.entries.iter().any(|e| e.memory_id == p.memory_id) {
                self.index.entries.push(MemoryIndexEntry {
                    memory_id: p.memory_id.clone(),
                    memory_type: MemoryType::Procedural,
                    title: p.pattern_name.clone(),
                    tags: p.tags.clone(),
                    importance_total: p.importance.total(),
                    timestamp: None,
                    archived: false,
                });
            }
        }

        // Stage 5: 다음 세션 whisper 미리 만들기.
        report.whisper = self.start_session();

        // 세션 단위 상태 초기화(인덱스·spoken 은 유지).
        self.pending.clear();
        self.new_ids.clear();
        self.new_relations.clear();
        report
    }

    /// `~/.claude/memory/memory_index.json` 과 동일 포맷의 JSON.
    pub fn index_to_json(&self) -> serde_json::Value {
        serde_json::to_value(&self.index).unwrap_or(serde_json::Value::Null)
    }
}

/// 기억 1건의 초기 중요도(원본 `ImportanceScore(base=calc_base_initial())`).
pub fn initial_importance() -> ImportanceScore {
    ImportanceScore {
        base: calc_base_initial(),
        ..Default::default()
    }
}

fn compose_summary(user_text: &str, assistant_text: &str, tool_summary: &str) -> String {
    let mut parts = vec![format!("사용자: {}", truncate(user_text, 400))];
    if !assistant_text.trim().is_empty() {
        parts.push(format!("응답: {}", truncate(assistant_text, 400)));
    }
    if !tool_summary.trim().is_empty() {
        parts.push(format!("툴: {}", truncate(tool_summary, 200)));
    }
    parts.join("\n")
}

fn truncate(s: &str, n: usize) -> String {
    let t = s.trim();
    let chars: Vec<char> = t.chars().collect();
    if chars.len() <= n {
        t.to_string()
    } else {
        format!("{}…", chars[..n].iter().collect::<String>())
    }
}

fn same_set(a: &[String], b: &[String]) -> bool {
    let sa: std::collections::BTreeSet<&String> = a.iter().collect();
    let sb: std::collections::BTreeSet<&String> = b.iter().collect();
    sa == sb
}
