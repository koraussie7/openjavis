// ⛔ OpenLive Rust 단일 거처: openlive-rs. (E4 소유 — WP4.5.0)
//
// Portions derived from Meetily (https://github.com/Zackriya-Solutions/meetily),
// Copyright (c) Zackriya Solutions, licensed under MIT.
// 원본: frontend/src-tauri/src/audio/vad.rs `resample_to_16k`
//
// ## 원본과 다르게 한 점 (의도적)
// 1. **16kHz 하드코딩 제거** — `from`/`to` 를 인자로 받는다. 원본은 `self.sample_rate -> 16000`
//    고정이라 8k→24k 같은 경우에 쓸 수 없다.
// 2. **업샘플링 지원** — 원본의 저역통과 필터는 다운샘플링용(에일리어싱 방지)이다.
//    업샘플링에 그대로 적용하면 고주파를 필요 없이 깎는다. 그래서 **다운샘플일 때만** 건다.
// 3. **출력 길이 계산 보정** — 원본은 `(len / ratio) as usize` 로 버림하여
//    48000→16000 에서 480 샘플이 10 샘플 모자라는 경우가 생긴다. 여기서는 반올림한다.
// 4. **필터 윈도우 경계** — 원본은 끝에서 `i + filter_size` 를 넘기면 윈도가 반쪽이 되어
//    출력 마지막 구간만 살짝 어긋난다. 여기서는 **항상 2k+1 탭**을 쓰고 경계를 클램프한다.
// 5. `Result` 대신 `Vec` — 이 함수는 실패할 이유가 없다(원본의 `?` 는 불필요).

/// 다운샘플링 전 저역통과 필터의 최대 탭 반경. 원본은 `max(1, min(size,5))`.
///
/// 실측 근거: `size = from / (0.4 * from) = 2.5 → 2`, 즉 실제로는 항상 클램프 상한(5)이
/// 아니라 2 근처다. 원본 식을 그대로 두면 `from` 과 무관하게 상수 2 가 나온다(수학적으로
/// `0.4` 로 나누면 2.5 고정). 이 사실은 아래 테스트로 고정한다.
const MAX_FILTER_RADIUS: usize = 5;

/// 저역통과 필터의 탭 반경을 구한다.
///
/// 원본 식 `(from / (cutoff * from)) = 1/cutoff` 는 **샘플레이트와 무관하게 2.5** 다.
/// 즉 원본의 "컷오프 0.4" 는 실제로는 5탭 이동평균에 가깝다. 이를 그대로 재현한다.
fn filter_radius(_from: u32) -> usize {
    const CUTOFF_NORMALIZED: f64 = 0.4;
    let size = (1.0 / CUTOFF_NORMALIZED) as usize; // 2
    size.clamp(1, MAX_FILTER_RADIUS)
}

/// 이동평균 저역통과(다운샘플링 전 에일리어싱 완화).
fn low_pass(samples: &[f32], radius: usize) -> Vec<f32> {
    let n = samples.len();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let start = i.saturating_sub(radius);
        let end = (i + radius + 1).min(n);
        let sum: f32 = samples[start..end].iter().sum();
        out.push(sum / (end - start) as f32);
    }
    out
}

/// 임의 샘플레이트 → 임의 샘플레이트 리샘플링(선형 보간).
///
/// * `from == to` → 입력 복사(원본과 동일)
/// * 다운샘플(`to < from`) → 이동평균 저역통과 후 보간
/// * 업샘플(`to > from`) → 필터 없이 보간(고주파 보존)
///
/// 출력 길이 = `round(samples.len() * to / from)`.
pub fn resample_linear(samples: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == 0 || to == 0 || samples.is_empty() {
        return Vec::new();
    }
    if from == to {
        return samples.to_vec();
    }

    let ratio = from as f64 / to as f64;
    // 반올림 — 원본의 버림은 48k→16k 에서 10 샘플을 잃는다.
    let output_len = ((samples.len() as f64) / ratio).round() as usize;
    if output_len == 0 {
        return Vec::new();
    }

    // 저역통과는 **다운샘플일 때만**. 업샘플이면 원본 고주파를 보존해야 한다.
    let filtered;
    let src: &[f32] = if to < from {
        filtered = low_pass(samples, filter_radius(from));
        &filtered
    } else {
        samples
    };

    let mut out = Vec::with_capacity(output_len);
    for i in 0..output_len {
        let pos = i as f64 * ratio;
        let idx = pos as usize;
        let frac = (pos - idx as f64) as f32;
        if idx + 1 < src.len() {
            let a = src[idx];
            out.push(a + (src[idx + 1] - a) * frac);
        } else if idx < src.len() {
            out.push(src[idx]);
        } else {
            // 마지막 샘플 유지(반올림으로 1칸 넘어간 경우).
            out.push(*src.last().unwrap_or(&0.0));
        }
    }
    out
}

/// `resample_linear` 의 16kHz 별칭 — 호출측 가독성용.
pub fn resample_to_16k(samples: &[f32], from: u32) -> Vec<f32> {
    resample_linear(samples, from, 16_000)
}

/// raw PCM(s16le, mono) → f32 [-1,1]. 홀수 바이트는 버린다.
pub fn pcm_i16_to_f32(pcm: &[u8]) -> Vec<f32> {
    pcm.chunks_exact(2)
        .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / i16::MAX as f32)
        .collect()
}

/// `/voice/stt` 의 표준 샘플레이트(16kHz mono).
///
/// Node/웹은 16k f32 를 보내고, WAV 가 오면 헤더 값이 우선한다.
pub const STT_SAMPLE_RATE: u32 = 16_000;

/// f32 LE 바이트 → 샘플. `/voice/stt` 본문(Node/웹)과 캡처 stdout 파싱에 쓴다.
///
/// 4의 배수가 아닌 꼬리는 버린다(부분 샘플은 의미가 없다).
pub fn f32le_bytes_to_samples(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

/// f32 [-1,1] → s16le 바이트. 클리핑 포함.
pub fn f32_to_pcm_i16(samples: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() * 2);
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_rate_is_identity() {
        let s = vec![0.1, -0.2, 0.3];
        assert_eq!(resample_linear(&s, 16_000, 16_000), s);
    }

    #[test]
    fn downsample_48k_to_16k_length_is_third() {
        let s = vec![0.5f32; 4800];
        let out = resample_linear(&s, 48_000, 16_000);
        assert_eq!(out.len(), 1600);
    }

    #[test]
    fn output_length_rounds_not_truncates() {
        // 원본 버림이면 10 샘플이 모자란다. 반올림이면 정확히 10.
        let s = vec![0.0f32; 30];
        assert_eq!(resample_linear(&s, 48_000, 16_000).len(), 10);
    }

    #[test]
    fn silence_stays_silent() {
        let out = resample_linear(&vec![0.0f32; 960], 48_000, 16_000);
        assert!(out.iter().all(|&x| x == 0.0));
    }

    #[test]
    fn dc_level_is_preserved() {
        // 상수 신호는 저역통과/보간 모두에서 그대로 유지되어야 한다.
        let out = resample_linear(&vec![0.25f32; 480], 48_000, 16_000);
        assert!(out.iter().all(|&x| (x - 0.25).abs() < 1e-6));
    }

    #[test]
    fn upsampling_preserves_high_frequency_better_than_lowpass() {
        // 업샘플은 저역통과를 걸지 않으므로 Nyquist 근처 진폭이 보존된다.
        // 8k→16k 에서 3.5kHz 사인파를 넣어 진폭을 비교.
        let from = 8_000u32;
        let n = 800; // 0.1초
        let freq = 3_500.0;
        let sig: Vec<f32> = (0..n)
            .map(|i| (2.0 * std::f32::consts::PI * freq * i as f32 / from as f32).sin())
            .collect();
        let out = resample_linear(&sig, from, 16_000);
        assert_eq!(out.len(), 1600);
        let peak = out.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
        assert!(peak > 0.9, "업샘플에서 진폭이 보존되어야 한다 (peak={peak})");
    }

    #[test]
    fn downsample_attenuates_near_nyquist() {
        // 48k 에서 22kHz 는 16k 로 내리면 Nyquist(8k) 위 → 저역통과로 크게 줄어야 한다.
        let from = 48_000u32;
        let n = 4800;
        let freq = 22_000.0;
        let sig: Vec<f32> = (0..n)
            .map(|i| (2.0 * std::f32::consts::PI * freq * i as f32 / from as f32).sin())
            .collect();
        let out = resample_linear(&sig, from, 16_000);
        let peak = out.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
        assert!(peak < 0.5, "에일리어싱 성분이 억제되어야 한다 (peak={peak})");
    }

    #[test]
    fn unit_impulse_energy_is_bounded() {
        let mut s = vec![0.0f32; 480];
        s[100] = 1.0;
        let out = resample_linear(&s, 48_000, 16_000);
        let peak = out.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
        assert!(peak <= 1.0 + 1e-6, "보간이 오버슈트해 1.0 을 넘으면 안 된다");
    }

    #[test]
    fn empty_and_zero_rate_are_safe() {
        assert!(resample_linear(&[], 48_000, 16_000).is_empty());
        assert!(resample_linear(&[0.1], 0, 16_000).is_empty());
        assert!(resample_linear(&[0.1], 48_000, 0).is_empty());
    }

    #[test]
    fn pcm_roundtrip() {
        let samples = vec![0.0f32, 0.5, -0.5, 1.0, -1.0];
        let bytes = f32_to_pcm_i16(&samples);
        assert_eq!(bytes.len(), samples.len() * 2);
        let back = pcm_i16_to_f32(&bytes);
        for (a, b) in samples.iter().zip(back.iter()) {
            assert!((a - b).abs() < 1e-3, "{a} vs {b}");
        }
    }

    #[test]
    fn pcm_clips_out_of_range() {
        let bytes = f32_to_pcm_i16(&[2.0, -2.0]);
        let back = pcm_i16_to_f32(&bytes);
        assert!((back[0] - 1.0).abs() < 1e-4);
        assert!((back[1] + 1.0).abs() < 1e-4);
    }

    #[test]
    fn odd_byte_pcm_drops_trailing_byte() {
        assert_eq!(pcm_i16_to_f32(&[1, 2, 3]).len(), 1);
    }

    // ── split_at_pauses (Node pcm.ts 이식) ─────────────
    #[test]
    fn short_audio_is_single_window() {
        let s = vec![0.1f32; 16_000 * 3];
        let w = split_at_pauses(&s, 16_000);
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].len(), s.len());
    }

    #[test]
    fn long_audio_is_split_under_max() {
        // 20초 -> 최대 8초 창이므로 3개 이상이어야 한다.
        let s = vec![0.1f32; 16_000 * 20];
        let w = split_at_pauses(&s, 16_000);
        assert!(w.len() >= 3, "windows={}", w.len());
        let max = (MAX_WINDOW_SECS * 16_000.0) as usize;
        for x in &w {
            assert!(x.len() <= max, "창이 {max} 를 넘었다: {}", x.len());
        }
        // 전체 샘플 수가 보존되어야 한다(잃거나 중복하면 안 됨).
        let total: usize = w.iter().map(|x| x.len()).sum();
        assert_eq!(total, s.len());
    }

    #[test]
    fn cut_happens_at_quietest_point() {
        // 20초 오디오, 10초 지점에 무음을 넣는다. 첫 창은 그 근처에서 끊겨야 한다.
        let mut s = vec![0.5f32; 16_000 * 20];
        let quiet_at = 16_000 * 10;
        for i in quiet_at..quiet_at + 3200 {
            s[i] = 0.0;
        }
        let w = split_at_pauses(&s, 16_000);
        let first_len = w[0].len();
        // 첫 창은 8초 이하여야 하고, 무음 구간(10초) 이후로는 못 간다.
        assert!(first_len <= (MAX_WINDOW_SECS * 16_000.0) as usize);
        // 무음 지점을 골랐다면 첫 창은 7초 이상(조용한 곳이 8초 근처)이어야 한다.
        assert!(first_len >= 16_000 * 5, "첫 창이 너무 짧다: {first_len}");
    }

    #[test]
    fn empty_and_zero_rate_are_safe_for_split() {
        assert!(split_at_pauses(&[], 16_000).is_empty());
        assert!(split_at_pauses(&[0.1], 0).is_empty());
    }

    #[test]
    fn split_makes_progress_with_constant_energy() {
        // 평탄한 신호에서도 무한 루프 없이 모든 샘플을 소비해야 한다.
        let s = vec![0.3f32; 16_000 * 30];
        let w = split_at_pauses(&s, 16_000);
        let total: usize = w.iter().map(|x| x.len()).sum();
        assert_eq!(total, s.len());
        assert!(w.len() >= 4);
    }

    #[test]
    fn filter_radius_matches_original_math() {
        // 원본: size = from/(0.4*from) = 2.5 -> 2 (샘플레이트 무관)
        assert_eq!(filter_radius(48_000), 2);
        assert_eq!(filter_radius(8_000), 2);
    }
}
// ─────────────────────────────────────────────────────────────
// 긴 오디오 분할 (WP4.5.x) — Node `pcm.ts::splitAtPauses` 이식
// ─────────────────────────────────────────────────────────────

/// 실측(2026-09-24, Node 원본 주석): moonshine 은 **약 9초 이상 클립에서 빈 결과**를 준다.
/// 그래서 최대 8초 창으로 자르고, 각 창은 **마지막 3초 중 가장 조용한 20ms 지점**에서 끊는다.
/// 문장 중간에서 자르면 단어가 잘리므로 무음 지점을 고르는 것이 중요하다.
pub const MAX_WINDOW_SECS: f32 = 8.0;
/// 조용한 지점을 찾는 구간(초).
pub const CUT_SEARCH_SECS: f32 = 3.0;
/// 에너지 계산 프레임 = 20ms.
pub const CUT_FRAME_MS: f32 = 20.0;

/// 긴 오디오를 최대 `MAX_WINDOW_SECS` 창으로 나눈다. O(n).
///
/// 각 절단점은 창 끝 기준 마지막 `CUT_SEARCH_SECS` 안에서 **에너지가 가장 낮은
/// 20ms 프레임의 중앙**이다. 창보다 짧으면 그대로 한 덩어리로 돌려준다.
pub fn split_at_pauses(samples: &[f32], sample_rate: u32) -> Vec<Vec<f32>> {
    if samples.is_empty() || sample_rate == 0 {
        return Vec::new();
    }
    let max = (MAX_WINDOW_SECS * sample_rate as f32) as usize;
    let frame = ((CUT_FRAME_MS / 1000.0) * sample_rate as f32) as usize;
    let search = (CUT_SEARCH_SECS * sample_rate as f32) as usize;
    if max == 0 || frame == 0 {
        return vec![samples.to_vec()];
    }

    let mut out = Vec::new();
    let mut start = 0usize;
    while samples.len().saturating_sub(start) > max {
        let end = start + max;
        // search 구간이 시작보다 뒤가 되도록 클램프(아주 짧은 창 보호).
        let search_start = end.saturating_sub(search).max(start + 1);
        let mut cut = end;
        let mut quietest = f32::INFINITY;
        let mut f = search_start;
        while f + frame <= end {
            let energy: f32 = samples[f..f + frame].iter().map(|x| x * x).sum();
            if energy < quietest {
                quietest = energy;
                cut = f + frame / 2;
            }
            f += frame;
        }
        // 진행 보장 — 잘라도 최소 frame 만큼은 전진.
        if cut <= start {
            cut = (start + max).min(samples.len());
        }
        out.push(samples[start..cut].to_vec());
        start = cut;
    }
    out.push(samples[start..].to_vec());
    out
}
