// ⛔ OpenLive Rust 단일 거처: openlive-rs. 이 파일을 다른 저장소·폴더에 복사하지 마라.
//! 골든 카탈로그(`golden/voice_engines.json`) 해석 — 체인을 **실제로 쓸 수 있는 엔진**으로 좁힌다.
//!
//! 왜 Rust 쪽에 두나: 체인 선택 규칙은 순수 로직이라 두 언어(TS/Rust)에서 테스트할 수 있다.
//! TS 앱은 자기 `chain.ts` 를 그대로 쓰고, Rust 서버는 이 모듈로 같은 규칙을 제공한다.

use serde::{Deserialize, Serialize};

/// 엔진 종류 — 카탈로그의 `kind` 필드.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EngineKind {
    Tts,
    Asr,
    Speaker,
    Addressee,
}

/// 카탈로그 변형(variant) — 필요한 필드만.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CatalogVariant {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub legacy_id: Option<String>,
    pub size_bytes: u64,
    pub quality: String,
    pub languages: Vec<String>,
    #[serde(default)]
    pub license: Option<String>,
    /// 이 호스트에서 실제로 돌릴 수 있는가(런타임·플랫폼 판정)
    pub runnable: bool,
    /// 다운로드가 끝났는가
    pub installed: bool,
}

impl Default for CatalogVariant {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            legacy_id: None,
            size_bytes: 0,
            quality: String::new(),
            languages: Vec::new(),
            license: None,
            runnable: false,
            installed: false,
        }
    }
}

/// 카탈로그 패밀리 — `{ family, kind, name, variants[] }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CatalogFamily {
    pub family: String,
    pub kind: EngineKind,
    pub name: String,
    pub variants: Vec<CatalogVariant>,
}

impl Default for CatalogFamily {
    fn default() -> Self {
        Self { family: String::new(), kind: EngineKind::Tts, name: String::new(), variants: Vec::new() }
    }
}

impl Default for EngineKind {
    fn default() -> Self {
        EngineKind::Tts
    }
}

/// 카탈로그 전체.
pub type Catalog = Vec<CatalogFamily>;

/// 카탈로그에서 variant id 로 찾기(`legacyId` 도 인정).
pub fn find<'a>(catalog: &'a Catalog, id: &str) -> Option<(&'a CatalogFamily, &'a CatalogVariant)> {
    for f in catalog {
        for v in &f.variants {
            if v.id == id || v.legacy_id.as_deref() == Some(id) {
                return Some((f, v));
            }
        }
    }
    None
}

/// `Catalog` 에 `find` 를 쓰기 좋게 붙인 확장 트레이트 — `catalog.find(id)`.
pub trait CatalogExt {
    fn find(&self, id: &str) -> Option<(&CatalogFamily, &CatalogVariant)>;
    /// 다운로드 완료 + 실행 가능.
    fn is_ready(&self, id: &str) -> bool;
}

impl CatalogExt for Catalog {
    fn find(&self, id: &str) -> Option<(&CatalogFamily, &CatalogVariant)> {
        find(self, id)
    }
    fn is_ready(&self, id: &str) -> bool {
        self.find(id).map(|(_, v)| v.installed && v.runnable).unwrap_or(false)
    }
}
