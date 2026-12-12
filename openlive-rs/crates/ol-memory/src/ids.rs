// ⛔ OpenLive Rust 단일 거처: openlive-rs. 이 파일을 다른 저장소·폴더에 복사하지 마라.
//! 프로세스 전역 ID 생성기 — 모든 스키마 타입이 **하나의 카운터**를 공유한다.
//!
//! 회귀 방지: 이전 구현은 `schema.rs` 안에 `static` 을 두었는데, 임계값 때문에
//! 서로 다른 테스트/모듈에서 ID 가 충돌했다(예: 에피소딕 3건이 모두 `ep-000000000000`).
//! 유일성은 조용히 깨지면 인덱스·관계 그래프가 엉망이 되므로 단일 지점으로 모은다.

use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// `uuid4().hex[:n]` 대체. `prefix-<hex>` 형태.
///
/// 값의 형식보다 **프로세스 내 유일성** 이 목적이다(원본도 랜덤 hex 라 의미 없는 값).
pub fn new_id(prefix: &str, hex_len: usize) -> String {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    // 시작점을 시간으로 옮겨 재시작 후에도 이전 세션과 겹칠 확률을 낮춘다.
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let low = t ^ (n.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    // 앞자리에 시간 기반 저엔트로피를, 뒷자리에 카운터를 둔다.
    // (카운터를 앞에 두면 n=0,1,2 일 때 hex_len 만큼 잘라낸 값이 모두 0 이 되어 충돌한다.)
    let hex = format!("{:016x}{:016x}", low, n);
    let take = hex_len.min(32).max(1);
    format!("{}-{}", prefix, &hex[..take])
}

/// 타임스탬프도 한 곳에서 관리한다(테스트 결정성 확보에 필요해지면 여기만 바꾸면 된다).
pub fn now_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (y, mo, d, h, mi, s) = civil_from_unix(secs);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", y, mo, d, h, mi, s)
}

/// Howard Hinnant 의 civil_from_days (chrono 없이 UTC 계산).
fn civil_from_unix(secs: u64) -> (i64, u32, u32, u32, u32, u32) {
    let z = (secs / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let yy = if m <= 2 { y + 1 } else { y };
    let rem = secs % 86_400;
    (
        yy,
        m,
        d,
        (rem / 3600) as u32,
        ((rem % 3600) / 60) as u32,
        (rem % 60) as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_across_calls_and_types() {
        let a = new_id("ep", 12);
        let b = new_id("ep", 12);
        let c = new_id("se", 12);
        assert_ne!(a, b, "같은 타입 두 번 호출은 서로 달라야 한다");
        assert_ne!(a, c);
    }

    #[test]
    fn id_shape_is_prefix_hex() {
        let id = new_id("ci", 8);
        let (p, h) = id.split_once('-').unwrap();
        assert_eq!(p, "ci");
        assert_eq!(h.len(), 8);
        assert!(h.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
