// ⛔ OpenLive Rust 단일 거처: openlive-rs. (E4 소유 — WP4.5.2)
//
// Portions derived from Meetily (https://github.com/Zackriya-Solutions/meetily),
// Copyright (c) Zackriya Solutions, licensed under MIT.
// 원본: frontend/src-tauri/src/audio/* 의 mic + system 오디오 믹서(ducking).
//
// ## 왜 믹서가 필요한가
// 마이크는 **내 목소리**, system audio 는 **상대방 목소리**다. 회의에서 둘 중 하나만
// STT 로 보내면 절반의 대화를 잃는다. 두 스트림을 하나의 16kHz 모노로 섞어야 한다.
//
// ## 원본과 다르게 한 점
// 1. **순수 함수만** 둔다(스트림 수명·스레드 없음). 호출측이 두 소스를 읽어 프레임 단위로
//    넣는다. 네이티브 오디오 장치 없이도 테스트할 수 있다.
// 2. 원본의 ducking 은 "다른 쪽이 말하면 볼륨을 낮춘다"이다. 여기서는 **고정 가중치 +
//    소프트 리미터**로 단순화했다. 두 사람이 동시에 말하는 경우(가장 흔한 회의 상황)에
//    한쪽을 눌러버리면 그 발화를 잃기 때문이다.
// 3. 샘플레이트가 다르면 **자동 리샘플**(WP4.5.0 `resample_linear`)한다.

use crate::resample::resample_linear;

/// 믹서 설정.
#[derive(Debug, Clone)]
pub struct MixConfig {
    /// 출력 샘플레이트(STT 는 16k 고정).
    pub out_rate: u32,
    /// 마이크(내 목소리) 이득. 1.0 = 원음.
    pub mic_gain: f32,
    /// system audio(상대방) 이득.
    pub system_gain: f32,
    /// 한쪽이 음성일 때 반대쪽을 낮추는 정도 [0,1]. 0 = 끔(대칭), 1 = 완전 음소거.
    ///
    /// 기본값 **0.0(대칭)** — 회의에서 동시 발화가 흔하고, 한쪽을 누르면 그 발화를 잃는다.
    /// 원본 Meetily 는 0.6 근처로 눌렀지만 우리는 "잃지 않는" 쪽을 택했다.
    pub duck_amount: f32,
    /// 소프트 리미터 시작 레벨. 이보다 크면 tanh 로 눌러 클리핑 왜곡을 줄인다.
    pub soft_limit: f32,
}

impl Default for MixConfig {
    fn default() -> Self {
        Self {
            out_rate: 16_000,
            mic_gain: 1.0,
            system_gain: 1.0,
            duck_amount: 0.0,
            soft_limit: 0.8,
        }
    }
}

/// 두 소스를 섞는다. 길이가 다르면 **긴 쪽**에 맞춘다(짧은 쪽은 0 패딩).
///
/// 이어폰/스피커 지연으로 두 스트림이 몇 ms 어긋나는 것은 보정하지 않는다 —
/// 실제 지연 계산은 장치별로 달라 호출측(캡처 계층)의 몫이다.
pub fn mix(mic: &[f32], mic_rate: u32, system: &[f32], system_rate: u32, cfg: &MixConfig) -> Vec<f32> {
    let mic_rs = if mic_rate == cfg.out_rate || mic.is_empty() {
        mic.to_vec()
    } else {
        resample_linear(mic, mic_rate, cfg.out_rate)
    };
    let sys_rs = if system_rate == cfg.out_rate || system.is_empty() {
        system.to_vec()
    } else {
        resample_linear(system, system_rate, cfg.out_rate)
    };

    let n = mic_rs.len().max(sys_rs.len());
    if n == 0 {
        return Vec::new();
    }

    // ducking — 한쪽 에너지가 훨씬 크면 반대쪽을 낮춘다(설정 시).
    let (mic_e, sys_e) = (rms(&mic_rs), rms(&sys_rs));
    let (mic_g, sys_g) = if cfg.duck_amount > 0.0 {
        let d = cfg.duck_amount.clamp(0.0, 1.0);
        // 3배 이상 차이 날 때만 개입(작은 차이는 동시 발화일 수 있다).
        if mic_e > sys_e * 3.0 {
            (cfg.mic_gain, cfg.system_gain * (1.0 - d))
        } else if sys_e > mic_e * 3.0 {
            (cfg.mic_gain * (1.0 - d), cfg.system_gain)
        } else {
            (cfg.mic_gain, cfg.system_gain)
        }
    } else {
        (cfg.mic_gain, cfg.system_gain)
    };

    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let m = mic_rs.get(i).copied().unwrap_or(0.0) * mic_g;
        let s = sys_rs.get(i).copied().unwrap_or(0.0) * sys_g;
        out.push(soft_limit_sample(m + s, cfg.soft_limit));
    }
    out
}

/// 소프트 리미터 — `limit` 를 넘는 부분을 tanh 로 부드럽게 압축한다.
///
/// 단순 클램프(하드 리미팅)는 파형을 각지게 만들어 "지지직" 소리를 낸다.
fn soft_limit_sample(x: f32, limit: f32) -> f32 {
    let a = x.abs();
    if limit <= 0.0 {
        return x.clamp(-1.0, 1.0);
    }
    if a <= limit {
        return x;
    }
    // 초과분을 tanh 로: limit + (1-limit) * tanh((a-limit)/(1-limit))
    let room = (1.0 - limit).max(1e-6);
    let y = limit + room * ((a - limit) / room).tanh();
    y.copysign(x)
}

fn rms(s: &[f32]) -> f32 {
    if s.is_empty() {
        return 0.0;
    }
    (s.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>() / s.len() as f64).sqrt() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_lengths_sum() {
        let mic = vec![0.1f32; 160];
        let sys = vec![0.2f32; 160];
        let out = mix(&mic, 16_000, &sys, 16_000, &MixConfig::default());
        assert_eq!(out.len(), 160);
        assert!((out[0] - 0.3).abs() < 1e-5);
    }

    #[test]
    fn different_lengths_use_longer() {
        let mic = vec![0.1f32; 160];
        let sys = vec![0.2f32; 320];
        let out = mix(&mic, 16_000, &sys, 16_000, &MixConfig::default());
        assert_eq!(out.len(), 320, "긴 쪽에 맞춘다");
        // 짧은 쪽이 끝난 뒤에는 system 만 남는다
        assert!((out[200] - 0.2).abs() < 1e-5);
    }

    #[test]
    fn different_rates_are_resampled() {
        // 48k 마이크(4800샘플=0.1s) + 16k system(1600샘플=0.1s) → 16k 출력 1600샘플
        let mic = vec![0.1f32; 4800];
        let sys = vec![0.2f32; 1600];
        let out = mix(&mic, 48_000, &sys, 16_000, &MixConfig::default());
        assert_eq!(out.len(), 1600);
        assert!((out[100] - 0.3).abs() < 0.02);
    }

    #[test]
    fn silence_plus_silence_is_silence() {
        let out = mix(&vec![0.0; 100], 16_000, &vec![0.0; 100], 16_000, &MixConfig::default());
        assert!(out.iter().all(|&x| x == 0.0));
    }

    #[test]
    fn one_side_only_passes_through() {
        let out = mix(&vec![0.0; 100], 16_000, &vec![0.4; 100], 16_000, &MixConfig::default());
        assert!((out[0] - 0.4).abs() < 1e-5);
    }

    #[test]
    fn soft_limiter_prevents_clipping_but_not_silence() {
        // 둘 다 0.9 → 합 1.8 은 1.0 을 넘는다. 리미터가 눌러야 한다.
        let out = mix(&vec![0.9; 100], 16_000, &vec![0.9; 100], 16_000, &MixConfig::default());
        assert!(out[0] <= 1.0, "1.0 초과 금지: {}", out[0]);
        assert!(out[0] > 0.8, "너무 눌러서 소리가 사라지면 안 된다: {}", out[0]);
    }

    #[test]
    fn soft_limiter_is_smooth_near_limit() {
        // limit 근처에서 출력이 연속적이어야 한다(하드 클램프면 꺾인다).
        let cfg = MixConfig { soft_limit: 0.8, ..Default::default() };
        let mut prev = 0.0f32;
        let mut max_jump = 0.0f32;
        for i in 0..200 {
            let x = i as f32 / 100.0; // 0 .. 2.0
            let y = soft_limit_sample(x, cfg.soft_limit);
            if i > 0 {
                max_jump = max_jump.max((y - prev).abs());
            }
            prev = y;
        }
        assert!(max_jump < 0.05, "리미터 출력이 불연속이다 (jump={max_jump})");
    }

    #[test]
    fn ducking_reduces_quiet_side_when_loud() {
        // 마이크가 3배 이상 크면 system 을 낮춘다.
        let mic = vec![0.5f32; 100];
        let sys = vec![0.02f32; 100];
        let cfg = MixConfig { duck_amount: 0.5, ..Default::default() };
        let out = mix(&mic, 16_000, &sys, 16_000, &cfg);
        // system 0.02 * 0.5 = 0.01, mic 0.5
        assert!((out[0] - 0.51).abs() < 1e-4);
    }

    #[test]
    fn ducking_off_by_default_keeps_both() {
        let mic = vec![0.5f32; 100];
        let sys = vec![0.02f32; 100];
        let out = mix(&mic, 16_000, &sys, 16_000, &MixConfig::default());
        assert!((out[0] - 0.52).abs() < 1e-4);
    }

    #[test]
    fn simultaneous_speech_is_not_suppressed_by_default() {
        // 회의에서 가장 흔한 상황 — 둘 다 말한다. 기본 설정은 둘 다 살려야 한다.
        let mic = vec![0.3f32; 100];
        let sys = vec![0.3f32; 100];
        let out = mix(&mic, 16_000, &sys, 16_000, &MixConfig::default());
        assert!((out[0] - 0.6).abs() < 1e-4);
    }

    #[test]
    fn empty_inputs() {
        assert!(mix(&[], 16_000, &[], 16_000, &MixConfig::default()).is_empty());
    }
}
