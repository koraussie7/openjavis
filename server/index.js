// Server entry. Serves the cloned page on http://localhost:8080 and runs a WebSocket on /ws
// that follows the same wire format as the original Jev-Interaction demo.
//
// Endpoints (mirroring the original):
//   GET  /                      -> public/index.html
//   GET  /api/profiles          -> persona list (the cards under the orb)
//   GET  /api/health            -> ready/providers snapshot
//   GET  /api/settings          -> setup form descriptor (all four steps ready in the clone)
//   POST /api/settings/detect   -> key->provider guess (always returns nothing useful; the form is readonly)
//   POST /api/settings          -> save settings (no-op; the clone is read-only)
//   POST /api/settings/test     -> test a step (always ok)
//   POST /api/call-report       -> the beacon the client fires on failure; just log it
//   WS   /ws                    -> call session (see session.js)
//
// The clone does not include the original's Jev judge / LLM / ASR / TTS providers; the page
// still talks the same protocol and the simulated session in session.js produces the same
// event stream so the UI renders identically.

// Load .env from the project root before anything else reads process.env.
// In production the values can also be passed via the systemd unit / docker-compose;
// dotenv will not overwrite anything that's already set in the environment.
import 'dotenv/config';

import express from 'express';
import { WebSocketServer } from 'ws';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import { CallSession } from './session.js';
import { settingsPayload, healthPayload } from './settings.js';
import { listProfiles, findProfile, replaceAll, applyEdit } from './profiles.js';
import { createCursorRouter } from './cursor.js';
import {
  connect as toonstoreConnect,
  disconnect as toonstoreDisconnect,
  isReady as toonstoreReady,
  health as toonstoreHealth,
} from './adapters/toonstore.js';
import { warmLocalLLM } from './adapters.js';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const PUBLIC_DIR = path.resolve(__dirname, '..', 'public');
const PORT = Number(process.env.PORT) || 8080;

const app = express();

// When sitting behind Cloudflare (or any reverse proxy), trusting `X-Forwarded-*` lets
// `req.protocol` resolve to https and `req.hostname` resolve to lyra.privseai.com, which
// matters for the WebSocket URL the client constructs (`wss://...`). Only trust the first hop.
app.set('trust proxy', 1);
app.disable('x-powered-by');

app.use(express.json({ limit: '64kb' }));
app.use(express.static(PUBLIC_DIR, { index: 'index.html', extensions: ['html'] }));

// Cursor 코드 편집/채팅/터미널 API 라우트 마운트
const cursorRouter = createCursorRouter();
await cursorRouter.routes(app);

// --- REST ---------------------------------------------------------------

app.get('/api/profiles', (_req, res) => listProfiles().then((p) => res.json(p)).catch((e) => res.status(500).json({ detail: String(e) })));

app.get('/api/health', async (_req, res) => {
  const base = healthPayload();
  const ts = await toonstoreHealth();
  res.json({ ...base, toonstore: ts });
});

// Persona editor: GET returns the whole list; PUT replaces; PATCH applies a partial edit.
// The editor UI uses PATCH so a single field change does not race against an unsaved one.
app.put('/api/profiles', async (req, res) => {
  if (!Array.isArray(req.body)) return res.status(400).json({ detail: 'expected an array of personas' });
  const saved = await replaceAll(req.body);
  res.json(saved);
});
app.patch('/api/profiles', async (req, res) => {
  const { add = [], edit = [], remove = [] } = req.body || {};
  const saved = await applyEdit({ add, edit, remove });
  res.json(saved);
});

app.get('/api/settings', (_req, res) => res.json(settingsPayload()));

// In the clone every step is ready and the form is read-only. We still answer the
// /api/settings/detect call so the form's `detect()` does not throw, but the only thing the
// UI does with the answer is highlight a vendor card — harmless if the list is empty.
app.post('/api/settings/detect', (req, res) => {
  const { node } = req.body || {};
  res.json({ candidates: [] });
});

app.post('/api/settings', (_req, res) => res.json({ ok: true, health: healthPayload() }));

app.post('/api/settings/test', (_req, res) =>
  res.json({ ok: true, ms: 18 }),
);

// Tiny in-memory buffer of the last few failure beacons, useful when running locally.
const REPORTS = [];
app.post('/api/call-report', (req, res) => {
  REPORTS.push({ at: Date.now(), body: req.body });
  if (REPORTS.length > 50) REPORTS.shift();
  res.json({ ok: true });
});
app.get('/api/call-report', (_req, res) => res.json(REPORTS));

// --- WebSocket ----------------------------------------------------------

const HOST = process.env.HOST || '0.0.0.0';
const server = app.listen(PORT, HOST, async () => {
  console.log(`Lyra · Jev-Interaction clone listening on http://${HOST}:${PORT}`);
  // 로컬 LLM 콜드 스타트 회피: 부팅 시 백그라운드 warmup
  try { warmLocalLLM(); } catch (e) { /* noop */ }
  // ToonStore 연결 (환경 변수 TOONSTORE_URL 이 없으면 silently skip)
  try {
    await toonstoreConnect();
  } catch (e) {
    console.error('[index] toonstore connect error:', e.message);
  }
});

// Graceful shutdown: toonstore 연결 정리.
process.on('SIGTERM', () => {
  console.log('[index] SIGTERM received, shutting down...');
  toonstoreDisconnect();
  server.close(() => process.exit(0));
});
process.on('SIGINT', () => {
  console.log('[index] SIGINT received, shutting down...');
  toonstoreDisconnect();
  server.close(() => process.exit(0));
});

const wss = new WebSocketServer({ noServer: true });
server.on('upgrade', (req, socket, head) => {
  if (!req.url || !req.url.startsWith('/ws')) { socket.destroy(); return; }
  wss.handleUpgrade(req, socket, head, (ws) => wss.emit('connection', ws, req));
});

wss.on('connection', (ws) => {
  let session = null;
  ws.on('message', async (raw, isBinary) => {
    if (isBinary) {
      // 200 ms PCM16 frames from the browser.
      if (session) session.onFrame(raw);
      return;
    }
    let msg;
    try { msg = JSON.parse(raw.toString()); } catch (e) { return; }
    switch (msg.type) {
      case 'start': {
        const profile = await findProfile(msg.profile);
        if (!profile) {
          ws.send(JSON.stringify({ type: 'error', what: 'start', text: 'persona not found' }));
          break;
        }
        session = new CallSession(ws, profile);
        await session.start();
        session.scheduleHangup();
        break;
      }
      case 'user':
        if (session) await session.onUser(msg.text, msg.partial);
        break;
      case 'decision':
        if (session) session.onDecision(msg);
        break;
      case 'playback':
      case 'heard':
        // The client tells us when playback starts / stops and what the user heard of a line.
        // The clone does not act on these but we accept them so the wire stays compatible.
        break;
      case 'frame':
        // Camera frames are dropped: the clone runs without vision by default.
        break;
      default:
        // Unknown message types are ignored so the client and server can evolve separately.
        break;
    }
  });
  ws.on('close', () => { if (session) session.close(); });
});
