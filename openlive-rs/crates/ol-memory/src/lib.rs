// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.
//! ol-memory — 생체모방 세션 기억 (episodic / semantic / procedural).
//!
//! 출처: [`Square-Q/subconscious-skill`](https://github.com/Square-Q/subconscious-skill) 의
//! Python 구현(`.subconscious/`)을 Rust 로 이식한 것. **토큰 0** 원칙을 유지한다 —
//! 연상/응축/망각/whisper 선택은 전부 로컬 계산이고 LLM을 부르지 않는다.
//!
//! ## 설계 경계
//! - 이 크레이트는 **순수 로직**만 담는다. 파일 I/O·시점(hook)은 호출측(ol-acp/ol-live/ol-server)이 맡는다.
//! - JSON 포맷은 Python 원본과 **1:1** 이라 기존 `~/.claude/memory/` 를 그대로 읽을 수 있다.
//!
//! ## OpenLive 배선 지점 (권장)
//! - `ol-acp::AcpClient::handshake()` 직후 → `WhisperSystem::get_injection()` 을 세션에 주입
//! - 턴 종료(`done`) 시 → `EpisodicMemory` 생성 + `Associator::associate()` 로 관계 수집
//! - 유휴/서버 태스크 → `condense()` + `consolidate_scores()` + `extract_patterns()`

pub mod associator;
pub mod consolidator;
pub mod encoder;
pub mod hooks;
pub mod ids;
pub mod importance;
pub mod patterns;
pub mod schema;
pub mod whisper;

pub use importance::*;
pub use patterns::{builtin_patterns, match_patterns, PatternCategory, PatternTemplate};
pub use schema::{
    CondensedInsight, EpisodicMemory, ImportanceScore, MemoryIndex, MemoryIndexEntry,
    MemoryRelation, MemoryType, ProceduralMemory, RelationType, SemanticMemory, WhisperMessage,
    WhisperMode, WhisperPackage,
};
pub use associator::{Associator, MatchResult};
pub use consolidator::{
    condense, consolidate_scores, extract_patterns, CondenseResult, ConsolidateStats,
};
pub use whisper::WhisperSystem;
pub use encoder::{encode_session, encode_simple};
pub use hooks::{initial_importance, MemoryHooks, SessionReport};

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, tags: &[&str], title: &str, importance: f64) -> MemoryIndexEntry {
        MemoryIndexEntry {
            memory_id: id.to_string(),
            memory_type: MemoryType::Episodic,
            title: title.to_string(),
            tags: tags.iter().map(|s| s.to_string()).collect(),
            importance_total: importance,
            timestamp: None,
            archived: false,
        }
    }

    // ── importance ─────────────────────────────
    #[test]
    fn total_caps_at_one() {
        let s = ImportanceScore {
            base: 0.9,
            frequency: 0.3,
            user_confirmed: 0.2,
            relevance: 0.3,
            ..Default::default()
        };
        assert_eq!(s.total(), 1.0);
    }

    #[test]
    fn pinned_does_not_decay() {
        let mut s = ImportanceScore { pinned: true, ..Default::default() };
        s.decay();
        assert_eq!(s.base, 0.5);
    }

    #[test]
    fn unpinned_decays_by_rate() {
        let mut s = ImportanceScore::default();
        s.decay();
        assert!((s.base - 0.45).abs() < 1e-9);
    }

    #[test]
    fn frequency_bonus_capped() {
        assert_eq!(calc_frequency_bonus(100), 0.3);
        assert!((calc_frequency_bonus(2) - 0.10).abs() < 1e-9);
    }

    #[test]
    fn relevance_bonus_capped_at_half() {
        let b = calc_relevance_bonus(5, true, Some(1));
        assert!(b <= 0.5 && b > 0.3);
    }

    #[test]
    fn archive_threshold_boundary() {
        assert!(should_archive(0.09));
        assert!(!should_archive(0.1));
    }

    // ── schemas ────────────────────────────────
    #[test]
    fn id_prefixes_match_python() {
        let e = EpisodicMemory::default();
        let s = SemanticMemory::default();
        let p = ProceduralMemory::default();
        assert!(e.memory_id.starts_with("ep-") && e.memory_id.len() == 15);
        assert!(s.memory_id.starts_with("se-") && s.memory_id.len() == 15);
        assert!(p.memory_id.starts_with("pr-") && p.memory_id.len() == 15);
        assert_eq!(p.frequency, 1);
        assert!((p.confidence - 0.3).abs() < 1e-9);
    }

    #[test]
    fn package_limits_to_max_messages() {
        let mut pkg = WhisperPackage::default();
        for i in 0..5 {
            let ok = pkg.add(WhisperMessage {
                source_memory_id: format!("ep-{}", i),
                ..Default::default()
            });
            assert_eq!(ok, i < 3);
        }
        assert_eq!(pkg.messages.len(), 3);
    }

    #[test]
    fn json_roundtrip_keeps_python_field_names() {
        let e = EpisodicMemory {
            summary: "PostgreSQL 로 이전".into(),
            tags: vec!["db".into(), "arch".into()],
            ..Default::default()
        };
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["memory_type"], "episodic");
        assert!(v.get("memory_id").is_some());
        assert!(v["importance"].get("user_confirmed").is_some());
        let back: EpisodicMemory = serde_json::from_value(v).unwrap();
        assert_eq!(back.summary, e.summary);
    }

    #[test]
    fn partial_json_uses_defaults() {
        // Python 스키마에서 일부 필드만 있는 JSON 도 받아들여야 한다.
        let m: EpisodicMemory = serde_json::from_str(r#"{"summary":"x"}"#).unwrap();
        assert_eq!(m.summary, "x");
        assert_eq!(m.importance.base, 0.5);
        assert!(m.memory_id.starts_with("ep-"));
    }

    // ── associator ─────────────────────────────
    #[test]
    fn exact_tag_match_is_strongest() {
        let index = MemoryIndex {
            entries: vec![
                entry("ep-a", &["db", "arch"], "pgbouncer 설정", 0.5),
                entry("ep-b", &["db", "test"], "db 테스트", 0.5),
            ],
            ..Default::default()
        };
        let a = Associator::new(&index);
        let rels = a.associate("ep-new", "", Some(&["db".into(), "arch".into()]), "");
        let exact = rels.iter().find(|r| r.target_id == "ep-a").unwrap();
        let partial = rels.iter().find(|r| r.target_id == "ep-b").unwrap();
        assert!(exact.strength > partial.strength);
        assert_eq!(exact.strength, 0.8);
    }

    #[test]
    fn self_and_archived_are_skipped() {
        let mut archived = entry("ep-old", &["db"], "old", 0.2);
        archived.archived = true;
        let index = MemoryIndex {
            entries: vec![entry("ep-self", &["db"], "self", 0.5), archived],
            ..Default::default()
        };
        let rels = Associator::new(&index).associate("ep-self", "", Some(&["db".into()]), "");
        assert!(rels.is_empty());
    }

    // ── consolidator ───────────────────────────
    #[test]
    fn condense_needs_min_cluster() {
        let index = MemoryIndex {
            entries: vec![
                entry("ep-1", &["db"], "pgbouncer mode", 0.5),
                entry("ep-2", &["db"], "pgbouncer pool", 0.5),
            ],
            ..Default::default()
        };
        let of = |_id: &str| Some("pgbouncer memory".to_string());
        assert!(condense(&index, 3, of).is_empty());
    }

    #[test]
    fn condense_clusters_by_shared_tag() {
        let index = MemoryIndex {
            entries: vec![
                entry("ep-1", &["db"], "pgbouncer mode", 0.5),
                entry("ep-2", &["db"], "pgbouncer pool", 0.5),
                entry("ep-3", &["db"], "pgbouncer timeout", 0.5),
                entry("ep-4", &["ui"], "레이아웃", 0.5),
            ],
            ..Default::default()
        };
        let of = |_id: &str| Some("pgbouncer memory".to_string());
        let insights = condense(&index, 3, of);
        assert_eq!(insights.len(), 1);
        assert_eq!(insights[0].cluster_size, 3);
        assert!(insights[0].implication.contains("3회"));
    }

    #[test]
    fn consolidate_decays_old_and_boosts_referenced() {
        let entries = vec![
            entry("ep-new", &[], "new", 0.5),
            entry("ep-ref", &[], "ref", 0.5),
            entry("ep-old", &[], "old", 0.5),
        ];
        let rels = vec![MemoryRelation {
            source_id: "ep-new".into(),
            target_id: "ep-ref".into(),
            ..Default::default()
        }];
        let (updates, stats) = consolidate_scores(
            &entries,
            &["ep-new".to_string()],
            &rels,
            |_| Some(0.5),
            |_| false,
        );
        let get = |id: &str| updates.iter().find(|(i, _, _)| i == id).map(|(_, b, _)| *b);
        assert!((get("ep-ref").unwrap() - 0.6).abs() < 1e-9); // 0.5 + boost 0.1
        assert!((get("ep-old").unwrap() - 0.45).abs() < 1e-9); // decay
        assert!(get("ep-new").is_none()); // 새 기억은 감쇠 제외
        assert_eq!(stats.boosted, 1);
        assert_eq!(stats.decayed, 1);
    }

    #[test]
    fn pinned_entry_survives_decay() {
        let entries = vec![entry("ep-pin", &[], "pinned", 0.5)];
        let (updates, _) =
            consolidate_scores(&entries, &[], &[], |_| Some(0.5), |_| true);
        assert!((updates[0].1 - 0.5).abs() < 1e-9);
    }

    #[test]
    fn extract_patterns_respects_min_occurrences() {
        let summaries = vec![
            ("ep-1".to_string(), "여전히 에러가 난다".to_string()),
            ("ep-2".to_string(), "또 에러다 debug".to_string()),
            ("ep-3".to_string(), "레이아웃 조정".to_string()),
        ];
        let patterns = extract_patterns(&summaries, &builtin_patterns());
        let bug = patterns
            .iter()
            .find(|p| p.pattern_name.contains("반복 디버깅"))
            .expect("bug_hunt 패턴이 2회 히트해야 한다");
        assert_eq!(bug.frequency, 2);
        assert_eq!(bug.source_episodic_ids.len(), 2);
    }

    // ── whisper ────────────────────────────────
    #[test]
    fn whisper_off_returns_empty() {
        let pkg = whisper::build_messages(&[(
            "episodic".into(),
            "ep-1".into(),
            "태그 겹침".into(),
            "확인".into(),
        )]);
        let mut w = WhisperSystem::new(pkg, WhisperMode::Off);
        assert_eq!(w.get_injection(), "");
    }

    #[test]
    fn whisper_truncates_suggestion_and_dedups() {
        let long: String = "가".repeat(200);
        let pkg = whisper::build_messages(&[(
            "episodic".into(),
            "ep-1".into(),
            "rel".into(),
            long.clone(),
        )]);
        let mut w = WhisperSystem::new(pkg, WhisperMode::Whisper);
        let first = w.get_injection();
        assert!(first.contains(&"가".repeat(80)));
        assert!(!first.contains(&"가".repeat(81)));
        // 두 번째 호출은 같은 ID 를 이미 보냈으므로 비어 있어야 한다.
        assert_eq!(w.get_injection(), "");
    }

    #[test]
    fn resolve_mode_from_env_string() {
        assert_eq!(WhisperSystem::resolve_mode(Some("FULL")), WhisperMode::Full);
        assert_eq!(WhisperSystem::resolve_mode(Some("dream")), WhisperMode::Dream);
        assert_eq!(WhisperSystem::resolve_mode(Some("off")), WhisperMode::Off);
        assert_eq!(WhisperSystem::resolve_mode(None), WhisperMode::Whisper);
    }

    // ── encoder ────────────────────────────────
    #[test]
    fn auto_tags_pick_up_korean_keywords() {
        let tags = encoder::auto_tags("에러가 나서 디버그했고 배포도 했다");
        assert!(tags.contains(&"debug".to_string()));
        assert!(tags.contains(&"deploy".to_string()));
    }

    #[test]
    fn decisions_and_outcome_are_extracted() {
        let text = "PostgreSQL 로 이전하기로 결정했다\n초기 시도는 실패\n결론: pgBouncer 도입";
        let d = encoder::extract_decisions(text);
        assert_eq!(d.len(), 1);
        assert!(d[0].contains("이전"));
        assert!(encoder::extract_outcome(text).contains("pgBouncer"));
    }

    #[test]
    fn encode_session_skips_tiny_segments() {
        let mems = encoder::encode_session("짧음\n\n이건 충분히 긴 세그먼트입니다 결정했다", "proj", None);
        assert_eq!(mems.len(), 1);
        assert!(!mems[0].tags.contains(&"proj".to_string())); // 프로젝트명은 태그가 아니라 필드
    }

    // ── hooks ──────────────────────────────────
    #[test]
    fn quiet_when_nothing_to_whisper() {
        let mut h = MemoryHooks::new("openlive", WhisperMode::Whisper);
        assert_eq!(h.start_session(), "");
    }

    #[test]
    fn off_mode_never_whispers_but_still_records() {
        let mut h = MemoryHooks::new("openlive", WhisperMode::Off);
        let id = h.record_turn(
            "PgBouncer 모드를 transaction 으로 바꾸자",
            "transaction 모드로 변경했습니다. 설정을 반영했습니다.",
            "",
        );
        assert!(!id.is_empty());
        let report = h.end_session();
        assert_eq!(report.recorded, 1);
        assert_eq!(report.whisper, "");
    }

    #[test]
    fn session_end_condenses_and_reports_next_whisper() {
        let mut h = MemoryHooks::new("openlive", WhisperMode::Whisper);
        for _ in 0..3 {
            h.record_turn(
                "데이터베이스 커넥션 에러가 또 난다 디버그 필요",
                "pgBouncer 설정에서 pool size 를 늘렸습니다.",
                "",
            );
        }
        let report = h.end_session();
        assert_eq!(report.recorded, 3);
        assert_eq!(report.associated, 3); // 2번째 턴 1건 + 3번째 턴 2건 (태그 겹침)
        assert!(report.condensed >= 1);
        assert!(report.whisper.contains("subconscious whisper"));
        // 다음 세션에서 같은 insight 를 두 번 말하지 않는다.
        assert_eq!(h.start_session(), "");
    }

    #[test]
    fn end_session_does_not_repeat_what_it_just_whispered() {
        let mut h = MemoryHooks::new("openlive", WhisperMode::Whisper);
        for _ in 0..3 {
            h.record_turn("보안 감사에서 인증 실패 에러가 반복된다", "인증서 갱신을 배포했습니다.", "");
        }
        let r1 = h.end_session();
        assert!(r1.whisper.contains("condensed_insight"));
        // end_session 이 미리 만든 whisper 를 spoken 에 넣었으므로 바로 다음 start 는 비어야 한다.
        assert_eq!(h.start_session(), "");
    }

    #[test]
    fn new_session_with_existing_index_rewhispers_insights() {
        let mut h = MemoryHooks::new("openlive", WhisperMode::Whisper);
        for _ in 0..3 {
            h.record_turn("배포 후 권한 에러가 또 발생한다", "IAM 정책을 수정해 배포했습니다.", "");
        }
        let _ = h.end_session();
        // 새 프로세스/세션은 spoken 이 비어 있으므로 기존 insight 를 다시 알려야 한다
        // (Python 원본도 whisper_package.json 을 새로 읽어 주입한다).
        let mut h2 = MemoryHooks::with_index("openlive", WhisperMode::Whisper, h.index().clone());
        assert!(h2.start_session().contains("condensed_insight"));
    }

    #[test]
    fn index_json_matches_python_field_names() {
        let mut h = MemoryHooks::new("openlive", WhisperMode::Off);
        h.record_turn("리팩터링 결정: 결제 모듈을 분리한다", "분리했고 테스트도 추가했습니다.", "");
        let v = h.index_to_json();
        let e = &v["entries"][0];
        assert_eq!(e["memory_type"], "episodic");
        assert!(e["importance_total"].is_number());
        assert!(v["version"].is_string());
    }
}
