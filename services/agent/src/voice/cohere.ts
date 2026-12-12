// The API speech-to-text engine of the STT stage: Cohere Transcribe 2.0 Nano.
// Ported here from the Jev-Interaction clone's server/adapters.js, where it ran
// a VAD-chunked socket of its own. This agent already holds the utterance: the
// VAD (the browser) ends the turn and posts the whole thing to /voice/stt, so
// this module only wraps those samples and asks Cohere once. It is a file-upload
// model (POST /v2/audio/transcriptions), not a streaming socket — the batch
// call and the socket's final both come through here.
//
// The key is a secret setting (packages/db getSetting, encrypted), saved from
// Settings; COHERE_API_KEY is the fallback for a host that sets it in the env.
import { COHERE_STT_ENDPOINT, COHERE_STT_KEY_SETTING, COHERE_STT_LANGS, COHERE_STT_MODEL } from "@openlive/shared/speech/cohere";
import { getSetting } from "@openlive/db";
import { SAMPLE_RATE } from "./pcm.js";
import type { Heard } from "./native-worker.js";

/** 15 s, the clone's default: a slow upload or a wedged endpoint fails the turn
 *  rather than leave the user waiting on a reply that will not come. */
const TIMEOUT_MS = 15_000;
/** The agent refuses more than 60 s per request (routes.ts STT_MAX_BYTES); the
 *  cloud call gets the same ceiling. */
const MAX_BYTES = 60 * SAMPLE_RATE * 4;

export const cohereKey = (): string | null => (getSetting(COHERE_STT_KEY_SETTING) ?? process.env.COHERE_API_KEY ?? "").trim() || null;
export const cohereLanguages = () => COHERE_STT_LANGS;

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
  view.setUint32(16, 16, true);           // fmt chunk size
  view.setUint16(20, 1, true);            // PCM
  view.setUint16(22, 1, true);            // mono
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * 2, true); // byte rate
  view.setUint16(32, 2, true);            // block align
  view.setUint16(34, 16, true);           // bits per sample
  write(36, "data");
  view.setUint32(40, data, true);
  for (let i = 0; i < samples.length; i++) {
    const s = Math.max(-1, Math.min(1, samples[i]!));
    // `s > 0`, not `s < 0`: a sample of -0 must land on the negative side too.
    view.setInt16(44 + i * 2, s > 0 ? s * 0x7fff : s * 0x8000, true);
  }
  return out;
}

/** When there is no API key, run the model on this machine instead of failing.
 *  Off by default so a key-less host keeps the explicit "cohere-key-missing". */
interface TranscribeOptions { useLocalIfNoKey?: boolean }

/** On-device transcription through `cohere_local.py`, in a child process: the
 *  450M model must not block the agent's event loop, and a crash stays in the
 *  child. stdin carries the WAV, stdout carries one JSON object. */
async function transcribeCohereLocal(samples: Float32Array, lang: string, signal?: AbortSignal): Promise<Heard> {
  const { spawn } = await import("node:child_process");
  const wav = wavFromFloat32(samples);
  const out: string[] = [];
  const err: string[] = [];
  await new Promise<void>((resolve, reject) => {
    const py = spawn(process.env.PYTHON || "python3", [new URL("./cohere_local.py", import.meta.url).pathname, "--lang", lang], { stdio: ["pipe", "pipe", "pipe"] });
    const timer = setTimeout(() => { py.kill("SIGKILL"); reject(new Error("local cohere timed out")); }, 180_000);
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
 *  Cohere transcribes (`cohereLanguages`); the caller refuses the rest. Word
 *  timings are not asked for: the response has none, so `at` is left off. */
export async function transcribeCohere(samples: Float32Array, lang: string | undefined, signal?: AbortSignal, options?: TranscribeOptions): Promise<Heard> {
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
