import type { NextConfig } from "next";
import { join } from "node:path";

// CSP for the app. The canvas renders model-authored HTML DIRECTLY in the app
// document (no iframe), so its scripts run in-origin — connect-src is the main
// exfiltration fence, object-src/frame-src none block plugin/iframe escapes.
//
// Live voice runs on-device AI models (Whisper / Kokoro / smart-turn) via
// transformers.js + onnxruntime-web: the weights download from the Hugging Face
// hub, the ort runtime instantiates WebAssembly (needs 'wasm-unsafe-eval') and
// spins up blob: workers/modules. So connect-src must allow the model hosts and
// blob:, and script/worker-src must allow blob:.
// ponytail: this widens the canvas-script exfiltration surface to the HF/jsdelivr
// hosts (not arbitrary). Acceptable pre-launch; to fully re-fence, proxy model
// downloads through a same-origin /api route with a host allowlist.
// VAD assets are vendored same-origin (public/vad); jsdelivr stays allowed only
// because transformers.js can fall back to it for its own ort wasm loader.
const MODEL_HOSTS = "https://huggingface.co https://*.huggingface.co https://*.hf.co https://cdn.jsdelivr.net";
// Live voice connects to the agent over a WebSocket. Desktop/dev: directly to the
// agent port on loopback, which the desktop app picks at launch, so any loopback
// port is allowed. A baked NEXT_PUBLIC_LIVE_WS_URL elsewhere stays allowed too.
const LOOPBACK_WS = "ws://localhost:* ws://127.0.0.1:*";
const LIVE_WS = (() => {
  const raw = process.env.NEXT_PUBLIC_LIVE_WS_URL || `ws://localhost:${process.env.AGENT_PORT || 8790}`;
  try { return new URL(raw).origin; } catch { return "ws://localhost:8790"; }
})();
// React's dev mode needs 'unsafe-eval' (callstack reconstruction); prod never
// does. Add it in development only so the strict prod CSP stays tight.
const DEV_EVAL = process.env.NODE_ENV !== "production" ? " 'unsafe-eval'" : "";
const CSP = [
  "default-src 'self'",
  "img-src 'self' data: blob:",
  "media-src 'self' blob:",
  `connect-src 'self' blob: data: ${LOOPBACK_WS} ${LIVE_WS} ${MODEL_HOSTS}`,
  "worker-src 'self' blob:",
  "object-src 'none'",
  // Jev 음성 대화는 같은 오리진의 /api/voice/jev/ 를 iframe 으로 내장한다.
  // 그 경로만 허용하고 나머지 프레임은 계속 막는다(원래 보안 의도 유지).
  "frame-src 'self'",
  "style-src 'self' 'unsafe-inline'",
  // onnxruntime-web + vad-web load their wasm-loader scripts from jsdelivr.
  `script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'${DEV_EVAL} blob: https://cdn.jsdelivr.net https://static.cloudflareinsights.com`,
].join("; ");

const config: NextConfig = {
  // Self-contained server output for the Electron desktop build.
  output: "standalone",
  // The UI uses no next/image, so skip Next's image optimizer — that drops the
  // native `sharp` dep, which (a) is arch-specific and blocks the universal macOS
  // build and (b) just bloats the bundle here.
  images: { unoptimized: true },
  // Transpile our workspace TS packages; keep native deps out of the bundle.
  transpilePackages: ["@openlive/db", "@openlive/shared", "@openlive/harness", "@openlive/flow-store"],
  // Pin the workspace root so file tracing is deterministic in the monorepo.
  turbopack: { root: join(import.meta.dirname, "..", "..") },
  outputFileTracingRoot: join(import.meta.dirname, "..", ".."),
  async headers() {
    return [{ source: "/:path*", headers: [{ key: "Content-Security-Policy", value: CSP }] }];
  },
  // Dev server behind the Cloudflare Tunnel: the browser's Origin is the public
  // host, not localhost, so Next blocks /_next/* and /__nextjs_font/* as
  // cross-origin dev resources (403) and the client bundle never boots — the page
  // renders but nothing hydrates. List the hosts the tunnel serves.
  // Only affects `next dev`; a production build ignores it.
  allowedDevOrigins: [
    "openjavis.privseai.com",
    "openjavis.golive.wiki",
    "openlive.golive.wiki",
  ],
};

export default config;
