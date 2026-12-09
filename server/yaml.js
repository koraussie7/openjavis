// Tiny YAML reader/writer for the persona files. The original jev-interaction project
// stores personas as PyYAML on disk (profiles/*.yaml); this clone uses the same shape so
// that a persona written by the upstream Python tool can be dropped in unchanged.
//
// The reader understands the subset the personas actually use:
//
//   - top-level scalars and strings (with optional block-scalar markers '>' and '|')
//   - nested mappings (one level deep, used by `policies:`)
//   - inline lists `[a, b, c]`
//   - block lists ('  - foo' lines)
//
// The writer emits the same subset deterministically (key order is preserved) so a save
// round-trips.

export function parse(text) {
  const lines = text.replace(/\r\n/g, '\n').split('\n');
  let i = 0;

  function skipBlank() { while (i < lines.length && /^\s*(#|$)/.test(lines[i])) i++; }
  function indentOf(s) { const m = /^( *)(.*)$/.exec(s); return m[1].length; }

  function readBlockScalar(marker, baseIndent) {
    // Collect indented lines until we hit a non-indented one (or end). The marker is '|' or '>'.
    const out = [];
    while (i < lines.length) {
      const raw = lines[i];
      if (raw.trim() === '') { out.push(''); i++; continue; }
      const ind = indentOf(raw);
      if (ind < baseIndent) break;
      out.push(raw.slice(baseIndent));
      i++;
    }
    const joined = marker === '|'
      ? out.join('\n').replace(/\n+$/, '')
      : out.join(' ').replace(/\s+/g, ' ').trim();
    return joined;
  }

  function readScalar(line) {
    // A scalar may be a quoted string, an inline list / map, a block-scalar marker, or plain text.
    const trimmed = line.replace(/^\s*/, '');
    if (trimmed.startsWith('"') || trimmed.startsWith("'")) return unquote(trimmed);
    if (trimmed.startsWith('[')) return parseInlineList(trimmed);
    if (trimmed.startsWith('{')) return parseInlineMap(trimmed);
    if (trimmed.endsWith('|') || trimmed.endsWith('>')) return { __block: trimmed.slice(-1) };
    return coerceScalar(trimmed);
  }

  function unquote(s) {
    if (s.startsWith('"') && s.endsWith('"')) return s.slice(1, -1).replace(/\\"/g, '"').replace(/\\n/g, '\n');
    if (s.startsWith("'") && s.endsWith("'")) return s.slice(1, -1).replace(/''/g, "'");
    return s;
  }

  function parseInlineList(s) {
    const inner = s.slice(1, -1).trim();
    if (!inner) return [];
    // If the first non-space char is '{', this is actually an inline mapping, not a list.
    if (inner.startsWith('{')) return parseInlineMap(inner);
    return inner.split(',').map((x) => x.trim().replace(/^['"]|['"]$/g, ''));
  }

  // Parse a `{ key: value, ... }` inline mapping. Used by `policies: { default: 0.85 }`.
  // Values are coerced: numbers become Number, the strings 'true'/'false'/'null' become
  // their JS counterparts; everything else stays a string.
  function parseInlineMap(s) {
    const inner = s.slice(1, -1).trim();
    if (!inner) return {};
    const out = {};
    for (const pair of splitTopLevel(inner, ',')) {
      const colon = pair.indexOf(':');
      if (colon < 0) continue;
      const k = pair.slice(0, colon).trim().replace(/^['"]|['"]$/g, '');
      const raw = pair.slice(colon + 1).trim().replace(/^['"]|['"]$/g, '');
      out[k] = coerceScalar(raw);
    }
    return out;
  }

  function splitTopLevel(s, sep) {
    let depth = 0, inS = null, out = [], start = 0;
    for (let i = 0; i < s.length; i++) {
      const c = s[i];
      if (inS) { if (c === inS) inS = null; continue; }
      if (c === '"' || c === "'") { inS = c; continue; }
      if (c === '{' || c === '[' || c === '(') depth++;
      else if (c === '}' || c === ']' || c === ')') depth--;
      else if (c === sep && depth === 0) { out.push(s.slice(start, i)); start = i + 1; }
    }
    if (start < s.length) out.push(s.slice(start));
    return out.map((x) => x.trim()).filter(Boolean);
  }

  function coerceScalar(v) {
    if (v === '') return '';
    if (/^-?\d+(\.\d+)?$/.test(v)) return Number(v);
    if (v === 'true') return true;
    if (v === 'false') return false;
    if (v === 'null' || v === '~') return null;
    return v;
  }

  function readMapping(baseIndent) {
    const out = {};
    while (i < lines.length) {
      skipBlank();
      if (i >= lines.length) break;
      const raw = lines[i];
      if (raw.trim() === '') break;
      const ind = indentOf(raw);
      if (ind < baseIndent) break;
      if (ind > baseIndent) break;
      // key: value OR key:
      const m = /^([A-Za-z0-9_.\-]+)\s*:\s*(.*)$/.exec(raw.slice(ind));
      if (!m) break;
      const key = m[1];
      const rest = m[2];
      i++;
      if (rest === '' || rest === undefined) {
        // nested mapping or list
        skipBlank();
        if (i >= lines.length) { out[key] = null; continue; }
        const next = lines[i];
        const nextInd = indentOf(next);
        if (nextInd <= baseIndent) { out[key] = null; continue; }
        if (/^\s*-\s/.test(next)) out[key] = readList(nextInd);
        else out[key] = readMapping(nextInd);
      } else if (rest === '|' || rest === '>') {
        out[key] = readBlockScalar(rest, baseIndent + 2);
      } else {
        out[key] = readScalar(rest);
      }
    }
    return out;
  }

  function readList(baseIndent) {
    const out = [];
    while (i < lines.length) {
      const raw = lines[i];
      if (raw.trim() === '') { i++; continue; }
      const ind = indentOf(raw);
      if (ind < baseIndent) break;
      const m = /^( *)(-\s+)(.*)$/.exec(raw);
      if (!m) break;
      const rest = m[3];
      i++;
      if (rest === '' || rest === undefined) {
        // list of mappings: next line is the first key of the map at a deeper indent
        skipBlank();
        if (i < lines.length && indentOf(lines[i]) > baseIndent) out.push(readMapping(indentOf(lines[i])));
        else out.push(null);
      } else if (rest === '|' || rest === '>') {
        out.push(readBlockScalar(rest, baseIndent + 4));
      } else {
        out.push(readScalar(rest));
      }
    }
    return out;
  }

  // Top-level: read one document (we don't support multi-document streams; not needed).
  return readMapping(0);
}

export function stringify(obj) {
  const out = [];
  for (const [k, v] of Object.entries(obj)) writeKV(out, 0, k, v);
  return out.join('\n') + '\n';
}

function writeKV(out, indent, key, value) {
  const pad = ' '.repeat(indent);
  if (value === null || value === undefined) { out.push(`${pad}${key}:`); return; }
  if (typeof value === 'string') {
    if (value.includes('\n')) {
      out.push(`${pad}${key}: |`);
      for (const line of value.split('\n')) out.push(' '.repeat(indent + 2) + line);
    } else {
      // Quote strings that look like YAML reserved words or contain punctuation that would
      // confuse the parser. The persona names rarely need quoting; be conservative.
      const needs = /[:#\[\]\{\},&\*?|<>=!%@`]/.test(value) || /^(true|false|null|yes|no|on|off)$/i.test(value);
      out.push(`${pad}${key}: ${needs ? JSON.stringify(value) : value}`);
    }
    return;
  }
  if (Array.isArray(value)) {
    if (value.length === 0) { out.push(`${pad}${key}: []`); return; }
    out.push(`${pad}${key}:`);
    for (const item of value) writeListItem(out, indent, item);
    return;
  }
  if (typeof value === 'object') {
    // One-key inline maps like `{ default: 0.85 }` stay inline; deeper objects expand.
    const entries = Object.entries(value);
    if (entries.length && entries.every(([, v]) => v === null || ['string', 'number', 'boolean'].includes(typeof v))) {
      const inline = entries.map(([k, v]) => `${k}: ${formatInline(v)}`).join(', ');
      out.push(`${pad}${key}: { ${inline} }`);
      return;
    }
    out.push(`${pad}${key}:`);
    for (const [k2, v2] of entries) writeKV(out, indent + 2, k2, v2);
    return;
  }
  out.push(`${pad}${key}: ${value}`);
}

function formatInline(v) {
  if (v === null) return 'null';
  if (typeof v === 'number' || typeof v === 'boolean') return String(v);
  // Strings: quote when they'd otherwise confuse the parser.
  if (/[:#\{\},&\*?|<>=!%@`]/.test(v) || /^(true|false|null|yes|no|on|off)$/i.test(v)) return JSON.stringify(v);
  return v;
}

function writeListItem(out, indent, value) {
  if (value && typeof value === 'object' && !Array.isArray(value)) {
    const entries = Object.entries(value);
    if (!entries.length) { out.push(' '.repeat(indent + 2) + '- {}'); return; }
    const [k0, v0] = entries[0];
    writeKV(out, indent + 2, '- ' + k0, v0);
    for (let i = 1; i < entries.length; i++) writeKV(out, indent + 4, entries[i][0], entries[i][1]);
    return;
  }
  // Use block-scalar style for multi-line strings in lists.
  if (typeof value === 'string' && value.includes('\n')) {
    out.push(' '.repeat(indent + 2) + '- |');
    for (const line of value.split('\n')) out.push(' '.repeat(indent + 4) + line);
    return;
  }
  const line = ' '.repeat(indent + 2) + '- ' + (value === null || value === undefined ? '' : String(value));
  out.push(line);
}
