// ⛔ OpenLive Rust 단일 거처: openlive-rs. (E2 소유 — 원격 TTS 호출부)
//!
//! `ol_voice::remote_tts` 의 계약을 **실제 HTTP 로 옮기는 계층**.
//!
//! 왜 분리했나: `ol-voice` 는 순수 계산만 담는다는 원칙(의존성 없이 테스트)이라
//! HTTP 클라이언트를 넣지 않았다. 실제 네트워크는 여기서 reqwest 로 처리한다.
//!
//! 서버: Windows + RTX 3060 에서 돌리는 CosyVoice3 (OpenAI 호환 `/v1/audio/speech`).

use std::time::Duration;

use ol_voice::remote_tts::{
    RemoteAudio, RemoteConfig, RemoteError, RemoteHealth, SpeechRequest,
};

/// 원격 TTS 클라이언트.
pub struct RemoteTts {
    http: reqwest::Client,
    cfg: RemoteConfig,
}

impl RemoteTts {
    pub fn new(cfg: RemoteConfig) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .timeout(cfg.timeout)
            .connect_timeout(Duration::from_secs(5))
            .build()
            .map_err(|e| format!("HTTP 클라이언트 생성 실패: {e}"))?;
        Ok(Self { http, cfg })
    }

    /// 환경변수로 생성. `REMOTE_TTS_URL` 없으면 `None`.
    pub fn from_env() -> Result<Option<Self>, String> {
        match RemoteConfig::from_env() {
            Some(cfg) => Self::new(cfg).map(Some),
            None => Ok(None),
        }
    }

    pub fn config(&self) -> &RemoteConfig {
        &self.cfg
    }

    /// 인증 + 터널 헤더를 붙인다.
    ///
    /// `ngrok-skip-browser-warning` 은 **ngrok 무료 터널의 브라우저 interstitial** 을 건너뛴다.
    /// 이 헤더가 없으면 HTML 경고 페이지가 오거나 403 이 나서 오디오 파싱이 실패한다.
    /// 일반 서버는 이 헤더를 무시하므로 **항상 보내도 무해**하다.
    fn with_auth(&self, rb: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let rb = rb.header("ngrok-skip-browser-warning", "true");
        match &self.cfg.token {
            Some(t) if !t.is_empty() => rb.bearer_auth(t),
            _ => rb,
        }
    }

    /// `GET /health`
    pub async fn health(&self) -> Result<RemoteHealth, RemoteError> {
        let req = self.with_auth(self.http.get(self.cfg.health_url()));
        let res = self.send(req, false).await?;
        let v: serde_json::Value = res
            .json()
            .await
            .map_err(|e| RemoteError::BadResponse(format!("health JSON 파싱 실패: {e}")))?;
        Ok(RemoteHealth::from_json(&v))
    }

    /// `POST /v1/audio/speech` — 합성/복제.
    pub async fn speech(&self, req: SpeechRequest) -> Result<RemoteAudio, RemoteError> {
        if req.text.trim().is_empty() {
            return Err(RemoteError::BadResponse("빈 텍스트".into()));
        }

        // multipart 구성: 텍스트 필드 + (선택) 프롬프트 오디오.
        let mut form = reqwest::multipart::Form::new();
        for (k, v) in req.text_fields() {
            form = form.text(k.to_string(), v.to_string());
        }
        if let Some(wav) = req.prompt_audio.clone() {
            let part = reqwest::multipart::Part::bytes(wav)
                .file_name("prompt.wav")
                .mime_str("audio/wav")
                .map_err(|e| RemoteError::BadResponse(format!("prompt part 생성 실패: {e}")))?;
            form = form.part("prompt_audio", part);
        }

        let rb = self
            .with_auth(self.http.post(self.cfg.speech_url()))
            .multipart(form);
        let res = self.send(rb, true).await?;

        // 서버가 raw f32 를 주는 경우 sample rate 는 헤더에서 온다.
        let sr = res
            .headers()
            .get("x-sample-rate")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u32>().ok());
        let ct = res
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let body = res
            .bytes()
            .await
            .map_err(|e| RemoteError::Unreachable(format!("응답 본문 읽기 실패: {e}")))?;

        if body.is_empty() {
            return Err(RemoteError::BadResponse(format!(
                "빈 오디오 응답(content-type: {ct})"
            )));
        }
        RemoteAudio::from_body(&body, sr)
    }

    /// 공통 전송 — 상태코드별 사유 분류.
    async fn send(
        &self,
        rb: reqwest::RequestBuilder,
        audio: bool,
    ) -> Result<reqwest::Response, RemoteError> {
        match rb.send().await {
            Ok(res) => {
                let st = res.status();
                if st.is_success() {
                    return Ok(res);
                }
                if st.as_u16() == 401 || st.as_u16() == 403 {
                    return Err(RemoteError::Unauthorized);
                }
                let text = res.text().await.unwrap_or_default();
                let short: String = text.chars().take(200).collect();
                if st.is_server_error() {
                    Err(RemoteError::ServerError(st.as_u16(), short))
                } else {
                    Err(RemoteError::BadResponse(format!(
                        "HTTP {} ({}){}",
                        st.as_u16(),
                        if audio { "audio" } else { "health" },
                        if short.is_empty() { String::new() } else { format!(": {short}") }
                    )))
                }
            }
            Err(e) => {
                if e.is_connect() || e.is_request() {
                    Err(RemoteError::Unreachable(e.to_string()))
                } else if e.is_timeout() {
                    Err(RemoteError::Timeout { soft: false })
                } else {
                    Err(RemoteError::Unreachable(e.to_string()))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(url: &str) -> RemoteConfig {
        RemoteConfig { base_url: url.into(), token: Some("t".into()), ..Default::default() }
    }

    #[tokio::test]
    async fn unreachable_server_reports_unreachable() {
        // 닫힌 포트로 시도 — 연결 실패는 Unreachable 이고 폴백 대상이다.
        let c = RemoteTts::new(cfg("http://127.0.0.1:1")).unwrap();
        let e = c.health().await.unwrap_err();
        assert!(matches!(e, RemoteError::Unreachable(_)), "{e:?}");
        assert!(e.should_fallback());
        assert_eq!(e.reason(), "remote_unreachable");
    }

    #[tokio::test]
    async fn empty_text_is_rejected_before_network() {
        let c = RemoteTts::new(cfg("http://127.0.0.1:1")).unwrap();
        let e = c.speech(SpeechRequest::new("   ")).await.unwrap_err();
        assert!(matches!(e, RemoteError::BadResponse(_)), "{e:?}");
    }
}
