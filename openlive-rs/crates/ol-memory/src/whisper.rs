// ⛔ OpenLive Rust 단일 거처: openlive-rs. 이 파일을 다른 저장소·폴더에 복사하지 마라.
//! whisper 시스템 — `subconscious-skill/.subconscious/core/whisper.py` 의 이식.
//!
//! 원칙: **수다는 잠재의식의 적. 침묵이 소음보다 낫다.**

use crate::schema::{WhisperMessage, WhisperMode, WhisperPackage};

/// 단일 whisper 최대 길이
pub const MAX_WHISPER_LENGTH: usize = 80;
/// whisper 모드 최대 건수
pub const MAX_WHISPER_COUNT: usize = 3;
/// full 모드 최대 길이
pub const MAX_FULL_LENGTH: usize = 2000;

/// whisper 출력 제어기 — `WhisperSystem`.
pub struct WhisperSystem {
    pkg: WhisperPackage,
    mode: WhisperMode,
    /// 이미 보낸 기억 ID(중복 방지)
    history: std::collections::BTreeSet<String>,
}

impl WhisperSystem {
    pub fn new(pkg: WhisperPackage, mode: WhisperMode) -> Self {
        Self {
            pkg,
            mode,
            history: Default::default(),
        }
    }

    pub fn mode(&self) -> WhisperMode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: WhisperMode) {
        self.mode = mode;
    }

    /// 환경변수 문자열을 모드로 해석. 알 수 없으면 `Whisper`.
    pub fn resolve_mode(raw: Option<&str>) -> WhisperMode {
        let normalized = raw.map(|s| s.trim().to_lowercase());
        match normalized.as_deref() {
            Some("full") => WhisperMode::Full,
            Some("dream") => WhisperMode::Dream,
            Some("off") => WhisperMode::Off,
            _ => WhisperMode::Whisper,
        }
    }

    /// 현재 주입할 텍스트. 빈 문자열이면 주입하지 않는다.
    pub fn get_injection(&mut self) -> String {
        if self.mode == WhisperMode::Off || self.pkg.is_empty() {
            return String::new();
        }
        match self.mode {
            WhisperMode::Whisper => self.format_whisper(),
            WhisperMode::Full => self.format_full(),
            WhisperMode::Dream => self.format_dream(),
            WhisperMode::Off => String::new(),
        }
    }

    fn format_whisper(&mut self) -> String {
        let mut out: Vec<String> = Vec::new();
        for msg in self.pkg.messages.iter().take(MAX_WHISPER_COUNT) {
            if self.history.contains(&msg.source_memory_id) {
                continue;
            }
            let suggestion: String = msg.suggestion.chars().take(MAX_WHISPER_LENGTH).collect();
            let mut m = msg.clone();
            m.suggestion = suggestion;
            self.history.insert(msg.source_memory_id.clone());
            out.push(m.format());
        }
        if out.is_empty() {
            String::new()
        } else {
            format!("── subconscious whisper ──\n{}", out.join("\n\n"))
        }
    }

    fn format_full(&mut self) -> String {
        let mut out: Vec<String> = Vec::new();
        let mut total = 0usize;
        for msg in &self.pkg.messages {
            let block = msg.format();
            if total + block.chars().count() > MAX_FULL_LENGTH {
                break;
            }
            total += block.chars().count();
            out.push(block);
            self.history.insert(msg.source_memory_id.clone());
        }
        out.join("\n\n")
    }

    /// 유휴기: 가장 오래된(또는 무작위) 1건만.
    fn format_dream(&mut self) -> String {
        if let Some(msg) = self.pkg.messages.first() {
            self.history.insert(msg.source_memory_id.clone());
            msg.format()
        } else {
            String::new()
        }
    }
}

/// 편의: 패키지에서 최고 중요도 3건을 whisper 메시지로 만든다.
///
/// 호출측이 응축/연상 결과를 이 함수로 whisper 화 한다. 원본의 Stage 5(pre-inject) 를
/// Rust 에서 쓸 수 있게 최소한만 옮긴 것 — 정책 세부는 이후 배선에서 조정한다.
pub fn build_messages(items: &[(String, String, String, String)]) -> WhisperPackage {
    let mut pkg = WhisperPackage::default();
    for (ty, id, relation, suggestion) in items {
        if !pkg.add(WhisperMessage {
            source_memory_type: ty.clone(),
            source_memory_id: id.clone(),
            relation_description: relation.clone(),
            suggestion: suggestion.clone(),
        }) {
            break;
        }
    }
    pkg
}
