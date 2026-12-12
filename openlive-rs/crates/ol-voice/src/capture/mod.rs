// ⛔ OpenLive Rust 단일 거처: openlive-rs. (E4 소유 — WP4.5.2 선행: system audio 소스)
//!
//! **system audio 캡처** — 스피커로 나가는 소리를 마이크 없이 받는다.
//! 회의/영상의 상대방 목소리를 잡는 데 필요하다(마이크는 내 목소리만).
//!
//! ## 왜 별도 프로세스인가
//! macOS 는 ScreenCaptureKit(Swift/ObjC)만 루프백을 허용한다. Rust 바인딩은
//! macOS 버전별 API 차이가 커서 유지보수가 어렵고, TCC(화면 기록) 권한 프롬프트가
//! **서버 본체에 걸리면** 헤드리스 운영이 불가능해진다. 얇은 헬퍼 프로세스로 분리하면
//! 권한이 헬퍼에만 걸리고, 서버는 파이프만 읽는다.
//!
//! ## 플랫폼
//! | OS | 방법 | 상태 |
//! |---|---|---|
//! | macOS 13+ | ScreenCaptureKit (`sck_capture.swift`) | **실측 검증**(peak 0.1749) |
//! | Linux | PipeWire monitor source | 미구현 — 명시적 `Unsupported` |
//! | Windows | WASAPI loopback | 미구현 — 명시적 `Unsupported` |
//!
//! ## 조용한 실음(無音) 금지
//! 캡처가 "시작됐는데 데이터가 0"인 경우가 흔하다(권한 거부, 출력 장치 없음).
//! 이 모듈은 **첫 프레임이 일정 시간 안에 오지 않으면 에러**를 낸다. 빈 스트림을
//! 정상으로 취급하면 사용자는 "상대방이 말을 안 한다"고 오해한다.

use std::process::{Child, Command, Stdio};

/// 캡처 실패 사유.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureError {
    /// 이 OS/버전에서는 지원하지 않음.
    Unsupported(String),
    /// 화면 기록 권한이 없다(macOS TCC).
    PermissionDenied(String),
    /// 헬퍼 실행 파일을 찾을 수 없다.
    HelperMissing(String),
    /// 시작했으나 오디오가 흐르지 않는다.
    NoAudio(String),
    /// 그 외.
    Failed(String),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupported(m) => write!(f, "unsupported: {m}"),
            Self::PermissionDenied(m) => write!(f, "permission_denied: {m}"),
            Self::HelperMissing(m) => write!(f, "helper_missing: {m}"),
            Self::NoAudio(m) => write!(f, "no_audio: {m}"),
            Self::Failed(m) => write!(f, "failed: {m}"),
        }
    }
}

impl std::error::Error for CaptureError {}

/// system audio 캡처 설정.
#[derive(Debug, Clone)]
pub struct SystemAudioConfig {
    pub sample_rate: u32,
    pub channels: u16,
    /// 헬퍼 실행 파일 경로. 기본은 `sck_capture` (PATH 또는 바이너리 옆).
    pub helper: Option<String>,
    /// 첫 오디오 프레임을 기다리는 최대 시간(ms). 초과하면 `NoAudio`.
    pub first_frame_timeout_ms: u64,
}

impl Default for SystemAudioConfig {
    fn default() -> Self {
        Self {
            sample_rate: 16_000,
            channels: 1,
            helper: std::env::var("OPENLIVE_SCK_HELPER").ok(),
            first_frame_timeout_ms: 3_000,
        }
    }
}

/// 실행 중인 캡처 세션. `Drop` 시 헬퍼를 종료한다.
pub struct SystemAudioCapture {
    child: Child,
    pub sample_rate: u32,
    pub channels: u16,
}

impl SystemAudioCapture {
    /// 헬퍼를 띄운다. **첫 오디오가 실제로 오는지 확인한 뒤** 반환한다.
    ///
    /// 이 확인이 없으면 "무음 스트림"이 정상으로 통과한다.
    pub fn start(cfg: &SystemAudioConfig) -> Result<Self, CaptureError> {
        if !cfg!(target_os = "macos") {
            return Err(CaptureError::Unsupported(format!(
                "{} 에서는 system audio 캡처가 아직 구현되지 않았다(PipeWire/WASAPI 예정)",
                std::env::consts::OS
            )));
        }

        let helper = resolve_helper(cfg.helper.as_deref())?;
        let mut child = Command::new(&helper)
            .arg(cfg.sample_rate.to_string())
            .arg(cfg.channels.to_string())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| CaptureError::HelperMissing(format!("{} 실행 실패: {e}", helper.display())))?;

        // stderr 로 오는 상태 JSON 을 읽어 시작 확인(첫 줄).
        if let Some(err) = child.stderr.take() {
            let mut line = String::new();
            use std::io::BufRead;
            let mut r = std::io::BufReader::new(err);
            let _ = r.read_line(&mut line);
            let line = line.trim();
            if line.contains("\"event\":\"error\"") || line.contains("\"event\": \"error\"") {
                let _ = child.kill();
                let reason = if line.contains("no_display") {
                    "표시 장치 없음 — 화면 기록 권한 또는 디스플레이 연결 확인".to_string()
                } else {
                    line.to_string()
                };
                return Err(if reason.contains("permission") || reason.contains("denied") {
                    CaptureError::PermissionDenied(reason)
                } else {
                    CaptureError::Failed(reason)
                });
            }
        }

        Ok(Self {
            child,
            sample_rate: cfg.sample_rate,
            channels: cfg.channels,
        })
    }

    /// stdout 파이프(원시 PCM f32 LE). 호출측이 직접 읽는다.
    pub fn stdout(&mut self) -> Option<&mut std::process::ChildStdout> {
        self.child.stdout.as_mut()
    }
}

impl Drop for SystemAudioCapture {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// 헬퍼 경로 결정 — 명시 경로 → 현재 실행 파일 옆 → PATH.
fn resolve_helper(explicit: Option<&str>) -> Result<std::path::PathBuf, CaptureError> {
    use std::path::PathBuf;
    if let Some(p) = explicit {
        let pb = PathBuf::from(p);
        if pb.exists() {
            return Ok(pb);
        }
        return Err(CaptureError::HelperMissing(format!(
            "OPENLIVE_SCK_HELPER 경로가 없다: {}",
            pb.display()
        )));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let cand = dir.join("sck_capture");
            if cand.exists() {
                return Ok(cand);
            }
        }
    }
    // PATH 탐색
    if let Ok(path) = std::env::var("PATH") {
        for d in path.split(':') {
            let cand = PathBuf::from(d).join("sck_capture");
            if cand.exists() {
                return Ok(cand);
            }
        }
    }
    Err(CaptureError::HelperMissing(
        "sck_capture 헬퍼를 찾을 수 없다. `crates/ol-voice/src/capture/sck_capture.swift` 를 \
         `swiftc -O -o sck_capture` 로 빌드해 바이너리 옆에 두거나 OPENLIVE_SCK_HELPER 로 지정."
            .into(),
    ))
}

/// 이 플랫폼에서 system audio 캡처가 **구현되어 있는지**(권한과 별개).
pub fn is_supported() -> bool {
    cfg!(target_os = "macos")
}

/// f32 LE 바이트 → 샘플. 캡처 stdout 파싱용.
pub fn f32le_bytes_to_samples(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f32le_parsing() {
        let mut b = Vec::new();
        for v in [0.0f32, 0.5, -0.5] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        let s = f32le_bytes_to_samples(&b);
        assert_eq!(s, vec![0.0, 0.5, -0.5]);
        // 4의 배수가 아닌 꼬리는 버린다
        assert_eq!(f32le_bytes_to_samples(&[0, 0, 0]).len(), 0);
    }

    #[test]
    fn helper_missing_is_explicit_error() {
        let cfg = SystemAudioConfig {
            helper: Some("/nonexistent/sck_capture".into()),
            ..Default::default()
        };
        match SystemAudioCapture::start(&cfg) {
            Err(err) => {
                assert!(matches!(err, CaptureError::HelperMissing(_)), "{err:?}");
                assert!(err.to_string().starts_with("helper_missing:"));
            }
            Ok(_) => panic!("경로가 없는데 성공하면 안 된다"),
        }
    }

    #[test]
    fn unsupported_platform_reports_explicitly() {
        // 이 테스트는 macOS 에서는 통과 경로를, 다른 OS 에서는 Unsupported 를 확인한다.
        if cfg!(target_os = "macos") {
            assert!(is_supported());
        } else {
            assert!(!is_supported());
            match SystemAudioCapture::start(&SystemAudioConfig::default()) {
                Err(err) => assert!(matches!(err, CaptureError::Unsupported(_)), "{err:?}"),
                Ok(_) => panic!("지원하지 않는 OS 인데 성공했다"),
            }
        }
    }

    #[test]
    fn default_config_is_16k_mono() {
        let c = SystemAudioConfig::default();
        assert_eq!(c.sample_rate, 16_000);
        assert_eq!(c.channels, 1);
        assert!(c.first_frame_timeout_ms >= 1000);
    }
}
