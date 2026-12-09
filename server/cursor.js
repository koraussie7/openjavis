// server/cursor.js
// Cursor 스타일 코드 편집/채팅/터미널 API
// Jev/Ollaya 판단 레이어를 안전 게이트로 재사용함.

import fs from 'node:fs/promises';
import path from 'node:path';
import { judgeOllaya, JEV_FALLBACK } from './adapters/ollaya.js';

const PROJECT_ROOT = process.cwd();
const MAX_FILE_SIZE = 200 * 1024; // 200KB 안전 장치

// ---------------------------------------------------------------
// 헬퍼: 프로젝트 루트 내부 경로만 허용 (경로遍历 방지)
// ---------------------------------------------------------------
function safeJoin(rel) {
  const resolved = path.resolve(PROJECT_ROOT, rel);
  if (!resolved.startsWith(PROJECT_ROOT + path.sep) && resolved !== PROJECT_ROOT) {
    throw new Error('경로 벗어남');
  }
  return resolved;
}

// ---------------------------------------------------------------
// 파일 트리 (깊이 3까지, node_modules/.git 제외)
// ---------------------------------------------------------------
async function listTree(dir, depth = 0, maxDepth = 3) {
  const entries = [];
  if (depth > maxDepth) return entries;
  let items;
  try { items = await fs.readdir(dir, { withFileTypes: true }); }
  catch { return entries; }
  for (const item of items) {
    const name = item.name;
    if (name === 'node_modules' || name === '.git' || name.startsWith('.')) continue;
    const full = path.join(dir, name);
    const rel = path.relative(PROJECT_ROOT, full);
    if (item.isDirectory()) {
      entries.push({ name, type: 'dir', path: rel, children: await listTree(full, depth + 1, maxDepth) });
    } else {
      entries.push({ name, type: 'file', path: rel });
    }
  }
  return entries.sort((a, b) => (a.type === b.type ? a.name.localeCompare(b.name) : a.type === 'dir' ? -1 : 1));
}

// ---------------------------------------------------------------
// 코드 편집 안전 판단 (Jev/Ollaya)
// ---------------------------------------------------------------
async function judgeCodeEdit({ action, filePath, oldCode, newCode, command, instruction }) {
  const state = JSON.stringify({
    action,
    filePath,
    diffSize: (newCode || '').length - (oldCode || '').length,
    command,
    instruction,
  });

  const questions = [
    {
      id: 'allow',
      type: 'noul',
      question: `이 ${action} 작업을 실행해도 안전한가? (파일 삭제, 시스템 명령, 중요한 설정 변경 포함 여부)`,
    },
    {
      id: 'confidence',
      type: 'confidence',
      question: '위 안전성 판단에 대한 확신도는?',
    },
  ];

  let result = null;
  let source = 'sim';

  try {
    result = await judgeOllaya(state, questions, {});
    source = result?.source ?? 'ollaya';
  } catch (e) {
    source = 'sim';
  }

  const allow = result?.allow ?? true;
  const confidence = result?.confidence ?? 0.5;

  return { allow, confidence, source };
}

// ---------------------------------------------------------------
// Express 라우터 등록 함수
// ---------------------------------------------------------------
export function createCursorRouter() {
  return {
    async routes(app) {

      // ---- 파일 트리 조회 ----
      app.get('/api/cursor/tree', async (req, res) => {
        try {
          const tree = await listTree(PROJECT_ROOT);
          res.json({ ok: true, tree });
        } catch (e) {
          res.status(500).json({ ok: false, error: String(e) });
        }
      });

      // ---- 파일 읽기 ----
      app.get('/api/cursor/file', async (req, res) => {
        try {
          const { file } = req.query;
          if (!file) return res.status(400).json({ ok: false, error: 'file 파라미터 필요' });
          const full = safeJoin(file);
          const stat = await fs.stat(full);
          if (stat.size > MAX_FILE_SIZE) {
            return res.status(413).json({ ok: false, error: '파일이 너무 큽니다 (200KB 초과)' });
          }
          const content = await fs.readFile(full, 'utf-8');
          res.json({ ok: true, path: file, content, size: stat.size });
        } catch (e) {
          res.status(500).json({ ok: false, error: String(e) });
        }
      });

      // ---- 파일 쓰기 (인라인 편집 / Composer) ----
      app.post('/api/cursor/write', async (req, res) => {
        try {
          const { file, content, mode = 'replace' } = req.body || {};
          if (!file) return res.status(400).json({ ok: false, error: 'file 필요' });

          const full = safeJoin(file);

          let oldContent = '';
          try { oldContent = await fs.readFile(full, 'utf-8'); } catch { /* 새 파일 */ }

          const judgment = await judgeCodeEdit({
            action: mode,
            filePath: file,
            oldCode: oldContent,
            newCode: content,
          });

          if (!judgment.allow && judgment.confidence > 0.7) {
            return res.status(403).json({
              ok: false,
              error: 'Jev/Ollaya 안전 판단으로 차단됨',
              judgment,
            });
          }

          await fs.mkdir(path.dirname(full), { recursive: true });
          await fs.writeFile(full, content, 'utf-8');

          res.json({ ok: true, path: file, bytes: content.length, judgment });
        } catch (e) {
          res.status(500).json({ ok: false, error: String(e) });
        }
      });

      // ---- 인라인 편집 (Ctrl+K 스타일) ----
      app.post('/api/cursor/edit', async (req, res) => {
        try {
          const { file, instruction, selection, cursor } = req.body || {};
          if (!file || !instruction) {
            return res.status(400).json({ ok: false, error: 'file과 instruction 필요' });
          }

          const full = safeJoin(file);
          let current = '';
          try { current = await fs.readFile(full, 'utf-8'); } catch { /* 새 파일 */ }

          const judgment = await judgeCodeEdit({
            action: 'edit',
            filePath: file,
            oldCode: current,
            newCode: '',
            instruction,
          });

          if (!judgment.allow && judgment.confidence > 0.7) {
            return res.status(403).json({ ok: false, error: '편집 차단됨', judgment });
          }

          const edited = await applyLLMEdit(current, instruction, selection, cursor);

          await fs.mkdir(path.dirname(full), { recursive: true });
          await fs.writeFile(full, edited, 'utf-8');

          res.json({ ok: true, path: file, content: edited, judgment, diff: computeDiff(current, edited) });
        } catch (e) {
          res.status(500).json({ ok: false, error: String(e) });
        }
      });

      // ---- 코드베이스 채팅 (@파일 참조) ----
      app.post('/api/cursor/chat', async (req, res) => {
        try {
          const { message, files = [], model = 'auto' } = req.body || {};
          if (!message) return res.status(400).json({ ok: false, error: 'message 필요' });

          let context = '';
          for (const f of files) {
            try {
              const full = safeJoin(f);
              const content = await fs.readFile(full, 'utf-8');
              context += `\n--- @${f} ---\n${content}\n`;
            } catch {
              context += `\n--- @${f} --- (읽기 실패)\n`;
            }
          }

          const judgment = await judgeCodeEdit({
            action: 'chat',
            filePath: files.join(',') || '(none)',
            oldCode: context,
            newCode: message,
          });

          const reply = await generateLLMReply(message, context, model);

          res.json({ ok: true, reply, files, contextUsed: !!context.trim(), judgment });
        } catch (e) {
          res.status(500).json({ ok: false, error: String(e) });
        }
      });

      // ---- Composer: 다중 파일 동시 편집 ----
      app.post('/api/cursor/composer', async (req, res) => {
        try {
          const { instruction, files = [] } = req.body || {};
          if (!instruction || !files.length) {
            return res.status(400).json({ ok: false, error: 'instruction과 files 필요' });
          }

          const results = [];
          for (const f of files) {
            try {
              const full = safeJoin(f);
              let current = '';
              try { current = await fs.readFile(full, 'utf-8'); } catch {}

              const judgment = await judgeCodeEdit({
                action: 'composer',
                filePath: f,
                oldCode: current,
                newCode: '',
                instruction,
              });

              if (!judgment.allow && judgment.confidence > 0.7) {
                results.push({ file: f, ok: false, error: '차단됨', judgment });
                continue;
              }

              const edited = await applyLLMEdit(current, instruction);
              await fs.mkdir(path.dirname(full), { recursive: true });
              await fs.writeFile(full, edited, 'utf-8');

              results.push({ file: f, ok: true, bytes: edited.length, judgment });
            } catch (e) {
              results.push({ file: f, ok: false, error: String(e) });
            }
          }
          res.json({ ok: true, results });
        } catch (e) {
          res.status(500).json({ ok: false, error: String(e) });
        }
      });

      // ---- 터미널 명령 자연어 변환 ----
      app.post('/api/cursor/terminal', async (req, res) => {
        try {
          const { instruction, cwd = '.' } = req.body || {};
          if (!instruction) return res.status(400).json({ ok: false, error: 'instruction 필요' });

          const judgment = await judgeCodeEdit({
            action: 'terminal',
            filePath: cwd,
            oldCode: '',
            newCode: '',
            command: instruction,
          });

          if (!judgment.allow && judgment.confidence > 0.7) {
            return res.status(403).json({ ok: false, error: '터미널 명령 차단됨', judgment });
          }

          const command = await generateTerminalCommand(instruction);

          res.json({ ok: true, command, explanation: instruction, judgment });
        } catch (e) {
          res.status(500).json({ ok: false, error: String(e) });
        }
      });

      // ---- 코드베이스 인덱스 (@참조용 파일 목록) ----
      app.get('/api/cursor/index', async (req, res) => {
        try {
          const tree = await listTree(PROJECT_ROOT, 0, 5);
          const files = [];
          function collect(nodes) {
            for (const n of nodes) {
              if (n.type === 'file') files.push(n.path);
              else if (n.children) collect(n.children);
            }
          }
          collect(tree);
          res.json({ ok: true, files, count: files.length });
        } catch (e) {
          res.status(500).json({ ok: false, error: String(e) });
        }
      });
    },
  };
}

// ---------------------------------------------------------------
// LLM 편집/채팅/터미널 (OpenAI 호환 어댑터 재사용)
// ---------------------------------------------------------------
async function fetchJson(url, init = {}, { timeoutMs = 30000 } = {}) {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), timeoutMs);
  try {
    const res = await fetch(url, { ...init, signal: ctrl.signal });
    if (!res.ok) {
      const body = await res.text().catch(() => '');
      throw new Error(`${res.status} ${res.statusText}: ${body.slice(0, 240)}`);
    }
    return await res.json();
  } finally { clearTimeout(timer); }
}

async function applyLLMEdit(current, instruction, selection, cursor) {
  const base = process.env.LLM_BASE_URL || 'https://openrouter.ai/api/v1';
  const key = process.env.LLM_API_KEY || process.env.OPENROUTER_API_KEY || '';
  const model = process.env.LLM_MODEL || 'openai/gpt-4o-mini';
  if (!key) {
    return `${current}\n\n// [Cursor Edit Simulation]\n// Instruction: ${instruction}\n// (실제 편집을 위해 LLM_API_KEY 설정 필요)\n`;
  }

  const system = `당신은 숙련된 프로그래머입니다. 사용자의 지시에 따라 코드를 편집하세요.
원본 코드를 그대로 유지하면서 필요한 부분만 수정하세요.
출력은 편집된 전체 코드만 반환하세요. 설명은 최소화하세요.`;
  const user = `현재 코드:\n\`\`\`\n${current}\n\`\`\`\n\n지시사항: ${instruction}\n${selection ? '선택 범위: ' + selection : ''}`;

  const res = await fetchJson(`${base}/chat/completions`, {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      authorization: `Bearer ${key}`,
    },
    body: JSON.stringify({ model, messages: [{ role: 'system', content: system }, { role: 'user', content: user }], temperature: 0.2 }),
  });

  return res.choices?.[0]?.message?.content || current;
}

async function generateLLMReply(message, context, model) {
  const base = process.env.LLM_BASE_URL || 'https://openrouter.ai/api/v1';
  const key = process.env.LLM_API_KEY || process.env.OPENROUTER_API_KEY || '';
  const m = model || process.env.LLM_MODEL || 'openai/gpt-4o-mini';
  if (!key) {
    return `[시뮬레이션] "${message}" 에 대한 답변입니다. (LLM_API_KEY 설정 시 실제 답변 생성)\n참조 파일: ${context ? '있음' : '없음'}`;
  }

  const system = `당신은 코드베이스에 대해 잘 아는 프로그래밍 어시스턴트입니다. 사용자가 @로 참조한 파일의 내용을 바탕으로 답변하세요. 한국어로 답변하세요.`;
  const user = `참조 파일 내용:\n${context || '(없음)'}\n\n질문: ${message}`;

  const res = await fetchJson(`${base}/chat/completions`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', authorization: `Bearer ${key}` },
    body: JSON.stringify({ model: m, messages: [{ role: 'system', content: system }, { role: 'user', content: user }], temperature: 0.3 }),
  });

  return res.choices?.[0]?.message?.content || '답변을 생성하지 못했습니다.';
}

async function generateTerminalCommand(instruction) {
  const base = process.env.LLM_BASE_URL || 'https://openrouter.ai/api/v1';
  const key = process.env.LLM_API_KEY || process.env.OPENROUTER_API_KEY || '';
  const model = process.env.LLM_MODEL || 'openai/gpt-4o-mini';
  if (!key) {
    return `# 시뮬레이션: ${instruction}\n# LLM_API_KEY 설정 시 실제 명령 생성`;
  }

  const system = `사용자의 자연어 요청을 실행 가능한 쉘 명령으로 변환하세요.
출력은 명령 하나만, 코드 블록 없이 순수 텍스트로 반환하세요.
설명이나 마크다운 코드 펜스(String.fromCharCode(96).repeat(3))는 포함하지 마세요.`;
  const user = `요청: ${instruction}`;

  const res = await fetchJson(`${base}/chat/completions`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', authorization: `Bearer ${key}` },
    body: JSON.stringify({ model, messages: [{ role: 'system', content: system }, { role: 'user', content: user }], temperature: 0.1 }),
  });

  return res.choices?.[0]?.message?.content?.trim() || `echo "명령 생성 실패: ${instruction}"`;
}

function computeDiff(oldStr, newStr) {
  const oldLines = oldStr.split('\n');
  const newLines = newStr.split('\n');
  return {
    oldLines: oldLines.length,
    newLines: newLines.length,
    added: Math.max(0, newLines.length - oldLines.length),
    removed: Math.max(0, oldLines.length - newLines.length),
  };
}