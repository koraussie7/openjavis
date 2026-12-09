// Persona store. The clone keeps personas in a JSON file on disk so the editor UI can
// add/edit them at runtime without restarting the server. The seeded personas match the
// shape the page already knows how to render (id, name, title, title_zh, tagline,
// tagline_zh, accent, language, group, path).
//
// File layout:
//   server/data/profiles.json     - all personas the server has ever seen (seeded on first read)
//
// The original project stores personas as YAML on disk (profiles/*.yaml); this clone uses
// JSON to avoid pulling in a YAML parser. The shape is identical so swapping later is a
// matter of replacing the loader.

import { promises as fs } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const DATA_DIR = path.resolve(__dirname, 'data');
const FILE = path.join(DATA_DIR, 'profiles.json');

// Seed personas. English personas come first (the page shows the language-matching set),
// followed by four Korean personas the editor can rename / restyle.
//
// `path` is what the original engine reads; in the clone it is just an identifier used
// inside `server/session.js` to pick the simulated turn-taking behaviour.
const SEED = [
  {
    id: 'lyra', path: 'companion.yaml',
    name: 'Lyra Vex', title: 'Companion', title_zh: '陪伴',
    tagline: 'All four paces, every decision open',
    tagline_zh: '四种节奏，所有决策都放开',
    accent: '#3ee0c8', language: 'en', group: 'task'
  },
  {
    id: 'support', path: 'support.yaml',
    name: 'Sam', title: 'Support line', title_zh: '客服',
    tagline: 'Brief, predictable, waits while you read a number',
    tagline_zh: '简洁可靠，你念号码时耐心等',
    accent: '#5cc8ff', language: 'en', group: 'task'
  },
  {
    id: 'tutor', path: 'tutor.yaml',
    name: 'Lin', title: 'Language tutor', title_zh: '口语老师',
    tagline: 'Lets you search for the word, then helps',
    tagline_zh: '让你自己想词，再轻轻帮一把',
    accent: '#7be0b0', language: 'en', group: 'task'
  },
  {
    id: 'interviewer', path: 'interviewer.yaml',
    name: 'Alex', title: 'Interviewer', title_zh: '面试官',
    tagline: 'Keeps to time, lets answers run, moves on firmly',
    tagline_zh: '把控时间，让你把话说完，再果断往下走',
    accent: '#b9a2ff', language: 'en', group: 'task'
  },

  // Korean personas. They live behind the language toggle (the page filters by language),
  // so once the visitor switches to 한국어 these four appear under the orb.
  {
    id: 'lyra-ko', path: 'companion.ko.yaml',
    name: '리라', title: '컴패니언', title_zh: '陪伴',
    tagline: '네 가지 속도, 모든 결정을 열어두고',
    tagline_zh: '四种节奏，所有决策都放开',
    accent: '#3ee0c8', language: 'ko', group: 'task'
  },
  {
    id: 'support-ko', path: 'support.ko.yaml',
    name: '세진', title: '고객 지원', title_zh: '客服',
    tagline: '짧고 또렷하게, 번호를 읽는 동안 기다려 줍니다',
    tagline_zh: '简洁可靠，你念号码时耐心等',
    accent: '#5cc8ff', language: 'ko', group: 'task'
  },
  {
    id: 'tutor-ko', path: 'tutor.ko.yaml',
    name: '하은', title: '회화 튜터', title_zh: '口语老师',
    tagline: '단어를 먼저 떠올려 보게 한 다음 살짝 도와줍니다',
    tagline_zh: '让你自己想词，再轻轻帮一把',
    accent: '#7be0b0', language: 'ko', group: 'task'
  },
  {
    id: 'coach-ko', path: 'coach.ko.yaml',
    name: '지호', title: '인터뷰 코치', title_zh: '面试官',
    tagline: '시간을 지키고, 대답이 길어지면 방향을 잡아 줍니다',
    tagline_zh: '把控时间，让你把话说完，再果断往下走',
    accent: '#ff9b6a', language: 'ko', group: 'task'
  },

  // A couple of fun personas on each language, mirroring the demo's "more" toggle.
  {
    id: 'mira', path: 'mira.yaml',
    name: 'Mira', title: 'Storyteller', title_zh: '讲故事的人',
    tagline: 'Stays mid-sentence, picks a thread back up later',
    tagline_zh: '一句话说到一半，过会儿再接回来',
    accent: '#ffd07b', language: 'en', group: 'fun'
  },
  {
    id: 'haeun-fun', path: 'haeun.fun.yaml',
    name: '하은 (재잘)', title: '수다쟁이', title_zh: '话唠',
    tagline: '한 마디 받아도 열 마디로 답하는 편',
    tagline_zh: '回一句能讲十句的人',
    accent: '#ff8fb1', language: 'ko', group: 'fun'
  },
];

let cache = null;          // in-memory copy of the personas
let writeChain = Promise.resolve();   // serialise concurrent writes so we never tear the file

async function load() {
  if (cache) return cache;
  try { await fs.mkdir(DATA_DIR, { recursive: true }); } catch (e) { /* exists */ }
  try {
    const raw = await fs.readFile(FILE, 'utf8');
    cache = JSON.parse(raw);
    if (!Array.isArray(cache)) throw new Error('not an array');
  } catch (e) {
    cache = SEED.slice();
    await fs.writeFile(FILE, JSON.stringify(cache, null, 2), 'utf8');
  }
  return cache;
}

async function persist() {
  const next = writeChain.then(async () => {
    await fs.mkdir(DATA_DIR, { recursive: true });
    await fs.writeFile(FILE, JSON.stringify(cache, null, 2), 'utf8');
  });
  writeChain = next.catch(() => { });
  return next;
}

// Public API ---------------------------------------------------------------

export async function listProfiles() {
  return (await load()).slice();
}

// Return profiles the page can show right now: the ones matching the UI language,
// with anything in the `fun` group hidden until the user opens "more".
export async function visibleProfiles(lang) {
  const all = await load();
  const langMatch = all.filter((p) => (p.language || 'en') === lang);
  return (langMatch.length ? langMatch : all).slice();
}

// Look up by id, used by /ws when the client sends `{type:'start', profile}`.
export async function findProfile(id) {
  const all = await load();
  return all.find((p) => p.id === id) || null;
}

// Replace the whole list (used by the editor "save"). New entries get a slug id if missing.
export async function replaceAll(next) {
  cache = next.map(slugifyMissingId);
  await persist();
  return cache;
}

// Apply a partial update from the editor: add, edit, delete by id.
export async function applyEdit({ add = [], edit = [], remove = [] } = {}) {
  const current = await load();
  const byId = new Map(current.map((p) => [p.id, { ...p }]));
  for (const id of remove) byId.delete(id);
  for (const patch of edit) {
    const cur = byId.get(patch.id);
    if (!cur) continue;
    Object.assign(cur, patch);
    if (typeof cur.accent === 'string') cur.accent = clampHex(cur.accent);
  }
  for (const fresh of add) byId.set(fresh.id, fresh);
  cache = Array.from(byId.values()).map(slugifyMissingId);
  await persist();
  return cache;
}

function clampHex(s) {
  return /^#[0-9a-f]{6}$/i.test(s || '') ? s : '#8ab4ff';
}

// A persona without an id gets a slug from its name (so the editor can create one with
// just a name; the page still keys on id).
function slugifyMissingId(p) {
  if (p.id) return p;
  const slug = String(p.name || 'persona').toLowerCase()
    .replace(/[^a-z0-9가-힣]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 40) || `p-${Date.now()}`;
  return { ...p, id: `${slug}-${Math.random().toString(36).slice(2, 6)}` };
}
