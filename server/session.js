// The call session. Three modes selected by the JEV_MODE environment variable:
//
//   sim  (default) — fully simulated: opens / continuations from the persona YAML,
//                    canned "mm-hm" listening sounds, a rule-based judge. No network
//                    calls; the page renders identically to a live session.
//   llm            — judge still simulated, but the agent's spoken lines come from an
//                    OpenAI-compatible chat completion endpoint (LLM_BASE_URL / KEY /
//                    MODEL). Useful for trying the UI without Jev API access yet.
//   full           — judge / LLM / ASR / TTS are all real adapters (stubs today; swap
//                    in the upstream Python adapters by replacing server/adapters.js).
//
// Wire protocol with the page is unchanged: start, line, stop, decision, user, pace,
// listen, finish_line, hangup, busy, queue, ready, persona, error — and 16 kHz PCM16
// audio frames on the same socket.

import { WebSocket } from 'ws';
import { decodePcm, generateTone } from './audio.js';
import { judge, llm, routeLLM, tts, createAsrStream } from './adapters.js';
import {
  connect as toonstoreConnect,
  isReady as toonstoreReady,
  sessionGet as toonstoreSessionGet,
  sessionSet as toonstoreSessionSet,
  sessionDel as toonstoreSessionDel,
} from './adapters/toonstore.js';

const MODE = (process.env.JEV_MODE || 'sim').toLowerCase();
const LLM_ENABLED = MODE === 'llm' || MODE === 'full';
const REAL_TTS = MODE === 'full';
const REAL_ASR = MODE === 'full';

// ToonStore 세션 TTL (초): 기본 24시간. 미설정 시 toonstore adapter 기본값(없음) 사용.
const TOONSTORE_SESSION_TTL_SEC = Number(process.env.TOONSTORE_SESSION_TTL_SEC || '86400');

// Locale-aware canned lines used when a persona's YAML carries no openings /
// continuations (the seeded personas don't), so every persona can still hold a
// conversation in sim / llm mode.
const OPENING_TEXT = {
  en: "Hi — I'm {name}. What's on your mind?",
  ko: '안녕하세요, {name}입니다. 어떤 이야기를 해볼까요?',
};
const CONTINUATION_TEXT = {
  en: ['Mm-hm.', 'Right, go on.', "I'm with you.", 'Okay — tell me more.', 'That makes sense.', 'Sure, what next?'],
  ko: ['네, 계속 말씀해 주세요.', '그렇군요.', '듣고 있어요.', '맞아요, 더 말해 주세요.', '음, 그렇네요.'],
};

export class CallSession {
  constructor(ws, profile) {
    this.ws = ws;
    this.profile = profile;        // full YAML shape: openings, continuations, listening_sounds, policies, ...
    this.gen = 0;
    this.queue = [];
    this.speaking = false;
    this.talking = false;
    this.thinkingUntil = 0;
    this.lastDecisionAt = 0;
    this.lastPartial = '';
    this.lastUserEndAt = 0;
    this.lastUserText = '';
    // openedAt starts at 0 (falsy): a fresh session still owes its greeting.
    // It is set to a timestamp once the opening line fires, so shouldReply
    // will not greet a second time.
    this.openedAt = 0;
    this.quietSince = 0;
    // Track the user turn we've already replied to, so we only take one agent
    // turn per user turn. Set to lastUserEndAt when we enqueue a reply.
    this.repliedToUserTurnAt = 0;
    this.history = [];             // for LLM mode: [{role, content}]
    this.tickHandle = null;
    this.ended = false;
    this.asr = null;               // ASR stream handle (resolved by adapters.js from env keys)
    this._generating = false;      // routeLLM 생성이 진행 중인지 (중복 생성 방지)
    this.sessionId = `${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
    this._toonstoreLoaded = false;

    // Simulated ASR (any mode without a real ASR stream): a tiny energy VAD
    // turns the mic frames the browser streams into committed user turns, so a
    // voice call actually advances even with mock providers. Without this the
    // page only sends binary PCM frames, nothing produces a user turn, and the
    // agent never replies after it opens.
    this._speechRun = 0;           // consecutive voiced 200 ms frames
    this._silenceRun = 0;          // consecutive silent 200 ms frames
    this._frameMs = 200;           // client sends 200 ms PCM frames
  }

  async start() {
    this.send({ type: 'ready' });
    this.send({ type: 'persona', name: this.profile.name, accent: this.profile.accent || '#8ab4ff' });
    this.send({ type: 'pace', pace: 'normal', probs: { normal: 0.7, patient: 0.15, narrate: 0.05, eager: 0.10 } });
    this.thinkingUntil = performance.now() + 600;
    this.tickHandle = setInterval(() => this.tick(), 200);

    // Open the realtime ASR stream (AssemblyAI v3, or ElevenLabs as fallback).
    // The browser is already sending raw
    // 16 kHz PCM16 LE frames; we forward each one to `feed()` and let the
    // stream's `onPartial` / `onCommitted` callbacks push transcripts back
    // through `onUser()`, which already drives the rest of the loop.
    if (REAL_ASR) {
      this.asr = createAsrStream({
        onPartial: (text) => { if (!this.ended) this.onUser(text, true); },
        onCommitted: (text) => { if (!this.ended) this.onUser(text, false); },
        onError: (msg) => {
          console.error('[session.asr]', msg, '\n  stack:', new Error('asr onError trace').stack);
          if (!this.ended) this.send({ type: 'error', where: 'asr', message: msg });
        },
      }) || null;
    }

    // ToonStore 연결 + 이전 대화 기록 로드 (키가 unset 이면 silently skip)
    if (toonstoreReady() || (await toonstoreConnect())) {
      const prev = await toonstoreSessionGet(this.sessionId);
      if (Array.isArray(prev) && prev.length > 0) {
        this.history = prev.slice(-12); // 메모리 상한과 동일하게 최근 12턴만 유지
        console.log(`[session.toonstore] loaded ${this.history.length} prior turns for ${this.sessionId}`);
      }
    }
    this._toonstoreLoaded = true;
  }

  onFrame(buf) {
    const level = decodePcm(buf);
    this.lastLevel = level;
    this.lastFrameAt = performance.now();
    const talking = level > 0.05;
    this.talking = talking;

    // Real ASR (full mode) owns turn-taking: forward the frame and let its
    // onPartial / onCommitted callbacks drive onUser().
    if (this.asr) { this.asr.feed(buf); return; }

    // Simulated ASR: a run of voiced frames followed by ~600 ms of silence is
    // one committed user turn. Speech shorter than 400 ms is treated as noise.
    if (talking) {
      this._speechRun++;
      this._silenceRun = 0;
    } else if (this._speechRun > 0) {
      this._silenceRun++;
      if (this._silenceRun * this._frameMs >= 600) {
        if (this._speechRun * this._frameMs >= 400) {
          const ko = this.profile.language === 'ko';
          this.onUser(ko ? '(음성)' : '(voice)', false);
        }
        this._speechRun = 0;
        this._silenceRun = 0;
      }
    }
  }

  async onUser(text, partial) {
    this.lastPartial = text;
    if (partial) {
      this.send({ type: 'user', text, partial: true });
      return;
    }
    this.send({ type: 'user', text, partial: false });
    this.lastUserEndAt = performance.now();
    this.lastUserText = text;
    this.talking = false;
    this.history.push({ role: 'user', content: text });
    if (this.history.length > 12) this.history.shift();
    if (this._toonstoreLoaded) await toonstoreSessionSet(this.sessionId, this.history, { ttlSec: TOONSTORE_SESSION_TTL_SEC });
    const delay = 700 + Math.random() * 400;
    setTimeout(() => this.decide('user_done'), delay);
  }

  onDecision(/* payload */) { /* server-driven */ }

  scheduleHangup(ms = 60000) {
    setTimeout(() => { if (!this.ended) { this.send({ type: 'hangup' }); this.close(); } }, ms);
  }

  close() {
    if (this.ended) return;
    this.ended = true;
    clearInterval(this.tickHandle);
    if (this.asr) {
      try { this.asr.close(); } catch (e) { /* race */ }
      this.asr = null;
    }
    try { this.ws.close(); } catch (e) { /* already closed */ }
  }

  // ---------- the loop ----------
  async tick() {
    if (this.ended) return;
    const now = performance.now();

    // 1) Interruption: agent mid-line, user starts talking.
    if (this.speaking && this.talking) {
      const j = await judge(this.lastPartial, this.profile, 'floor', {
        isUserSpeaking: true,
        history: this.history,
        lastPartial: this.lastPartial,
      });
      const action = j?.action || 'carry_on';
      this.send({ type: 'decision', what: 'floor', action, probs: j?.probs });
      if (j?.pace) this.send({ type: 'pace', pace: j.pace, probs: j.probs });
      if (action === 'yield') {
        this.send({ type: 'stop' });
        this.speaking = false;
        this.playListen();
      }
    }

    // 2) Pick up a turn when the user has stopped.
    if (!this.speaking && now > this.thinkingUntil) {
      if (this.queue.length === 0 && this.shouldReply(now)) {
        await this.enqueueNextLine();
        // Mark that we've replied to this user turn so shouldReply won't fire
        // again until the next user turn arrives.
        if (this.lastUserEndAt > 0) this.repliedToUserTurnAt = this.lastUserEndAt;
      }
    }

    // 3) Drive the audio queue.
    if (this.queue.length > 0 && !this.speaking) {
      const line = this.queue.shift();
      this.speaking = true;
      this.gen++;
      this.send({ type: 'line', gen: this.gen, text: line.text, audio: line.audio, phase: line.phase || 'final' });
      this.lastLineAt = now;
      setTimeout(async () => {
        if (this.ended) return;
        this.speaking = false;
        const j = await judge(this.lastUserText, this.profile, 'end_of_turn', { history: this.history });
        const go = j?.endOfTurn === true ? true : j?.go !== false;
        const finished = typeof j?.probs?.end_of_turn === 'number'
          ? j.probs.end_of_turn
          : (j?.finished || 0.95);
        this.send({ type: 'decision', what: 'end_of_turn', go, finished, probs: j?.probs });
        if (Math.random() < 0.5 && this.profile.id !== 'support' && this.profile.id !== 'support-ko') this.playListen();
        this.thinkingUntil = now + (line.durationMs || 1500) + 700;
      }, line.durationMs);
    }

    // 4) Pace is set explicitly by the user via choosePace(); no longer
    // rotated on a timer, which used to make the pace chip flicker and
    // the agent feel inconsistent between turns.
  }

  // True when the agent has a turn to take: either the user just finished
  // talking (lastUserEndAt > 0, with the standard 800 ms tail) AND we haven't
  // already replied to that turn, OR we are at the very start of the session
  // and the agent still owes an opening line.
  shouldReply(now) {
    if (now <= this.thinkingUntil) return false;
    if (this.lastUserEndAt > 0) {
      // Only reply once per user turn.
      if (this.repliedToUserTurnAt >= this.lastUserEndAt) return false;
      return now > this.lastUserEndAt + 800;
    }
    return !this.openedAt;       // only fire once at session start
  }

  decide() { /* hooks into real judge when wired */ }

  // ---------- line generation ----------
  //
  // 라우터(routeLLM)가 짧은 요청은 로컬에서 즉답, 긴 요청은 로컬 프리뷰(interim)
  // → 클라우드 최종(final) 순으로 흘려보낸다. 생성은 백그라운드로 돌려 tick 루프가
  // 막히지 않게 하므로, interim 이 도착하면 곧바로 재생을 시작한다.
  async enqueueNextLine() {
    if (this._generating) return;
    const isOpening = this.lastUserEndAt === 0;
    // Greeting 은 여기서 바로 표시해 shouldReply 가 다시 오프닝을 시도하지 않게 한다.
    if (isOpening) this.openedAt = Date.now();
    this._generating = true;
    this._generateLine(isOpening).finally(() => { this._generating = false; });
  }

  // 큐에 라인 추가. fastAudio=true 면 TTS 를 기다리지 않고 톤으로 즉시 넣는다
  // (interim 프리뷰용). 그 외엔 REAL_TTS 일 때 실제 음성을 받아 넣는다.
  _queueLine(text, { phase = 'final', replaceInterim = false, fastAudio = false } = {}) {
    if (replaceInterim) {
      // 아직 재생 전인 interim 라인만 제거 (이미 말한 문장은 유지).
      this.queue = this.queue.filter((l) => l.phase !== 'interim');
    }
    const durationMs = Math.round(text.length * 60 + 600);
    if (fastAudio || !REAL_TTS) {
      const audio = generateTone(220 + Math.random() * 220, durationMs / 1000).toString('base64');
      this.queue.push({ text, audio, durationMs, phase });
      return Promise.resolve();
    }
    return tts(text, this.profile.voice_ref || null).then((audio) => {
      this.queue.push({
        text,
        audio: audio || generateTone(220 + Math.random() * 220, durationMs / 1000).toString('base64'),
        durationMs,
        phase,
      });
    });
  }

  async _generateLine(isOpening) {
    let text = null;
    let interimShown = false;

    if (LLM_ENABLED && this.history.length) {
      try {
        text = await routeLLM(this.history, this.profile, {
          onInterim: (t) => {
            if (this.ended || !t) return;
            interimShown = true;
            // 로컬 프리뷰를 톤으로 즉시 재생해 침묵을 없앤다.
            this._queueLine(t, { phase: 'interim', fastAudio: true });
          },
        });
      } catch (e) {
        console.error('[session.llm] routeLLM failed:', e.message);
      }
    }

    if (!text) {
      const lang = this.profile.language === 'ko' ? 'ko' : 'en';
      const pool = (isOpening ? this.profile.openings : this.profile.continuations) || [];
      if (pool.length) {
        text = pool[Math.floor(Math.random() * pool.length)];
      } else if (isOpening) {
        // No openings[] in the YAML — every persona still greets.
        text = (OPENING_TEXT[lang] || OPENING_TEXT.en).replace('{name}', this.profile.name || 'your assistant');
      } else {
        // No continuations[] either — pick a short, in-character reply so the
        // conversation keeps going instead of the agent going silent.
        const lines = CONTINUATION_TEXT[lang] || CONTINUATION_TEXT.en;
        text = lines[Math.floor(Math.random() * lines.length)];
      }
    }

    // final: interim 을 대체(또는 이어붙임)하고 history 에는 final 만 남긴다.
    await this._queueLine(text, { phase: 'final', replaceInterim: interimShown });
    this.history.push({ role: 'assistant', content: text });
    if (this.history.length > 12) this.history.shift();
    if (this._toonstoreLoaded) await toonstoreSessionSet(this.sessionId, this.history, { ttlSec: TOONSTORE_SESSION_TTL_SEC });
  }

  playListen() {
    const sounds = this.profile.listening_sounds || [];
    if (!sounds.length) return;
    const text = sounds[Math.floor(Math.random() * sounds.length)];
    const durationMs = Math.round(text.length * 70);
    const audio = generateTone(330, durationMs / 1000).toString('base64');
    this.send({ type: 'listen', text, audio, kind: 'in_passing' });
  }

  send(obj) {
    if (this.ws.readyState !== WebSocket.OPEN) return;
    this.ws.send(JSON.stringify(obj));
  }
}
