// TTS 엔진 fallback 사다리.
//
// 쌍둥이 구현: openlive-rs `crates/ol-voice/src/chain.rs` (같은 규칙 1/2/3).
// **기본 체인은 의도적으로 다르다** —
//   여기(TS, agent-native): zipvoice → qwen3tts → qwen3tts-hd → moss-nano
//   Rust(카탈로그):         edge-tts-ko → supertonic-3
// 한쪽만 바꾸면 chain.test.ts 의 "드리프트 감지" 테스트가 실패한다.
//
// 이식 출처: OpenCrabs 의 resolve_tts_fallback_chain /
// resolve_stt_fallback_chain (src/channels/voice/service.rs). 그쪽 테스트가
// 규칙을 세 개로 못박고 있어 그대로 따른다:
//
//   1. 사용자가 정한 순서를 존중한다.
//   2. primary 는 자기 자신의 fallback 에서 제외한다(같은 엔진 두 번 시도 금지).
//   3. 지정이 비면 기본 우선순위를 쓴다.
//
// 왜 필요한가: 지금 /voice/tts 는 엔진 하나만 고른다(routes.ts 의 engine 선택).
// Edge TTS 는 Microsoft Edge 의 읽기 기능을 쓰는 비공식 엔드포인트라 언제든
// 끊길 수 있는데, 끊기면 음성이 통째로 죽는다. 로컬 엔진으로 넘어가는
// 사다리가 있으면 Edge 가 죽어도 소리는 난다.
//
// 이 파일은 순수 함수만 둔다 — 네트워크·파일·프로세스 접근이 없어 테스트가 쉽다.
import type { EngineId } from "./engine.js";

/**
 * 실패 시 다음으로 넘어갈 기본 순서. 앞이 빠르고, 뒤가 느리지만 대체 경로.
 *
 * - `zipvoice`: 한국어/중국어/영어, 로컬. sherpa-onnx. 기본 엔진이자 가장 빠름.
 * - `qwen3tts`: 한국어 고정 화자, 로컬(느림). zipvoice 모델이 깨졌을 때의 대체.
 * - `qwen3tts-hd`: 화질 우선 변형. 위 둘이 모두 실패한 경우의 마지막 로컬 수단.
 * - `moss-nano`: 한국어 지원. `/voice/tts` 가 nativeTts 로 넘기는 마지막 후보.
 *
 * 주의: 이 목록은 반드시 `engine.ts` 의 `EngineId` 유니온 안에 있어야 한다.
 * 과거에 `"kokoro"` 가 들어가 `tsc --noEmit` 이 깨진 적이 있다 —
 * `default_chain_only_contains_engine_ids` 테스트가 그 회귀를 막는다.
 * (웹 파이프라인의 `kokoro`/`supertonic`/`edge-tts` 는 **다른 경로**(pipelineConfig)
 *  이며 이 파일의 `EngineId` 가 아니다. 섞으면 타입 에러가 난다.)
 */
export const DEFAULT_TTS_CHAIN: readonly EngineId[] = [
  "zipvoice",
  "qwen3tts",
  "qwen3tts-hd",
  "moss-nano",
] as const;

/**
 * 시도할 엔진 순서를 만든다. 첫 항목이 primary 다.
 *
 * @param primary   지금 쓰려는 엔진
 * @param preferred 사용자가 지정한 순서(설정). 비면 DEFAULT_TTS_CHAIN
 * @param isUsable  실제로 이 호스트에서 쓸 수 있는지 판정(설치·네트워크 등)
 *
 * 규칙 2 때문에 primary 가 preferred 안에 또 있어도 한 번만 나온다.
 * 규칙 1 때문에 preferred 순서는 그대로 유지된다(사전순 정렬 같은 것 없음).
 */
export function resolveTtsChain(
  primary: string,
  preferred: readonly string[] | undefined,
  isUsable: (id: string) => boolean = () => true,
): string[] {
  // string 인 이유: 실제 라우트의 체인에는 `edge-tts-*` / `piper-*` 처럼
  // EngineId 유니온 **밖**이지만 파이썬 TTS backend 로 유효한 이름이 들어간다.
  // DEFAULT_TTS_CHAIN 은 EngineId[] 이지만 여기서는 더 넓은 입력을 받아야 한다.
  const order = preferred && preferred.length > 0 ? preferred : DEFAULT_TTS_CHAIN;
  const seen = new Set<string>();
  const chain: string[] = [];
  for (const id of [primary, ...order]) {
    if (id === primary && seen.has(id)) continue; // 규칙 2
    if (seen.has(id)) continue;
    seen.add(id);
    if (!isUsable(id)) continue;
    chain.push(id);
  }
  return chain;
}

/** 한 엔진이 실패했을 때 기록해 두는 형태. 로그·텔레메트리에서 그대로 쓴다. */
export type ChainFailure = { engine: string; error: string };

/**
 * 앞에서부터 시도하고, 실패하면 다음으로 넘어간다. 전부 실패하면 마지막 에러를 던진다.
 *
 * 사용자에게 보이는 에러에는 "무엇을 다 시도했는지"를 남긴다. 그게 없으면
 * 나중에 "왜 음성이 안 나오지"를 추적할 수 없다.
 */
export async function runTtsChain<T>(
  chain: readonly (string | EngineId)[],
  attempt: (engine: EngineId | string) => Promise<T>,
  onFailure: (f: ChainFailure) => void = () => {},
): Promise<{ value: T; engine: string; failures: ChainFailure[] }> {
  const failures: ChainFailure[] = [];
  for (const engine of chain) {
    try {
      const value = await attempt(engine);
      return { value, engine: String(engine), failures };
    } catch (err) {
      const f: ChainFailure = { engine: String(engine), error: String((err as Error)?.message ?? err) };
      failures.push(f);
      onFailure(f);
    }
  }
  const tried = failures.map((f) => `${f.engine}: ${f.error}`).join("; ") || "no engine available";
  throw new Error(`all TTS engines failed — ${tried}`);
}
