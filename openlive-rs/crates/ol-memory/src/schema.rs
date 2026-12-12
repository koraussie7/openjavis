// ⛔ OpenLive Rust 단일 거처: openlive-rs. 이 파일을 다른 저장소·폴더에 복사하지 마라.
//    작업 전에 ../../../../AGENTS.md 를 읽어라.
//! 생체모방 기억 스키마 — `subconscious-skill/.subconscious/models/schemas.py` 의 Rust 이식.
//!
//! 필드 이름과 기본값은 Python 원본과 **1:1** 로 유지한다(JSON 상호운용 목적).
//! Python 측 하한 버전은 3.9 이므로 `Option<T>` 대신 기본값을 쓰는 패턴을 그대로 옮겼다.

use crate::ids::{new_id, now_iso};
use serde::{Deserialize, Serialize};

/// 세 가지 기억 유형 — `MemoryType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MemoryType {
    /// 구체적 세션/사건 — "그날 DB 커넥션 풀을 조정했다"
    #[default]
    Episodic,
    /// 개념/지식/규칙 — "pgBouncer 는 모드가 세 가지다"
    Semantic,
    /// 행동 패턴/습관 — "사용자는 또 환경변수 설정을 빠뜨린다"
    Procedural,
}

/// 기억 간 연관 관계 — `RelationType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RelationType {
    Causal,
    #[default]
    Similar,
    Contrast,
    Temporal,
    /// 응축 산물(자기 자신을 가리키는 상징 링크)
    Symbolic,
}

/// whisper 주입 모드 — `WhisperMode`. 기본은 `Whisper`(짧은 힌트만).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum WhisperMode {
    #[default]
    Whisper,
    Full,
    Dream,
    Off,
}

/// 중요도 점수 — `ImportanceScore`.
///
/// Python 원본은 `total` 을 `@property` 로 계산하지만, Rust 에서는 `total()` 메서드로 둔다
/// (직렬화 시 필드가 하나 늘어나지 않게 하려는 의도).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImportanceScore {
    /// 기초 점수. 생성 시 설정되고 감쇠로 줄어든다.
    pub base: f64,
    /// 빈도 가산 [0, 0.3]
    pub frequency: f64,
    /// 사용자 명시 확인 가산 [0, 0.2]
    pub user_confirmed: f64,
    /// 현재 프로젝트 관련성 가산 [0, 0.3]
    pub relevance: f64,
    /// 고정(pin) — true 면 감쇠가 멈춘다.
    pub pinned: bool,
    /// 참조되지 않을 때 1회 감쇠량
    pub decay_rate: f64,
    /// 마지막으로 참조된 시각 (RFC3339), 없으면 None
    pub last_referenced: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl Default for ImportanceScore {
    fn default() -> Self {
        let now = now_iso();
        Self {
            base: 0.5,
            frequency: 0.0,
            user_confirmed: 0.0,
            relevance: 0.0,
            pinned: false,
            decay_rate: 0.05,
            last_referenced: None,
            created_at: now.clone(),
            updated_at: now,
        }
    }
}

impl ImportanceScore {
    /// 실시간 총점 = base + frequency + user_confirmed + relevance (상한 1.0).
    pub fn total(&self) -> f64 {
        (self.base + self.frequency + self.user_confirmed + self.relevance).min(1.0)
    }

    /// 한 번 감쇠. `pinned` 이면 무효.
    pub fn decay(&mut self) {
        if self.pinned {
            return;
        }
        self.base = (self.base - self.decay_rate).max(0.0);
    }
}

/// 구체적 사건 — `EpisodicMemory`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EpisodicMemory {
    pub memory_id: String,
    pub memory_type: MemoryType,
    pub timestamp: String,
    pub project: String,
    /// 한 줄 배경 요약
    pub context: String,
    /// 상세 설명
    pub summary: String,
    pub key_decisions: Vec<String>,
    pub outcome: String,
    pub tags: Vec<String>,
    pub related_episodic_ids: Vec<String>,
    pub related_semantic_ids: Vec<String>,
    pub related_procedural_ids: Vec<String>,
    pub importance: ImportanceScore,
}

impl Default for EpisodicMemory {
    fn default() -> Self {
        Self {
            memory_id: new_id("ep", 12),
            memory_type: MemoryType::Episodic,
            timestamp: now_iso(),
            project: String::new(),
            context: String::new(),
            summary: String::new(),
            key_decisions: Vec::new(),
            outcome: String::new(),
            tags: Vec::new(),
            related_episodic_ids: Vec::new(),
            related_semantic_ids: Vec::new(),
            related_procedural_ids: Vec::new(),
            importance: ImportanceScore::default(),
        }
    }
}

/// 개념/지식 — `SemanticMemory`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SemanticMemory {
    pub memory_id: String,
    pub memory_type: MemoryType,
    pub concept: String,
    pub domain: String,
    pub definition: String,
    pub examples: Vec<String>,
    pub tags: Vec<String>,
    pub related_semantic_ids: Vec<String>,
    /// 유래한 에피소딕/기타 기억 ID
    pub source_episodic_ids: Vec<String>,
    pub importance: ImportanceScore,
}

impl Default for SemanticMemory {
    fn default() -> Self {
        Self {
            memory_id: new_id("se", 12),
            memory_type: MemoryType::Semantic,
            concept: String::new(),
            domain: String::new(),
            definition: String::new(),
            examples: Vec::new(),
            tags: Vec::new(),
            related_semantic_ids: Vec::new(),
            source_episodic_ids: Vec::new(),
            importance: ImportanceScore::default(),
        }
    }
}

/// 행동 패턴 — `ProceduralMemory`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProceduralMemory {
    pub memory_id: String,
    pub memory_type: MemoryType,
    pub pattern_name: String,
    pub trigger_conditions: Vec<String>,
    pub action_flow: Vec<String>,
    /// 관측된 발생 횟수
    pub frequency: i64,
    /// 패턴 신뢰도 [0,1]
    pub confidence: f64,
    pub tags: Vec<String>,
    pub source_episodic_ids: Vec<String>,
    pub importance: ImportanceScore,
}

impl Default for ProceduralMemory {
    fn default() -> Self {
        Self {
            memory_id: new_id("pr", 12),
            memory_type: MemoryType::Procedural,
            pattern_name: String::new(),
            trigger_conditions: Vec::new(),
            action_flow: Vec::new(),
            frequency: 1,
            confidence: 0.3,
            tags: Vec::new(),
            source_episodic_ids: Vec::new(),
            importance: ImportanceScore::default(),
        }
    }
}

/// 기억 간 관계 — `MemoryRelation`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MemoryRelation {
    pub relation_id: String,
    pub source_id: String,
    pub target_id: String,
    pub relation_type: RelationType,
    pub strength: f64,
    pub description: String,
    pub created_at: String,
}

impl Default for MemoryRelation {
    fn default() -> Self {
        Self {
            relation_id: new_id("rl", 8),
            source_id: String::new(),
            target_id: String::new(),
            relation_type: RelationType::Similar,
            strength: 0.5,
            description: String::new(),
            created_at: now_iso(),
        }
    }
}

/// 응축 산물 — `CondensedInsight`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CondensedInsight {
    pub insight_id: String,
    pub source_ids: Vec<String>,
    pub cluster_size: usize,
    pub abstraction: String,
    pub implication: String,
    pub created_at: String,
}

impl Default for CondensedInsight {
    fn default() -> Self {
        Self {
            insight_id: new_id("ci", 8),
            source_ids: Vec::new(),
            cluster_size: 0,
            abstraction: String::new(),
            implication: String::new(),
            created_at: now_iso(),
        }
    }
}

/// whisper 메시지 1건 — `WhisperMessage`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct WhisperMessage {
    pub source_memory_type: String,
    pub source_memory_id: String,
    pub relation_description: String,
    pub suggestion: String,
}

impl WhisperMessage {
    pub fn format(&self) -> String {
        format!(
            "⚡ [subconscious whisper]\n원：{}#{}\n인：{}\n제：{}",
            self.source_memory_type,
            self.source_memory_id,
            self.relation_description,
            self.suggestion
        )
    }
}

/// 사전 주입 패키지 — `WhisperPackage`. 기본 최대 3건.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WhisperPackage {
    pub messages: Vec<WhisperMessage>,
    pub generated_at: String,
    pub max_messages: usize,
}

impl Default for WhisperPackage {
    fn default() -> Self {
        Self {
            messages: Vec::new(),
            generated_at: now_iso(),
            max_messages: 3,
        }
    }
}

impl WhisperPackage {
    /// 추가. 이미 가득 찼으면 false.
    pub fn add(&mut self, msg: WhisperMessage) -> bool {
        if self.messages.len() >= self.max_messages {
            return false;
        }
        self.messages.push(msg);
        true
    }

    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    pub fn format_all(&self) -> String {
        if self.is_empty() {
            return String::new();
        }
        let body: Vec<String> = self.messages.iter().map(|m| m.format()).collect();
        format!("── subconscious whisper ──\n{}", body.join("\n\n"))
    }
}

/// 인덱스 항목 — `MemoryIndexEntry`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MemoryIndexEntry {
    pub memory_id: String,
    pub memory_type: MemoryType,
    pub title: String,
    pub tags: Vec<String>,
    /// `ImportanceScore::total()` 의 스냅샷
    pub importance_total: f64,
    pub timestamp: Option<String>,
    pub archived: bool,
}

impl Default for MemoryIndexEntry {
    fn default() -> Self {
        Self {
            memory_id: String::new(),
            memory_type: MemoryType::Episodic,
            title: String::new(),
            tags: Vec::new(),
            importance_total: 0.0,
            timestamp: None,
            archived: false,
        }
    }
}

/// 최상위 인덱스 — `MemoryIndex`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MemoryIndex {
    pub entries: Vec<MemoryIndexEntry>,
    pub relations: Vec<MemoryRelation>,
    pub condensations: Vec<CondensedInsight>,
    pub version: String,
    pub updated_at: String,
}

impl Default for MemoryIndex {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            relations: Vec::new(),
            condensations: Vec::new(),
            version: "1.0".to_string(),
            updated_at: now_iso(),
        }
    }
}
