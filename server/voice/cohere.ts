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
