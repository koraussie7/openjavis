// ⛔ DO NOT COPY THIS FILE ELSEWHERE.
// OpenLive Rust has a single home: openlive-rs. Frozen copies exist under
// ~/openjavis_rust/native, ~/CodeGPT/openjavis-rust/native, ~/CodeGPT/openlive/native,
// ~/openjavis/native — never edit those. Read ../AGENTS.md before changing anything.

//! ol-cap::skills — 스킬 등록소.
//!
//! 재사용 가능한 기능 블록(예: "배포하기", "디버그하기", "리팩터링하기")을
//! 정의하고 등록·조회한다.

use serde::{Deserialize, Serialize};

/// 스킬 등록 항목.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skill {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub required_capabilities: Vec<String>,
    #[serde(default)]
    pub enabled: bool,
}

/// 스킬 등록소.
#[derive(Debug, Clone, Default)]
pub struct SkillRegistry {
    skills: Vec<Skill>,
}

impl SkillRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, skill: Skill) {
        if !self.skills.iter().any(|s| s.id == skill.id) {
            self.skills.push(skill);
        }
    }

    pub fn find(&self, id: &str) -> Option<&Skill> {
        self.skills.iter().find(|s| s.id == id)
    }

    pub fn all(&self) -> &[Skill] {
        &self.skills
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_and_find() {
        let mut reg = SkillRegistry::new();
        reg.register(Skill { id: "deploy".into(), name: "배포".into(), description: "서버에 배포한다".into(), required_capabilities: vec!["computer".into()], enabled: true });
        assert!(reg.find("deploy").is_some());
        assert!(reg.find("nonexistent").is_none());
    }

    #[test]
    fn duplicate_id_not_registered() {
        let mut reg = SkillRegistry::new();
        reg.register(Skill { id: "x".into(), name: "A".into(), description: "".into(), required_capabilities: vec![], enabled: true });
        reg.register(Skill { id: "x".into(), name: "B".into(), description: "".into(), required_capabilities: vec![], enabled: true });
        assert_eq!(reg.all().len(), 1);
    }
}
