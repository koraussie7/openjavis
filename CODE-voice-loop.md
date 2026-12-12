# 지금 작성한 코드 — 그대로 붙여넣기

작성일: 2026-12-09 · 대상: `/Users/brianyeon/CodeGPT/openjavis-live`
아래는 **디스크에 있는 현재 파일 그대로**입니다 (다른 파일로 옮길 때 이 블록을 복사하면 됩니다).

---

## 1. `server/voice/cohere-shared.ts` (계약 상수)

```ts
// Cohere Transcribe 2.0 Nano, the API speech-to-text engine of the STT stage.
// The agent calls it (services/agent/src/voice/cohere.ts); the web offers it in
// Settings (apps/web/src/lib/live/pipelineConfig.ts) and reads the same facts
// from here, so the id, endpoint and languages cannot drift apart.
//
//   POST https://api.cohere.com/v2/audio/transcriptions
//   Authorization: Bearer <key>
//   multipart/form-data: model=cohere-transcribe-2.0-nano, language=<code>, file=speech.wav
//   -> { text: "..." }
//
// It is a file-upload model, not a streaming socket: the agent accumulates the
// utterance's 16 kHz Float32 PCM, wraps it in a WAV, and posts it once at the
// end of the turn. Cohere transcribes 14 languages (model card): ar, de, el, en,
// es, fr, it, ja, ko, nl, pl, pt, vi, zh. `language=None` = auto-detect.

export const COHERE_STT_VARIANT = "cohere-nano";
export const COHERE_STT_MODEL = "cohere-transcribe-2.0-nano";
export const COHERE_STT_ENDPOINT = "https://api.cohere.com/v2/audio/transcriptions";
/** HuggingFace model ID for local execution via Transformers pipeline.
 *  Set USE_LOCAL_COHERE=1 env var or check cohere.ts options to enable. */
export const COHERE_STT_LOCAL_MODEL_ID = "CohereLabs/cohere-transcribe-2.0-nano";
/** Where the key is stored (a secret setting: encrypted, packages/db getSetting). */
export const COHERE_STT_KEY_SETTING = "cohere_api_key";
/** The 14 languages the model card lists for Cohere Transcribe 2.0 Nano.
 *  The agent refuses any language not in this list rather than have Cohere read
 *  the wrong one; keep it in step with the model card. */
export const COHERE_STT_CURATED = ["ar", "de", "el", "en", "es", "fr", "it", "ja", "ko", "nl", "pl", "pt", "vi", "zh"] as const;
/** Kept as plain strings so the agent can check a raw query string with includes();
 *  the web narrows it to LanguageCode where it builds the family. */
export const COHERE_STT_LANGS: readonly string[] = COHERE_STT_CURATED;
```

---

## 2. `server/voice/cohere.ts` (STT: 클라우드 + 로컬)

```ts
// The API speech-to-text engine of the STT stage: Cohere Transcribe 2.0 Nano.
//
// CLOUD   POST https://api.cohere.com/v2/audio/transcriptions     (needs COHERE_API_KEY)
// LOCAL   python server/cohere_local.py  (Apache-2.0 weights: CohereLabs/cohere-transcribe-2.0-nano)
//         Runs on-device when no key is set and COHERE_LOCAL=1.
//
// The cloud call is a file-upload model, not a streaming socket: the VAD has
// already ended the turn, so the whole utterance is wrapped as one WAV and
// posted once. INPUT is 16 kHz mono Float32 PCM.
//
//   await transcribeCohere(samples, "ko");                        // cloud (key required)
//   await transcribeCohere(samples, "ko", undefined, { useLocalIfNoKey: true });
import { COHERE_STT_ENDPOINT, COHERE_STT_LANGS, COHERE_STT_MODEL } from "./cohere-shared.ts";

/** One utterance's transcription. `at` is word timings, when a provider has them. */
export interface Heard { text: string; at?: number[] }

/** The pipeline feeds 16 kHz mono, the rate Cohere resamples to anyway. */
export const SAMPLE_RATE = 16_000;

/** 15 s, the clone's default: a slow upload or a wedged endpoint fails the turn
 *  rather than leave the user waiting on a reply that will not come. */
const TIMEOUT_MS = 15_000;
/** The route refuses more than 60 s per request; the cloud call gets the same
 *  ceiling. 16 kHz mono Float32 = 4 bytes per sample. */
const MAX_BYTES = 60 * SAMPLE_RATE * 4;

/** Optional config for transcription mode. */
interface TranscribeOptions {
  /** When there is no API key, try the on-device model before giving up.
   *  Default false: key-less callers keep the existing "cohere-key-missing". */
  useLocalIfNoKey?: boolean;
}

/** Raw 16 kHz mono Float32 PCM as a 16-bit WAV, the container Cohere accepts.
 *  Conversion only: -1..1 maps to the Int16 range, anything louder is clipped. */
export function wavFromFloat32(samples: Float32Array, sampleRate = SAMPLE_RATE): Uint8Array {
  const data = samples.length * 2;
  const out = new Uint8Array(44 + data);
  const view = new DataView(out.buffer);
  const write = (offset: number, s: string) => { for (let i = 0; i < s.length; i++) view.setUint8(offset + i, s.charCodeAt(i)); };
  write(0, "RIFF");
  view.setUint32(4, 36 + data, true);
  write(8, "WAVE");
  write(12, "fmt ");
  view.setUint32(16, 16, true);            // fmt chunk size
  view.setUint16(20, 1, true);             // PCM
  view.setUint16(22, 1, true);             // mono
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * 2, true); // byte rate
  view.setUint16(32, 2, true);             // block align
  view.setUint16(34, 16, true);            // bits per sample
  write(36, "data");
  view.setUint32(40, data, true);
  for (let i = 0; i < samples.length; i++) {
    const s = Math.max(-1, Math.min(1, samples[i]!));
    // `s > 0`, not `s < 0`: a sample of -0 must land on the negative side too.
    view.setInt16(44 + i * 2, s > 0 ? s * 0x7fff : s * 0x8000, true);
  }
  return out;
}

/** The Cohere key, if this host has one. Only the env: this repo has no DB. */
export const cohereKey = (): string | null => {
  const key = process.env.COHERE_API_KEY;
  return key && key.trim().length > 0 ? key.trim() : null;
};

/** The languages Cohere transcribes (the app's curated subset). */
export const cohereLanguages = () => COHERE_STT_LANGS;

/** On-device transcription through `server/cohere_local.py`.
 *  Separate process, so a 450M model never blocks the event loop. Missing
 *  Python/transformers is reported as-is; the caller falls back or errors. */
async function transcribeCohereLocal(samples: Float32Array, lang: string, signal?: AbortSignal): Promise<Heard> {
  const { spawn } = await import("node:child_process");
  const { fileURLToPath } = await import("node:url");
  const wav = wavFromFloat32(samples);
  // stdin carries the WAV; stdout carries one JSON object. Never a temp file.
  const out: string[] = [];
  const err: string[] = [];
  await new Promise<void>((resolve, reject) => {
    const py = spawn(process.env.PYTHON || "python3", [
      fileURLToPath(new URL("./cohere_local.py", import.meta.url)), "--lang", lang,
    ], { stdio: ["pipe", "pipe", "pipe"] });
    const timer = setTimeout(() => { py.kill("SIGKILL"); reject(new Error("local cohere timed out")); }, 120_000);
    signal?.addEventListener("abort", () => { py.kill("SIGKILL"); reject(new Error("aborted")); }, { once: true });
    py.stdout.on("data", (b) => out.push(String(b)));
    py.stderr.on("data", (b) => err.push(String(b)));
    py.on("close", (code) => {
      clearTimeout(timer);
      if (code !== 0) return reject(new Error(`local cohere failed (${code}): ${err.join("").slice(-400)}`));
      resolve();
    });
    py.on("error", (e) => { clearTimeout(timer); reject(new Error(`cannot start python: ${e.message}`)); });
    py.stdin.end(Buffer.from(wav));
  });
  const body = JSON.parse(out.join("") || "{}") as { text?: unknown };
  return { text: String(body?.text ?? "").trim() };
}

/** `samples` (16 kHz mono Float32) as text. `lang` is ISO 639-1 and must be one
 *  Cohere transcribes; the caller refuses the rest. Cohere returns no word
 *  timings through this path, so `at` is left off. */
export async function transcribeCohere(
  samples: Float32Array,
  lang: string | undefined,
  signal?: AbortSignal,
  options?: TranscribeOptions,
): Promise<Heard> {
  const key = cohereKey();
  if (!key) {
    if (options?.useLocalIfNoKey) return transcribeCohereLocal(samples, lang ?? "en", signal);
    throw new Error("cohere-key-missing");
  }
  if (samples.byteLength > MAX_BYTES) throw new Error("audio is longer than 60 s");
  const form = new FormData();
  form.append("model", COHERE_STT_MODEL);
  form.append("language", lang ?? "en");
  form.append("file", new Blob([wavFromFloat32(samples)], { type: "audio/wav" }), "speech.wav");
  const timeout = AbortSignal.timeout(TIMEOUT_MS);
  const res = await fetch(COHERE_STT_ENDPOINT, {
    method: "POST",
    headers: { Authorization: `Bearer ${key}` },
    body: form,
    signal: signal ? AbortSignal.any([signal, timeout]) : timeout,
  });
  if (!res.ok) {
    // The body says why (401 bad key, 429 rate limit); keep it short and never echo the key.
    const detail = (await res.text().catch(() => "")).slice(0, 240);
    throw new Error(`Cohere transcribe ${res.status}: ${detail}`);
  }
  const body = (await res.json()) as { text?: unknown };
  return { text: String(body?.text ?? "").trim() };
}
```

---

## 3. `server/cohere_local.py` (로컬 추론, stdin WAV → stdout JSON)

```python
#!/usr/bin/env python3
"""On-device Cohere Transcribe 2.0 Nano: 16 kHz mono WAV on stdin -> {"text": "..."} on stdout.

    python3 server/cohere_local.py --lang ko < speech.wav

Why a separate process: the model is 450M parameters (Apache-2.0,
CohereLabs/cohere-transcribe-2.0-nano). Running it in a child keeps the Node
event loop free and lets a crashed model take only the child down.

Install once:
    pip install -U "transformers>=4.56" torch soundfile
    # first run downloads the weights (~1.8 GB)

Env:
    COHERE_LOCAL_MODEL   override the HF model id
    COHERE_LOCAL_DEVICE  override device ("cpu" | "cuda" | "mps")

API follows the model card:
    inputs = processor.apply_transcription_request(audio, language=...).to(model.device, dtype=model.dtype)
    out    = model.generate(**inputs)
    text   = processor.decode(out, skip_special_tokens=True,
                              audio_chunk_index=inputs["audio_chunk_index"])[0]
"""
import argparse
import io
import json
import os
import sys

MODEL_ID = os.environ.get("COHERE_LOCAL_MODEL", "CohereLabs/cohere-transcribe-2.0-nano")


def fail(msg: str) -> "None":
    print(json.dumps({"error": msg}), file=sys.stderr)
    sys.exit(2)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--lang", default="en",
                    help="ISO-639-1 hint, or 'auto' for language detection")
    args = ap.parse_args()

    try:
        import torch
        import soundfile as sf
        from transformers import AutoModelForSpeechSeq2Seq, AutoProcessor
    except ImportError as e:
        fail(f"missing dependency ({e}); pip install -U 'transformers>=4.56' torch soundfile")

    raw = sys.stdin.buffer.read()
    if not raw:
        fail("empty stdin (expected a WAV)")
    try:
        audio, sr = sf.read(io.BytesIO(raw), dtype="float32", always_2d=True)
        mono = audio.mean(axis=1)  # the model averages channels too
    except Exception as e:
        fail(f"cannot read WAV: {e}")

    device = os.environ.get("COHERE_LOCAL_DEVICE") or (
        "mps" if torch.backends.mps.is_available() else "cuda" if torch.cuda.is_available() else "cpu"
    )
    dtype = torch.float16 if device in ("cuda", "mps") else torch.float32
    try:
        processor = AutoProcessor.from_pretrained(MODEL_ID)
        model = AutoModelForSpeechSeq2Seq.from_pretrained(MODEL_ID, dtype=dtype).to(device)
    except Exception as e:
        fail(f"cannot load {MODEL_ID}: {e}")

    # The card treats an in-memory 16 kHz mono array as valid `audio`; we pass the
    # array (not a temp file) and let language=None mean "detect".
    language = None if args.lang in ("auto", "none") else args.lang
    inputs = processor.apply_transcription_request(mono, language=language).to(model.device, dtype=model.dtype)
    with torch.inference_mode():
        outputs = model.generate(**inputs)
    text = processor.decode(
        outputs, skip_special_tokens=True, audio_chunk_index=inputs["audio_chunk_index"]
    )[0]
    print(json.dumps({"text": text.strip()}))


if __name__ == "__main__":
    main()
```

---

## 4. `server/cohere.test.ts` (실제 모듈 import, 8개)

```ts
import { afterEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import {
  SAMPLE_RATE,
  cohereKey,
  cohereLanguages,
  transcribeCohere,
  wavFromFloat32,
} from "./voice/cohere.ts";
import { COHERE_STT_CURATED, COHERE_STT_ENDPOINT, COHERE_STT_MODEL } from "./voice/cohere-shared.ts";

afterEach(() => {
  vi.unstubAllGlobals();
  delete process.env.COHERE_API_KEY;
});

describe("cohere contract", () => {
  it("names the cloud model, endpoint and the model card's 14 languages", () => {
    expect(COHERE_STT_MODEL).toBe("cohere-transcribe-2.0-nano");
    expect(COHERE_STT_ENDPOINT).toBe("https://api.cohere.com/v2/audio/transcriptions");
    expect([...COHERE_STT_CURATED].sort()).toEqual(
      ["ar", "de", "el", "en", "es", "fr", "it", "ja", "ko", "nl", "pl", "pt", "vi", "zh"],
    );
    // Korean is what the Maya voice loop speaks; guard it specifically.
    expect(cohereLanguages()).toContain("ko");
    // These were invented in an earlier draft and are NOT in the model card.
    for (const wrong of ["hi", "uk", "ru"]) expect(cohereLanguages()).not.toContain(wrong);
  });

  it("reads the key from the environment, trimmed, or null", () => {
    delete process.env.COHERE_API_KEY;
    expect(cohereKey()).toBeNull();
    process.env.COHERE_API_KEY = "  sk-test  ";
    expect(cohereKey()).toBe("sk-test");
    process.env.COHERE_API_KEY = "   ";
    expect(cohereKey()).toBeNull();
  });
});

describe("wavFromFloat32", () => {
  it("writes a mono 16 kHz 16-bit RIFF header and converts samples", () => {
    const wav = wavFromFloat32(new Float32Array([0, 0.5, -0.5, 1, -1]));
    const view = new DataView(wav.buffer);
    const str = (o: number) => String.fromCharCode(...wav.slice(o, o + 4));
    expect([str(0), str(8), str(12), str(36)]).toEqual(["RIFF", "WAVE", "fmt ", "data"]);
    expect(view.getUint16(20, true)).toBe(1); // PCM
    expect(view.getUint16(22, true)).toBe(1); // mono
    expect(view.getUint32(24, true)).toBe(SAMPLE_RATE);
    expect(view.getUint16(34, true)).toBe(16); // bits
    expect(view.getUint32(40, true)).toBe(10); // 5 samples * 2 bytes
    expect(view.getUint32(4, true)).toBe(36 + 10);
    expect(wav.length).toBe(44 + 10);
    // Two bytes per sample: 44, 46, 48, 50, 52.
    expect(view.getInt16(44, true)).toBe(0);
    expect(view.getInt16(46, true)).toBe(16383); // 0.5 * 0x7fff, truncated
    expect(view.getInt16(48, true)).toBe(-16384); // -0.5 * 0x8000
    expect(view.getInt16(50, true)).toBe(0x7fff); // clipped
    expect(view.getInt16(52, true)).toBe(-0x8000);
  });
});

describe("transcribeCohere (cloud)", () => {
  it("refuses without a key before any request", async () => {
    const fetchSpy = vi.fn();
    vi.stubGlobal("fetch", fetchSpy);
    await expect(transcribeCohere(new Float32Array(16), "ko")).rejects.toThrow("cohere-key-missing");
    expect(fetchSpy).not.toHaveBeenCalled();
  });

  it("posts multipart (model, language, WAV file) and returns the text", async () => {
    process.env.COHERE_API_KEY = "test-key";
    let seen: { url: string; init: RequestInit } | null = null;
    vi.stubGlobal("fetch", vi.fn(async (url: string, init: RequestInit) => {
      seen = { url, init };
      return new Response(JSON.stringify({ text: "  안녕하세요  " }), { status: 200 });
    }));
    await expect(transcribeCohere(new Float32Array(1600), "ko")).resolves.toEqual({ text: "안녕하세요" });
    expect(seen!.url).toBe(COHERE_STT_ENDPOINT);
    expect((seen!.init.headers as Record<string, string>).Authorization).toBe("Bearer test-key");
    const form = seen!.init.body as FormData;
    expect(form.get("model")).toBe(COHERE_STT_MODEL);
    expect(form.get("language")).toBe("ko");
    expect(form.get("file")).toBeInstanceOf(Blob);
  });

  it("surfaces a non-2xx status without echoing the key", async () => {
    process.env.COHERE_API_KEY = "secret-key";
    vi.stubGlobal("fetch", vi.fn(async () => new Response("rate limited", { status: 429 })));
    await expect(transcribeCohere(new Float32Array(16), "en")).rejects.toThrow(/Cohere transcribe 429/);
    await expect(transcribeCohere(new Float32Array(16), "en")).rejects.not.toThrow(/secret-key/);
  });

  it("rejects audio longer than 60 s", async () => {
    process.env.COHERE_API_KEY = "test-key";
    const tooLong = new Float32Array(60 * SAMPLE_RATE + 1);
    await expect(transcribeCohere(tooLong, "en")).rejects.toThrow(/longer than 60 s/);
  });
});

describe("the loop's endpoints are wired", () => {
  it("index.js mounts STT and TTS and imports the cohere module", () => {
    const src = readFileSync(fileURLToPath(new URL("./index.js", import.meta.url)), "utf8");
    expect(src).toContain("/api/voice/stt");
    expect(src).toContain("/api/voice/tts");
    expect(src).toContain("./voice/cohere.ts");
    // The STT route must take raw PCM, not JSON, or Float32 audio never arrives.
    expect(src).toMatch(/express\.raw\(\{[^}]*type:\s*'\*\/\*'/);
  });
});
```

---

## 5. `server/index.js` — 추가한 부분 (import + 두 엔드포인트)

### 5-1. import (기존 `adapters` import 줄을 이렇게 바꾸고, Cohere 줄 추가)

```js
import { warmLocalLLM, asr as asrAssembly, tts as synthesize } from './adapters.js';
import { transcribeCohere, cohereKey, cohereLanguages } from './voice/cohere.ts';
```

### 5-2. 엔드포인트 (`app.get('/api/health', ...)` 블록 바로 다음에 삽입)

```js
// --- Voice loop: STT in, TTS out ----------------------------------------
// The browser's VAD ends the turn, so both sides are request/response rather
// than sockets. STT takes raw 16 kHz mono Float32 PCM (what the page already
// holds) and answers { text }. TTS takes { text } and answers a WAV file.
//
//   STT  engine=cohere (default) -> Cohere cloud, else AssemblyAI, else 503
//   TTS  OpenVoice V2 local if up, else ElevenLabs; 503 if neither is configured
app.post('/api/voice/stt',
  express.raw({ type: '*/*', limit: '8mb' }),
  async (req, res) => {
    const engine = String(req.query.engine || 'cohere');
    const lang = req.query.lang ? String(req.query.lang) : undefined;
    const pcm = Buffer.isBuffer(req.body) ? req.body : Buffer.alloc(0);
    if (!pcm.length || pcm.length % 4 !== 0) {
      return res.status(400).json({ error: 'body must be raw Float32 PCM (16 kHz mono)' });
    }
    const samples = new Float32Array(Uint8Array.from(pcm).buffer); // copy: a pool buffer may be unaligned

    if (engine === 'cohere' || engine === 'cohere-nano') {
      if (lang && !cohereLanguages().includes(lang)) {
        return res.status(400).json({ error: 'language-not-supported', languages: cohereLanguages() });
      }
      try {
        // One on-device attempt only when a key is truly absent and COHERE_LOCAL is on.
        const heard = await transcribeCohere(samples, lang, undefined, {
          useLocalIfNoKey: !cohereKey() && process.env.COHERE_LOCAL === '1',
        });
        return res.json({ text: heard.text, engine: 'cohere' });
      } catch (err) {
        const local = String(err?.message || '').includes('cohere-key-missing')
          ? 'no Cohere key (set COHERE_API_KEY or COHERE_LOCAL=1)'
          : String(err?.message || err);
        // Fall through to AssemblyAI when it is configured, so a key-less host still talks.
        if (!process.env.ASSEMBLYAI_API_KEY) return res.status(503).json({ error: local });
        console.warn('[voice.stt] cohere failed, falling back to AssemblyAI:', local);
      }
    } else if (engine !== 'assemblyai') {
      return res.status(400).json({ error: 'unknown speech-to-text engine' });
    }

    const text = await asrAssembly(pcm);
    if (text == null) return res.status(503).json({ error: 'no speech-to-text provider available' });
    res.json({ text, engine: 'assemblyai' });
  });

app.post('/api/voice/tts', async (req, res) => {
  const text = String(req.body?.text || '').trim();
  if (!text) return res.status(400).json({ error: 'text is required' });
  if (text.length > 2_000) return res.status(413).json({ error: 'text is longer than 2000 chars' });
  const voice = req.body?.voice ? String(req.body.voice) : undefined;
  let b64;
  try {
    b64 = await synthesize(text, voice);
  } catch (err) {
    console.error('[voice.tts] failed:', err?.message || err);
    return res.status(502).json({ error: String(err?.message || err) });
  }
  if (!b64) {
    return res.status(503).json({ error: 'no TTS provider available (start OpenVoice on :9090 or set ELEVENLABS_API_KEY)' });
  }
  // OpenVoice replies WAV; ElevenLabs replies MP3. Label the bytes honestly so
  // a player (and the browser) can pick the right decoder.
  const buf = Buffer.from(b64, 'base64');
  const wav = buf.subarray(0, 4).toString('latin1') === 'RIFF';
  res.setHeader('content-type', wav ? 'audio/wav' : 'audio/mpeg');
  res.setHeader('content-length', String(buf.length));
  res.setHeader('cache-control', 'no-store');
  res.send(buf);
});
```

---

## 6. 붙인 뒤 확인

```bash
cd /Users/brianyeon/CodeGPT/openjavis-live
npx vitest run server/cohere.test.ts          # 8 passed
node --check server/index.js                  # 구문 OK
PORT=8177 node server/index.js                # 기동
```

> 파일 확장자 주의: `cohere.ts` 안의 import는 `./cohere-shared.ts`, `index.js`의 import는
> `./voice/cohere.ts` 입니다. Node가 `.ts`를 직접 타입 제거해서 실행하므로 이렇게 써야 합니다.
