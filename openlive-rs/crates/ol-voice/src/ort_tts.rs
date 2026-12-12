// ⛔ OpenLive Rust 단일 거처: openlive-rs. (E4 소유 — 한국어 TTS, feature = ort-tts)
//!
//! **한국어 piper-plus 모델**(`melo_web/piper-plus.onnx`)을 ONNX Runtime 으로 직접 돌린다.
//!
//! ## 왜 sherpa 로 안 되나
//! sherpa-rs 0.6.8 의 `VitsTts` 는 표준 VITS **3입력**(input/input_lengths/scales)을 넣는다.
//! 이 모델은 **5입력**(+ `sid`, `res[1,34]`)이고 출력도 `durations` 가 추가로 있다.
//! sherpa 는 `sid` 를 `create()` 인자로 받지만 feed 텐서에 넣지 않아 C++ 레벨 abort 가 난다.
//! (→ `issues/spike-korean-tts.md`)
//!
//! ## 왜 ort 이고, 왜 load-dynamic 인가
//! - ort 는 임의 입력 이름/개수를 그대로 넣을 수 있어 이 모델에 맞다
//! - sherpa 가 이미 onnxruntime **1.17.1** 을 링크한다. ort 가 자기 버전을 또 올리면
//!   한 프로세스에 런타임이 둘이 되어 충돌한다. `load-dynamic` + `api-17` 로
//!   **같은 dylib 을 공유**한다.
//!
//! ## 전처리 (원본 `piper_ko_server.mjs` 이식)
//! espeak 음소화를 쓰지 않는다. **NFD 정규화**로 한글 음절을 자모로 분해한 뒤
//! `phoneme_id_map` 으로 id 화한다. 맵 키가 자모(U+1100 대)이기 때문이다.
//! 예: `안` → `ᄋ ᅡ ᆫ` → [15, 23, 47]

use std::collections::HashMap;

use serde::Deserialize;

/// 모델 설정(`piper-plus.onnx.json`).
#[derive(Debug, Clone, Deserialize)]
pub struct PiperConfig {
    pub audio: PiperAudio,
    pub phoneme_id_map: HashMap<String, Vec<i64>>,
    #[serde(default)]
    pub inference: Option<PiperInference>,
    #[serde(default)]
    pub espeak: Option<PiperEspeak>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PiperAudio {
    pub sample_rate: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PiperInference {
    #[serde(default = "default_noise_scale")]
    pub noise_scale: f32,
    #[serde(default = "default_length_scale")]
    pub length_scale: f32,
    #[serde(default = "default_noise_w")]
    pub noise_w: f32,
}

fn default_noise_scale() -> f32 {
    0.667
}
fn default_length_scale() -> f32 {
    1.0
}
fn default_noise_w() -> f32 {
    0.8
}

#[derive(Debug, Clone, Deserialize)]
pub struct PiperEspeak {
    #[serde(default)]
    pub voice: Option<String>,
}

impl PiperConfig {
    pub fn from_json(s: &str) -> Result<Self, String> {
        serde_json::from_str(s).map_err(|e| format!("config 파싱 실패: {e}"))
    }

    pub fn from_file(path: &std::path::Path) -> Result<Self, String> {
        let s = std::fs::read_to_string(path)
            .map_err(|e| format!("config 읽기 실패({}): {e}", path.display()))?;
        Self::from_json(&s)
    }
}

/// 한글 텍스트를 음소 id 열로 바꾼다. **원본 `toIds` 와 동일 규칙**:
/// BOS(`^`) + 문자별 id + EOS(`$`).
///
/// * NFD 로 분해된 자모를 맵에서 찾는다(한글 음절 → 자모).
/// * 맵에 없는 문자는 버리고, 공백만 `' '` id 로 남긴다.
pub fn text_to_ids(cfg: &PiperConfig, text: &str) -> Vec<i64> {
    let map = &cfg.phoneme_id_map;
    let id_of = |s: &str| map.get(s).and_then(|v| v.first().copied());

    let mut ids = Vec::new();
    if let Some(bos) = id_of("^") {
        ids.push(bos);
    }
    // NFD 분해 — 한글 음절을 자모로.
    for ch in nfd_chars(text) {
        let s = ch.to_string();
        if let Some(id) = id_of(&s) {
            ids.push(id);
        } else if ch.is_whitespace() {
            if let Some(id) = id_of(" ") {
                ids.push(id);
            }
        }
    }
    if let Some(eos) = id_of("$") {
        ids.push(eos);
    }
    ids
}

/// 유니코드 NFD 분해 — `unicode-normalization` 없이 처리한다.
///
/// 한글 음절(U+AC00..U+D7A3)만 직접 분해하면 이 모델에 충분하다(원본도 NFD 후
/// 맵에 있는 자모만 남긴다). 그 외 문자는 그대로 둔다(라틴 문자는 NFD 영향 없음).
fn nfd_chars(text: &str) -> Vec<char> {
    const S_BASE: u32 = 0xAC00;
    const L_BASE: u32 = 0x1100;
    const V_BASE: u32 = 0x1161;
    const T_BASE: u32 = 0x11A7;
    const V_COUNT: u32 = 21;
    const T_COUNT: u32 = 28;
    const N_COUNT: u32 = V_COUNT * T_COUNT; // 588

    let mut out = Vec::with_capacity(text.len());
    for ch in text.chars() {
        let c = ch as u32;
        if (0xAC00..=0xD7A3).contains(&c) {
            let s = c - S_BASE;
            let l = L_BASE + s / N_COUNT;
            let v = V_BASE + (s % N_COUNT) / T_COUNT;
            let t = s % T_COUNT;
            out.push(char::from_u32(l).unwrap());
            out.push(char::from_u32(v).unwrap());
            if t != 0 {
                out.push(char::from_u32(T_BASE + t).unwrap());
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// 합성 결과.
#[derive(Debug, Clone, PartialEq)]
pub struct PiperAudioOut {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
}

/// ort 기반 piper-plus TTS 세션.
///
/// `Environment` 를 **같이 들고 있어야** 한다(rc.10 API — Session 은 Environment 를 빌려온다).
pub struct OrtTts {
    env: ort::environment::Environment,
    session: ort::session::Session,
    cfg: PiperConfig,
}

impl OrtTts {
    /// 모델과 설정 파일로 세션을 만든다.
    pub fn load(model: &std::path::Path, config: &std::path::Path) -> Result<Self, String> {
        let cfg = PiperConfig::from_file(config)?;
        // load-dynamic: ORT_DYLIB_PATH 또는 시스템 dylib 을 쓴다(sherpa 와 동일 1.17.1).
        // load-dynamic: 시스템 libonnxruntime(1.17.1)을 쓴다. sherpa 와 같은 dylib 이라
        // 한 프로세스에 런타임이 둘 생기지 않는다.
        // ── ORT 로딩 ──────────────────────────────────────────────────────
        // sherpa 는 onnxruntime 1.17.1 을 링크한다. ort 가 자기 버전을 또 올리면
        // 한 프로세스에 런타임이 둘이 되어 크래시한다(특히 macOS 의 symbol 충돌).
        //
        // 그래서 **sherpa 가 쓰는 dylib 을 그대로** 쓴다:
        //   1) ORT_DYLIB_PATH 가 있으면 그것
        //   2) 없으면 실행 파일 옆의 libonnxruntime*.dylib (빌드 산출물에 sherpa 가 복사해 둔다)
        let env = match std::env::var("ORT_DYLIB_PATH") {
            Ok(p) => ort::init_from(&p)
                .map_err(|e| format!("engine_load_failed: ORT 로드 실패({p}): {e}"))?
                .with_name("ol-voice")
                .build()
                .map_err(|e| format!("engine_load_failed: ORT 환경 생성 실패: {e}"))?,
            Err(_) => {
                if let Some(lib) = find_ort_dylib() {
                    ort::init_from(&lib)
                        .map_err(|e| {
                            format!("engine_load_failed: ORT 로드 실패({}): {e}", lib.display())
                        })?
                        .with_name("ol-voice")
                        .build()
                        .map_err(|e| format!("engine_load_failed: ORT 환경 생성 실패: {e}"))?
                } else {
                    // 마지막 시도 — 프로세스에 이미 로드된 심볼을 쓴다(load-dynamic).
                    ort::init()
                        .with_name("ol-voice")
                        .build()
                        .map_err(|e| {
                            format!(
                                "engine_load_failed: ORT 를 찾을 수 없다 — \
                                 ORT_DYLIB_PATH 로 libonnxruntime 경로를 지정하라: {e}"
                            )
                        })?
                }
            }
        };
        let session = ort::session::Session::builder(&env)
            .map_err(|e| format!("engine_load_failed: 세션 빌더 실패: {e}"))?
            .commit_from_file(model)
            .map_err(|e| {
                format!(
                    "engine_load_failed: 모델 로드 실패({}): {e}",
                    model.display()
                )
            })?;
        Ok(Self { env, session, cfg })
    }

    /// 환경변수 `PIPER_KO_MODEL`(+ `PIPER_KO_CONFIG`)로 로드. 없으면 `None`.
    ///
    /// ★ 프로세스당 ORT Environment 는 **하나만** 허용된다
    ///   (`"only one environment is allowed per process"`).
    ///   `VoiceEngine` 은 요청마다 생성되므로 매번 `Session::builder` 를 부르면
    ///   두 번째 요청부터 초기화가 실패한다(실측). 그래서 **전역에 한 번만** 만든다.
    pub fn from_env() -> Result<Option<std::sync::Arc<std::sync::Mutex<Self>>>, String> {
        use std::sync::{Arc, Mutex, OnceLock};
        static CACHE: OnceLock<Result<Option<Arc<Mutex<OrtTts>>>, String>> = OnceLock::new();

        let cached = CACHE.get_or_init(|| {
            let Some(model) = std::env::var_os("PIPER_KO_MODEL") else {
                return Ok(None);
            };
            let model = std::path::PathBuf::from(model);
            let config = std::env::var_os("PIPER_KO_CONFIG")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| {
                    let mut p = model.clone().into_os_string();
                    p.push(".json");
                    std::path::PathBuf::from(p)
                });
            Self::load(&model, &config).map(|t| Some(Arc::new(Mutex::new(t))))
        });
        cached.clone()
    }

    pub fn sample_rate(&self) -> u32 {
        self.cfg.audio.sample_rate
    }

    /// 텍스트를 합성한다. `sid` 는 화자 ID(단일 화자 모델은 0).
    pub fn synthesize(&mut self, text: &str, sid: i64) -> Result<PiperAudioOut, String> {
        let ids = text_to_ids(&self.cfg, text);
        if ids.len() <= 2 {
            // BOS/EOS 만 남았다 = 유효한 음소가 없다. 빈 오디오를 성공으로 내보내지 않는다.
            return Err("no_engine: 음소를 하나도 얻지 못했다(지원하지 않는 문자?)".to_string());
        }
        let n = ids.len();
        let inf = self.cfg.inference.clone().unwrap_or(PiperInference {
            noise_scale: default_noise_scale(),
            length_scale: default_length_scale(),
            noise_w: default_noise_w(),
        });

        use ort::value::Tensor;
        // 원본과 동일한 5입력.
        let input = Tensor::from_array(([1usize, n], ids.clone()))
            .map_err(|e| format!("input 텐서 생성 실패: {e}"))?;
        let input_lengths = Tensor::from_array(([1usize], vec![n as i64]))
            .map_err(|e| format!("input_lengths 생성 실패: {e}"))?;
        let scales = Tensor::from_array((
            [3usize],
            vec![inf.noise_scale, inf.length_scale, inf.noise_w],
        ))
        .map_err(|e| format!("scales 생성 실패: {e}"))?;
        let sid_t = Tensor::from_array(([1usize], vec![sid]))
            .map_err(|e| format!("sid 생성 실패: {e}"))?;
        // res = 0 으로 채운 [1,34] — 원본도 0 벡터다(스타일 임베딩 미사용).
        let res = Tensor::from_array(([1usize, 34usize], vec![0f32; 34]))
            .map_err(|e| format!("res 생성 실패: {e}"))?;

        let outputs = self
            .session
            .run(ort::inputs![
                "input" => input,
                "input_lengths" => input_lengths,
                "scales" => scales,
                "sid" => sid_t,
                "res" => res,
            ])
            .map_err(|e| format!("engine-error: 추론 실패: {e}"))?;

        let (shape, data) = outputs["output"]
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("출력 추출 실패: {e}"))?;
        let len: usize = shape.iter().map(|d| *d as usize).product();
        let samples: Vec<f32> = data.iter().take(len).copied().collect();
        if samples.is_empty() {
            return Err("engine-error: 모델이 빈 오디오를 반환".to_string());
        }
        Ok(PiperAudioOut {
            samples,
            sample_rate: self.cfg.audio.sample_rate,
        })
    }
}

/// 실행 파일 옆(또는 `target/{debug,release}/`)의 `libonnxruntime*` 를 찾는다.
///
/// sherpa-rs 빌드 스크립트가 dylib 을 산출물 디렉터리에 복사해 둔다. ort 는 같은 것을 쓰면
/// 런타임이 하나만 올라간다.
fn find_ort_dylib() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let entries = std::fs::read_dir(dir).ok()?;
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with("libonnxruntime") && (name.ends_with(".dylib") || name.ends_with(".so") || name.ends_with(".dll")) {
            return Some(e.path());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> PiperConfig {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../..")
            .join("openjavis/melo_web/piper-plus.onnx.json");
        // 모델 json 이 없으면 테스트 스킵용 더미를 만들 수 없으므로, 없으면 skip.
        PiperConfig::from_file(&p).expect("piper-plus.onnx.json (선택적 테스트 자원)")
    }

    fn cfg_or_skip() -> Option<PiperConfig> {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../..")
            .join("openjavis/melo_web/piper-plus.onnx.json");
        if p.exists() {
            Some(PiperConfig::from_file(&p).unwrap())
        } else {
            eprintln!("SKIP: piper-plus.onnx.json 없음");
            None
        }
    }

    /// ★ 회귀 방지: 원본 JS 와 **같은 id 열**이 나와야 한다.
    ///   `안녕하세요` → [1, 15, 23, 47, 6, 29, 63, 22, 23, 13, 28, 15, 35, 2]
    #[test]
    fn korean_ids_match_reference_js() {
        let Some(c) = cfg_or_skip() else { return };
        let ids = text_to_ids(&c, "안녕하세요");
        assert_eq!(ids, vec![1, 15, 23, 47, 6, 29, 63, 22, 23, 13, 28, 15, 35, 2]);
    }

    #[test]
    fn nfd_splits_hangul_into_jamo() {
        let v: String = nfd_chars("안").into_iter().collect();
        // ᄋ ᅡ ᆫ
        assert_eq!(v.chars().count(), 3);
        assert_eq!(v.chars().next().unwrap() as u32, 0x110B);
    }

    #[test]
    fn nfd_leaves_latin_untouched() {
        let v: String = nfd_chars("abc").into_iter().collect();
        assert_eq!(v, "abc");
    }

    #[test]
    fn ids_have_bos_and_eos() {
        let Some(c) = cfg_or_skip() else { return };
        let ids = text_to_ids(&c, "가");
        assert_eq!(ids.first(), Some(&1), "BOS(^)");
        assert_eq!(ids.last(), Some(&2), "EOS($)");
    }

    #[test]
    fn whitespace_maps_to_space_id() {
        let Some(c) = cfg_or_skip() else { return };
        let ids = text_to_ids(&c, "가 나");
        assert!(ids.contains(&3), "공백은 ' ' id(3)");
    }

    #[test]
    fn empty_text_yields_only_bos_eos() {
        let Some(c) = cfg_or_skip() else { return };
        assert_eq!(text_to_ids(&c, ""), vec![1, 2]);
    }

    #[test]
    fn unsupported_chars_are_dropped() {
        let Some(c) = cfg_or_skip() else { return };
        // 이모지는 맵에 없다 → BOS/EOS 만 남는다.
        let ids = text_to_ids(&c, "🙂");
        assert_eq!(ids, vec![1, 2]);
    }
}
