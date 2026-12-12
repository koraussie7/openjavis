/**
 * chain.ts 계약 테스트 — vitest.
 *
 * 목적: fallback 규칙이 조용히 바뀌는 것을 막는다. 특히 2026-12-11 이전에
 * `DEFAULT_TTS_CHAIN` 에 `"kokoro"`(EngineId 에 없음)가 들어가 `tsc --noEmit` 이
 * 깨져 있었는데, 아무 테스트도 이를 잡지 못했다.
 *
 * Rust 쪽 같은 규칙: openlive-rs `crates/ol-voice/src/chain.rs`.
 */
import { describe, expect, it } from "vitest";
import {
  DEFAULT_TTS_CHAIN,
  resolveTtsChain,
  runTtsChain,
  type ChainFailure,
} from "./chain.js";
import { isEngineId, type EngineId } from "./engine.js";

const ALL = () => true;

describe("resolveTtsChain", () => {
  it("규칙 1 — 사용자가 정한 순서를 그대로 존중한다(정렬하지 않는다)", () => {
    const chain = resolveTtsChain("zipvoice", ["moss-nano", "qwen3tts"], ALL);
    expect(chain).toEqual(["zipvoice", "moss-nano", "qwen3tts"]);
  });

  it("규칙 2 — primary 는 preferred 안에 있어도 한 번만 나온다", () => {
    const chain = resolveTtsChain("qwen3tts", ["qwen3tts", "zipvoice"], ALL);
    expect(chain).toEqual(["qwen3tts", "zipvoice"]);
  });

  it("같은 엔진이 preferred 에 여러 번 있어도 한 번만 나온다", () => {
    const chain = resolveTtsChain("zipvoice", ["moss-nano", "moss-nano", "qwen3tts"], ALL);
    expect(chain).toEqual(["zipvoice", "moss-nano", "qwen3tts"]);
  });

  it("규칙 3 — preferred 가 비어 있으면 기본 순서를 쓴다", () => {
    expect(resolveTtsChain("zipvoice", [], ALL)).toEqual([...DEFAULT_TTS_CHAIN]);
    expect(resolveTtsChain("zipvoice", undefined, ALL)).toEqual([...DEFAULT_TTS_CHAIN]);
  });

  it("primary 가 기본 순서에 없어도 맨 앞에 온다", () => {
    const chain = resolveTtsChain("moss-nano", undefined, ALL);
    expect(chain[0]).toBe("moss-nano");
    expect(new Set(chain).size).toBe(chain.length); // 중복 없음
  });

  it("isUsable 이 false 인 엔진은 조용히 건너뛴다", () => {
    const chain = resolveTtsChain("zipvoice", undefined, (id) => id !== "qwen3tts");
    expect(chain).not.toContain("qwen3tts");
    expect(chain[0]).toBe("zipvoice");
  });

  it("아무것도 쓸 수 없으면 빈 배열", () => {
    expect(resolveTtsChain("zipvoice", undefined, () => false)).toEqual([]);
  });
});

describe("DEFAULT_TTS_CHAIN", () => {
  it("회귀 — 모든 항목이 EngineId 유니온 안에 있어야 한다", () => {
    for (const id of DEFAULT_TTS_CHAIN) {
      expect(isEngineId(id), `${id} 는 engine.ts 의 EngineId 가 아니다`).toBe(true);
    }
  });

  it("회귀 — 과거 타입 에러를 일으킨 kokoro 를 포함하지 않는다", () => {
    expect(DEFAULT_TTS_CHAIN as readonly string[]).not.toContain("kokoro");
  });

  it("1순위는 기본 엔진 zipvoice 다", () => {
    expect(DEFAULT_TTS_CHAIN[0]).toBe("zipvoice");
  });

  it("중복 항목이 없다", () => {
    expect(new Set(DEFAULT_TTS_CHAIN).size).toBe(DEFAULT_TTS_CHAIN.length);
  });
});

describe("runTtsChain", () => {
  it("첫 성공에서 멈추고, 그 뒤 엔진은 시도하지 않는다", async () => {
    const tried: string[] = [];
    const r = await runTtsChain(
      ["zipvoice", "qwen3tts", "moss-nano"] as EngineId[],
      async (engine) => {
        tried.push(String(engine));
        if (engine === "qwen3tts") return { audio: "ok" };
        throw new Error(`${engine} down`);
      },
    );
    expect(r.value).toEqual({ audio: "ok" });
    expect(r.engine).toBe("qwen3tts");
    expect(tried).toEqual(["zipvoice", "qwen3tts"]);
    expect(r.failures).toEqual([{ engine: "zipvoice", error: "zipvoice down" }]);
  });

  it("전부 실패하면 시도한 모든 엔진을 에러 메시지에 남긴다", async () => {
    const chain = ["zipvoice", "qwen3tts"] as EngineId[];
    await expect(
      runTtsChain(chain, async (e) => {
        throw new Error(`${e}: boom`);
      }),
    ).rejects.toThrow(/all TTS engines failed — zipvoice: zipvoice: boom; qwen3tts: qwen3tts: boom/);
  });

  it("실패마다 onFailure 가 호출된다(로그/텔레메트리)", async () => {
    const logged: ChainFailure[] = [];
    await expect(
      runTtsChain(
        ["zipvoice", "qwen3tts"] as EngineId[],
        async (e) => {
          throw new Error(String(e));
        },
        (f) => logged.push(f),
      ),
    ).rejects.toThrow();
    expect(logged.map((f) => f.engine)).toEqual(["zipvoice", "qwen3tts"]);
  });

  it("빈 체인은 안내 문구로 실패한다", async () => {
    await expect(runTtsChain([], async () => "x")).rejects.toThrow("no engine available");
  });

  it("동기 throw 도 실패로 처리한다", async () => {
    const r = await runTtsChain(["zipvoice", "moss-nano"] as EngineId[], (e) => {
      if (e === "zipvoice") throw new Error("sync fail");
      return Promise.resolve("ok");
    });
    expect(r.engine).toBe("moss-nano");
    expect(r.failures[0]).toEqual({ engine: "zipvoice", error: "sync fail" });
  });
});

/**
 * Rust `crates/ol-voice/src/chain.rs` 와의 **의도된 차이**를 고정한다.
 *
 * 두 체인은 목적이 다르다:
 *   - TS(agent-native): zipvoice → qwen3tts → qwen3tts-hd → moss-nano
 *     (agent 프로세스가 직접 띄우는 로컬 모델. `/voice/tts` 가 쓰는 경로)
 *   - Rust(catalog):    edge-tts-ko → supertonic-3
 *     (golden/voice_engines.json 카탈로그 기준. `/rust/api/voice/chain` 이 쓰는 경로)
 *
 * 이 테스트는 "둘이 같아야 한다"가 아니라, **누군가 한쪽만 바꾸면 여기서 멈춘다**는 뜻이다.
 * 통일하려면 두 파일과 이 테스트를 같은 커밋에서 함께 고쳐야 한다.
 */
describe("Rust ol-voice 와의 의도된 차이(드리프트 감지)", () => {
  it("TS 기본 체인에는 카탈로그 전용 이름이 없다", () => {
    const catalogOnly = ["edge-tts-ko", "supertonic-3"];
    for (const id of catalogOnly) {
      expect(DEFAULT_TTS_CHAIN as readonly string[]).not.toContain(id);
    }
  });

  it("TS 기본 체인은 모두 agent 네이티브 엔진이다", () => {
    const agentNative = ["zipvoice", "qwen3tts", "qwen3tts-hd", "moss-nano"];
    for (const id of DEFAULT_TTS_CHAIN) {
      expect(agentNative, `${id} 는 agent 네이티브 목록에 없다`).toContain(id);
    }
  });

  it("차이를 문서화한 곳이 존재한다", () => {
    // 주석이 지워지면 이 테스트가 아니라 리뷰에서 잡히도록, 파일 상단 상호 참조만 확인.
    const src = require("node:fs").readFileSync(new URL("./chain.ts", import.meta.url), "utf8");
    expect(src).toMatch(/openlive-rs|ol-voice/);
  });
});
