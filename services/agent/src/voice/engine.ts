import { existsSync, readdirSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";
import { DATA_DIR } from "@openlive/db";
import { log } from "../log.js";
import { currentDevice } from "./accel.js";
import { threadsFor } from "./device.js";

// Zero-shot voice cloning on the agent service's CPU: ZipVoice (k2-fsa,
// Apache-2.0, 123M distilled int8) through the sherpa-onnx Node addon.
// Verified on this stack 2026-07-16: engine loads in ~0.7s, synthesizes at
// ~0.22× realtime on CPU, and the reference voice rides EVERY generate() call
// — so one engine instance serves every saved profile. generateAsync runs on
// the native thread pool, so live sessions never block.
//
// The models are an optional user-managed download (see routes.ts): ~160 MB
// down, ~208 MB on disk, deletable from Settings.

export const VOICE_MODEL_DIR = resolve(DATA_DIR, "models", "zipvoice");
export const VOICE_PROFILE_DIR = resolve(DATA_DIR, "voices");

const MODEL_FILES = ["tokens.txt", "encoder.int8.onnx", "decoder.int8.onnx", "lexicon.txt", "vocos_24khz.onnx"];
const IDLE_UNLOAD_MS = 5 * 60_000; // the loaded engine holds ~700 MB — free it when idle

export function modelInstalled(): boolean {
  return MODEL_FILES.every((f) => existsSync(join(VOICE_MODEL_DIR, f))) && existsSync(join(VOICE_MODEL_DIR, "espeak-ng-data"));
}

export function modelDiskBytes(): number {
  let total = 0;
  const walk = (dir: string) => {
    for (const e of readdirSync(dir, { withFileTypes: true })) {
      const p = join(dir, e.name);
      if (e.isDirectory()) walk(p);
      else { try { total += statSync(p).size; } catch { /* racing a delete */ } }
    }
  };
  try { walk(VOICE_MODEL_DIR); } catch { /* not installed */ }
  return total;
}

// sherpa-onnx-node is a native addon — loaded lazily (never a static import) so
// the agent bundles and boots fine on machines that never touch cloning.
type Sherpa = {
  OfflineTts: new (cfg: unknown) => {
    generateAsync(req: unknown): Promise<{ samples: Float32Array; sampleRate: number }>;
    sampleRate: number;
  };
  GenerationConfig: new (o: Record<string, unknown>) => unknown;
  readWave: (path: string, enableExternalBuffer?: boolean) => { samples: Float32Array; sampleRate: number };
};
let sherpa: Sherpa | null = null;
// ── 엔진 레지스트리 ──────────────────────────────────────────────────────────
// 한 번에 여러 클로닝 엔진을 "선택"해서 쓸 수 있게 한다. 실제 모델은 lazy 로드되고
// 유휴 시 언로드되어, 동시 상주(메모리) 부담을 피한다.
//   zipvoice     : 내장 sherpa-onnx (zh/en 전용, 빠름, ~208MB)
//   qwen3tts     : 외부 HTTP (Qwen3-TTS-Base, 한국어 클로닝 지원)
//                  OPENVOICE_TTS_URL 또는 QWEN3_TTS_URL 로 서버 주소 지정.
//   qwen3tts-hd  : 같은 서버, 다른 alias(고품질/별 모델) 로 라우팅하고 싶을 때.
//   moss-nano    : MOSS-TTS-Nano(100M ONNX, 한국어 클로닝 지원, CPU 경량) — 외부 HTTP.
//                  서버 주소는 MOSS_TTS_URL (기본 http://localhost:9092).
export type EngineId = "zipvoice" | "qwen3tts" | "qwen3tts-hd" | "moss-nano";
const ENGINE_IDS: EngineId[] = ["zipvoice", "qwen3tts", "qwen3tts-hd", "moss-nano"];

/** 한국어 지원 여부(클로닝 재생 시 언어 검증/경고에 사용). */
export function engineSupportsKorean(id: EngineId): boolean {
  return id === "qwen3tts" || id === "qwen3tts-hd" || id === "moss-nano";
}
export function isEngineId(v: unknown): v is EngineId {
  return typeof v === "string" && (ENGINE_IDS as string[]).includes(v);
}
/** 기본 엔진: 환경변수 OPENLIVE_VOICE_ENGINE 지정, 없으면 zipvoice(하위호환). */
export function defaultEngineId(): EngineId {
  const v = process.env.OPENLIVE_VOICE_ENGINE;
  return isEngineId(v) ? v : "zipvoice";
}

// sherpa(ZipVoice) 인스턴스 — 엔진별 싱글톤
const sherpaEngines = new Map<EngineId, InstanceType<Sherpa["OfflineTts"]>>();
let sherpaQueue: Promise<unknown> = Promise.resolve(); // serialize zipvoice synth calls on one handle
const idleTimers = new Map<EngineId, ReturnType<typeof setTimeout>>();
function loadSherpaEngine(id: EngineId): InstanceType<Sherpa["OfflineTts"]> {
  const existing = sherpaEngines.get(id);
  if (existing) return existing;
  if (!modelInstalled()) throw new Error("voice model not installed");
  sherpa ??= createRequire(import.meta.url)("sherpa-onnx-node") as Sherpa;
  const t = Date.now();
  const inst = new sherpa.OfflineTts({
    model: {
      zipvoice: {
        tokens: join(VOICE_MODEL_DIR, "tokens.txt"),
        encoder: join(VOICE_MODEL_DIR, "encoder.int8.onnx"),
        decoder: join(VOICE_MODEL_DIR, "decoder.int8.onnx"),
        vocoder: join(VOICE_MODEL_DIR, "vocos_24khz.onnx"),
        dataDir: join(VOICE_MODEL_DIR, "espeak-ng-data"),
        lexicon: join(VOICE_MODEL_DIR, "lexicon.txt"),
      },
      // Not benchmarked like the native engines: a run needs a saved voice
      // profile to clone, so it stays on CPU, on this device's thread share.
      numThreads: threadsFor(currentDevice()),
      provider: "cpu",
    },
    maxNumSentences: 1,
  });
  sherpaEngines.set(id, inst);
  log.debug("voice", `${id} engine loaded in ${Date.now() - t}ms`);
  return inst;
}
export function unloadEngine(id?: EngineId): void {
  if (id) {
    sherpaEngines.delete(id);
    const tm = idleTimers.get(id);
    if (tm) clearTimeout(tm);
    idleTimers.delete(id);
    return;
  }
  sherpaEngines.clear();
  idleTimers.forEach((tm) => clearTimeout(tm));
  idleTimers.clear();
}
const armIdleUnload = (id: EngineId) => {
  const prev = idleTimers.get(id);
  if (prev) clearTimeout(prev);
  const tm = setTimeout(() => unloadEngine(id), IDLE_UNLOAD_MS);
  tm.unref?.();
  idleTimers.set(id, tm);
};

export interface VoiceRef { wavPath: string; transcript: string }

/** Speak `text` in the reference voice. Serialized on one engine handle;
 *  synthesis itself runs on sherpa's native thread pool. */
/** Speak `text` in the reference voice using engine `id` (default: defaultEngineId()).
 *  ZipVoice is serialized on one handle; the Qwen3-TTS HTTP engine is a remote call.
 *  `lang` 는 엔진 선택/언어 안내용(예: "ko"). 3-인자 호출도 하위호환. */
export function synthesize(
  text: string,
  ref: VoiceRef,
  speed = 1,
  id: EngineId = defaultEngineId(),
  lang?: string,
): Promise<{ samples: Float32Array; sampleRate: number }> {
  if (id === "zipvoice") {
    const run = sherpaQueue.then(async () => {
      const tts = loadSherpaEngine("zipvoice");
      // enableExternalBuffer false on both calls: the packed Electron app rejects
      // external buffers ("External buffers are not allowed"), plain Node does not.
      const wave = sherpa!.readWave(ref.wavPath, false);
      // The lexicon drops OOV punctuation (em dash etc.) with a warning — strip it.
      const clean = text.replace(/[—–]/g, ", ").trim();
      const audio = await tts.generateAsync({
        text: clean,
        enableExternalBuffer: false,
        generationConfig: new sherpa!.GenerationConfig({
          speed,
          referenceAudio: wave.samples,
          referenceSampleRate: wave.sampleRate,
          referenceText: ref.transcript,
          numSteps: 4, // distilled model's intended step count
        }),
      });
      armIdleUnload("zipvoice");
      return audio;
    });
    sherpaQueue = run.catch(() => {}); // a failed synth must not wedge the queue
    return run;
  }
  // 외부 HTTP 엔진 (qwen3tts: Qwen3-TTS-Base / moss-nano: MOSS-TTS-Nano)
  return synthesizeHttp(text, ref, speed, id, lang);
}

// Qwen3-TTS HTTP 계약(앞서 만든 server/qwen3_tts_server.py 와 동일):
//   POST {base}/synthesize { text, lang, voice } -> { wav_b64, sample_rate? }
function synthesizeHttp(
  text: string,
  ref: VoiceRef,
  speed: number,
  id: EngineId,
  lang?: string,
): Promise<{ samples: Float32Array; sampleRate: number }> {
  const envBase = id === "moss-nano"
    ? (process.env.MOSS_TTS_URL || process.env.OPENVOICE_TTS_URL || "")
    : (process.env.OPENVOICE_TTS_URL || process.env.QWEN3_TTS_URL || "");
  const base = envBase.replace(/\/$/, "");
  if (!base) return Promise.reject(new Error(`${id} engine needs MOSS_TTS_URL/OPENVOICE_TTS_URL (e.g. http://localhost:9091)`));
  const alias = id === "moss-nano" ? (process.env.MOSS_TTS_ALIAS || "moss-nano")
    : id === "qwen3tts-hd" ? (process.env.QWEN3_TTS_ALIAS_HD || "qwen3tts-hd")
    : (process.env.QWEN3_TTS_ALIAS || "qwen3tts");
  const body = JSON.stringify({
    text,
    lang: lang || "ko",
    // ref 는 로컬 파일 경로 → HTTP 서버가 접근 가능한 경우만. 일반적으로 서버 측 고정 프로필 사용.
    voice_ref: ref.wavPath,
    alias,
    speed,
  });
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), Number(process.env.QWEN3_TTS_TIMEOUT_MS || 60000));
  return fetch(`${base}/synthesize`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body,
    signal: ctrl.signal,
  })
    .then(async (res) => {
      if (!res.ok) throw new Error(`qwen3tts HTTP ${res.status}`);
      const j = (await res.json()) as { wav_b64?: string; sample_rate?: number; wav?: string };
      const b64 = j.wav_b64 || j.wav;
      if (!b64) throw new Error("qwen3tts response missing wav_b64");
      return decodeWavToFloat32(Buffer.from(b64, "base64"), j.sample_rate);
    })
    .finally(() => clearTimeout(timer));
}

/** WAV(bytes) → Float32 mono samples + sampleRate (16-bit PCM 가정). */
function decodeWavToFloat32(buf: Buffer, hintRate?: number): { samples: Float32Array; sampleRate: number } {
  // 최소 WAV 파서(fmt/data chunk). 서버가 PCM16 mono WAV 를 반환하는 계약.
  let rate = hintRate || 24000;
  let dataStart = 44;
  if (buf.length >= 44 && buf.toString("ascii", 0, 4) === "RIFF") {
    rate = buf.readUInt32LE(24) || rate;
    const ch = buf.readUInt16LE(22) || 1;
    let off = 12;
    while (off + 8 <= buf.length) {
      const id = buf.toString("ascii", off, off + 4);
      const size = buf.readUInt32LE(off + 4);
      if (id === "data") { dataStart = off + 8; break; }
      off += 8 + size + (size % 2);
      // NOTE: 채널 인터리브 가정 — 모노 계약이므로 무시
      void ch;
    }
  }
  const n = Math.max(0, Math.floor((buf.length - dataStart) / 2));
  const out = new Float32Array(n);
  for (let i = 0; i < n; i++) out[i] = buf.readInt16LE(dataStart + i * 2) / 32768;
  return { samples: out, sampleRate: rate };
}

