/// <reference lib="webworker" />
// Runs the heavy on-device voice models OFF the main thread so the orb/UI stay
// smooth: Whisper (STT) + Kokoro (TTS) on WebGPU/WASM via transformers.js.
// Smart-Turn runs in turn.worker.ts, so end-of-turn never waits here. When a
// native engine on the agent is selected, its in-browser counterpart is not
// loaded up front, only lazily as the fallback. GPU work is
// serialized. Models download from the hub on first load, then the browser Cache
// API keeps them across sessions. Every message carries `allow`, the hub URLs the
// person agreed to download; a load that would fetch any other file refuses.
import { pipeline, env, LogLevel } from "@huggingface/transformers";
import { KokoroTTS } from "kokoro-js";
import * as ort from "onnxruntime-web/webgpu";
import type { Supertonic } from "@openlive/shared/speech/supertonic";
import { loadSupertonic } from "./supertonic";
import { whisperMaxTokens } from "./pipelineConfig";
import { KOKORO_REPO, ModelsNotDownloaded, refuseUnagreed, voiceWeights, whisperWeights } from "./weights";
import { trimSilence, KEEP_S } from "@openlive/shared/speech/trim";

env.allowLocalModels = false; // fetch from the hub, then cache
// Route transformers.js downloads through our same-origin /hf proxy so phones
// that cannot reach huggingface.co still work. remotePathTemplate is the hub's
// default: {model}/resolve/{revision}/{file}.
// kokoro-js/transformers.js conventions: remoteHost needs a trailing slash and
// remotePathTemplate is "{model}/resolve/{revision}/" (NO {file} - the filename
// is appended by the loader). {model} expands to the repo id, {revision} to the
// branch/commit.
env.remoteHost = `${self.location.origin}/hf/`;
// Serve the models from our own origin (/models/, pre-fetched on the Mac) so the
// phone loads them WITHOUT downloading from the hub. localModelPath is joined as
// `${localModelPath}/${model}/resolve/${revision}/${file}` when allowLocalModels
// is on, so mirror that layout under /models.
env.allowLocalModels = true;
// Cache name must match what weights.ts prefill writes to ("transformers-cache",
// the library default). Kept explicit so they can't drift.
env.cacheKey = "transformers-cache";
env.localModelPath = `${self.location.origin}/models`;
env.remotePathTemplate = "{model}/resolve/{revision}/";
env.useBrowserCache = true;   // persist weights in the Cache API across sessions
ort.env.wasm.numThreads = 1;  // single-thread → no cross-origin-isolation needed
// Serve the ORT wasm runtime from our own origin (/vad/, copied into public).
// WebGPU needs the JSEP build (it carries webgpuInit); WASM uses the plain one.
// Both instances — ours (supertonic) and the one transformers.js/kokoro bundle —
// must agree, so set both from one helper whenever the device is known.
const setWasmPaths = (device: "webgpu" | "wasm") => {
  // 1.31 webgpu bundle uses asyncify wasm; wasm uses plain simd-threaded.
  const suffix = device === "webgpu" ? ".asyncify" : "";
  const wasm = `${self.location.origin}/vad/ort-wasm-simd-threaded${suffix}.wasm`;
  const mjs = `${self.location.origin}/vad/ort-wasm-simd-threaded${suffix}.mjs`;
  ort.env.wasm.wasmPaths = { wasm, mjs };
  // transformers.js / kokoro-js bundle their OWN onnxruntime-web instance and read
  // env.backends.onnx.wasm.wasmPaths (default = jsdelivr CDN, blocked by our CSP).
  // transformers.js only honors an OBJECT {wasm, mjs} here (a string falls back
  // to the jsdelivr CDN).
  (env.backends.onnx.wasm as { wasmPaths: { wasm: string; mjs: string } }).wasmPaths = { wasm, mjs };
};
setWasmPaths("wasm"); // safe default until msg.load names the device
// ORT's "some nodes were not assigned to the preferred execution providers" is
// a placement notice on every WebGPU load, yet it lands in the console as an error.
env.logLevel = LogLevel.ERROR;
ort.env.logLevel = "error";

// The Whisper checkpoint comes from the main thread (whisperCheckpoint in
// pipelineConfig.ts): English-only `.en` builds for English, which reject a
// `language` arg, and multilingual builds for everything else, which get the
// session language pinned so they never auto-detect wrong.
const sttIsMultilingual = (model: string) => !model.endsWith(".en");
// fp32 for the whole large model would blow past sane GPU memory — the standard
// transformers.js split (fp16 encoder + q4 decoder) keeps it ~1.6 GB on disk.
const sttDtype = (model: string, dtype: string) =>
  model.includes("large-v3-turbo") ? { encoder_model: "fp16", decoder_model_merged: "q4" } : dtype;
const VOICE = "af_heart";

type Device = "webgpu" | "wasm";
let asr: any = null;
let asrModel = "";           // the checkpoint `asr` holds
let asrMultilingual = false; // multilingual models take (and need) a pinned language
let tts: any = null;              // Kokoro (lazy when Supertonic is the pick)
let supertonic: Supertonic | null = null;
let deviceTier: Device = "wasm";

// One in-flight loader per engine so a mid-call engine switch never races two
// downloads of the same weights.
let whisperLoading: Promise<void> | null = null;
let kokoroLoading: Promise<void> | null = null;
let supertonicLoading: Promise<void> | null = null;
const taggedTts = (p: any) => post({ type: "progress", data: { ...p, model: "tts" } });
// A language switch mid-call can ask for another checkpoint: the old one is
// released once the jobs queued on it are done, before the new one loads, so
// two Whisper models never share the GPU.
async function ensureWhisper(id: string, allow: ReadonlySet<string>, progress_callback?: (p: any) => void): Promise<void> {
  if (asr && asrModel === id) return;
  await whisperLoading?.catch(() => {});
  if (asr && asrModel === id) return;
  // Before the old checkpoint goes: a refused switch keeps hearing with it.
  await refuseUnagreed(whisperWeights(id, deviceTier), allow);
  if (asr && asrModel === id) return;
  if (asr) { const old = asr; asr = null; asrModel = ""; await serial(async () => old.dispose?.()).catch(() => {}); }
  whisperLoading ??= pipeline("automatic-speech-recognition", id, { device: deviceTier, dtype: sttDtype(id, "q8") as never /* q8 everywhere: keeps Whisper ~39MB (encoder 9.7MB + decoder 29.3MB) so it fits Cloudflare's 100MB cap on phones */, progress_callback })
    .then((p: any) => { asr = p; asrModel = id; asrMultilingual = sttIsMultilingual(id); }).finally(() => { whisperLoading = null; });
  return whisperLoading;
}
const pinned = (lang: string) => (asrMultilingual ? { language: lang, task: "transcribe" } : undefined);
function ensureKokoro(allow: ReadonlySet<string>): Promise<void> {
  if (tts) return Promise.resolve();
  kokoroLoading ??= refuseUnagreed(voiceWeights("kokoro", deviceTier), allow).then(() => KokoroTTS.from_pretrained(KOKORO_REPO, { device: deviceTier, dtype: deviceTier === "webgpu" ? "fp32" : "q8", progress_callback: taggedTts }))
    .then((t: any) => { tts = t; }).finally(() => { kokoroLoading = null; });
  return kokoroLoading;
}
function ensureSupertonic(allow: ReadonlySet<string>): Promise<void> {
  if (supertonic) return Promise.resolve();
  supertonicLoading ??= refuseUnagreed(voiceWeights("supertonic", deviceTier), allow).then(() => loadSupertonic(deviceTier, taggedTts))
    .then((s) => { supertonic = s; }).finally(() => { supertonicLoading = null; });
  return supertonicLoading;
}

// Serialize inference so two jobs never fight for the GPU.
let chain: Promise<void> = Promise.resolve();
const serial = <T>(fn: () => Promise<T>): Promise<T> =>
  new Promise<T>((resolve, reject) => { chain = chain.then(() => fn().then(resolve, reject)).catch(() => {}); });

const post = (m: any, transfer?: Transferable[]) => (self as any).postMessage(m, transfer ?? []);

self.onmessage = async (e: MessageEvent) => {
  const msg = e.data;
  const allow = new Set<string>(msg?.allow ?? []);
  try {
    if (msg.type === "load") {
      deviceTier = msg.device;
      setWasmPaths(deviceTier); // WebGPU → JSEP wasm (webgpuInit), WASM → plain
      // Tag each file's progress with the model it belongs to so the UI can show a
      // per-model breakdown ("Speech recognition", "Voice", "Turn-taking").
      const tagged = (model: "stt" | "tts") => (p: any) => post({ type: "progress", data: { ...p, model } });
      if (msg.whisper) await ensureWhisper(msg.whisperModel, allow, tagged("stt"));
      // Load only the SELECTED TTS engine up front; the other loads on a
      // mid-call engine switch, once its download is agreed to.
      if (msg.ttsEngine === "supertonic") await ensureSupertonic(allow);
      else if (!msg.ttsNative) await ensureKokoro(allow);
      // Warm up (compiles WebGPU shaders) so the first real turn isn't janky.
      try { if (asr) await asr(new Float32Array(16000), pinned(msg.lang)); } catch { /* */ }
      try { if (supertonic) await supertonic.synthesize("Hi.", msg.ttsVoice || "M1", 1, "en"); else if (tts) await tts.generate("Hi.", { voice: VOICE }); } catch { /* */ }
      post({ type: "ready", whisper: asrModel });
    } else if (msg.type === "stt") {
      await ensureWhisper(msg.model, allow); // outside `serial`: a fallback download must not stall speech
      const [run, opts] = [asr, { ...pinned(msg.lang), max_new_tokens: whisperMaxTokens(msg.audio.length) }]; // this checkpoint, even if a later utterance swaps it
      const text = await serial(async () => String((await run(msg.audio, opts))?.text ?? "").trim());
      post({ type: "result", id: msg.id, text });
    } else if (msg.type === "tts") {
      // Outside `serial` too: a download agreed to mid-call must not stall the voice speaking meanwhile.
      await (msg.engine === "supertonic" ? ensureSupertonic(allow) : ensureKokoro(allow));
      const { audio, sampleRate } = await serial(async () => {
        // engine/voice/speed come from the user's pipeline config, read fresh per
        // sentence — an engine switch applies to the very next spoken sentence.
        if (msg.engine === "supertonic") {
          const audio = await supertonic!.synthesize(msg.text, msg.voice || "M1", msg.speed || 1, msg.lang || "en");
          return { audio: trimSilence(audio, supertonic!.sampleRate, ...KEEP_S.supertonic), sampleRate: supertonic!.sampleRate };
        }
        const a = await tts.generate(msg.text, { voice: msg.voice || VOICE, speed: msg.speed || 1 });
        return { audio: trimSilence(a.audio as Float32Array, a.sampling_rate as number, ...KEEP_S.kokoro), sampleRate: a.sampling_rate as number };
      });
      post({ type: "result", id: msg.id, audio, sampleRate }, [audio.buffer]);
    }
  } catch (err: any) {
    post({ type: "error", id: msg?.id ?? null, message: String(err?.message ?? err), ...(err instanceof ModelsNotDownloaded && { missing: err.missing }) });
  }
};
