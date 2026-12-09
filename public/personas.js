// Persona editor. A modal sheet that lets the operator add / edit / delete personas without
// editing the JSON file by hand. Saves to the server with PATCH /api/profiles, which calls
// server/profiles.js → applyEdit(). After save the page reloads the profile list so the
// cards under the orb pick up the new entries.
//
// Scope: the four "task" personas and any "fun" ones the user opens. The setup sheet
// (settings.js) and the call session both read the same /api/profiles, so any change
// shows up everywhere.

(function () {
  'use strict';
  const $ = (id) => document.getElementById(id);

  // Mirror the page's accent colours so the editor matches.
  const SWATCHES = ['#8ab4ff', '#5cc8ff', '#7be0b0', '#b9a2ff', '#3ee0c8', '#ff9b6a', '#ffd07b', '#ff8fb1'];

  let opts = {}, snapshot = [], filterLang = 'en';

  function t(k) { return (opts.t || ((m) => m))(k); }

  // Tiny DOM helper that mirrors settings.js's `h()` so the editor is consistent.
  function h(tag, props, ...kids) {
    const el = document.createElement(tag);
    Object.entries(props || {}).forEach(([k, v]) => {
      if (v == null || v === false) return;
      if (k === 'class') el.className = v;
      else if (k === 'text') el.textContent = v;
      else if (k === 'data') Object.assign(el.dataset, v);
      else if (k === 'style' && typeof v === 'object') Object.assign(el.style, v);
      else if (k.slice(0, 2) === 'on') el[k] = v;
      else if (k !== 'list' && k !== 'spellcheck' && k in el) el[k] = v;
      else el.setAttribute(k, v === true ? '' : v);
    });
    kids.flat(Infinity).forEach((c) => { if (c != null && c !== false) el.append(c); });
    return el;
  }

  async function api(method, path, body) {
    const r = await fetch(path, { method, headers: { 'Content-Type': 'application/json' }, body: body ? JSON.stringify(body) : undefined });
    if (!r.ok) { let detail = String(r.status); try { detail = (await r.json()).detail || detail; } catch (e) { /* no body */ } throw new Error(detail); }
    return r.json();
  }

  function open(target) {
    if (!$('personas').hidden) return;
    $('personas').hidden = false;
    document.body.classList.add('settings-open');
    refresh().then(() => focusFirst());
  }
  function close() {
    if ($('personas').hidden) return;
    $('personas').hidden = true;
    document.body.classList.remove('settings-open');
    if (opts.onClose) opts.onClose();
  }

  async function refresh() {
    try { snapshot = await api('GET', '/api/profiles'); }
    catch (e) { snapshot = []; }
    render();
  }

  function focusFirst() {
    const first = document.querySelector('#personasBody input, #personasBody select, #personasBody textarea, #personasBody button');
    if (first) first.focus({ preventScroll: true });
  }

  // ---------- rendering ----------
  function render() {
    const body = $('personasBody');
    body.textContent = '';

    // Language filter so the operator can see only Korean (or only English) personas.
    const langRow = h('div', { class: 'picks', role: 'group' },
      h('button', { type: 'button', class: 'pick' + (filterLang === 'en' ? '' : ''), 'aria-pressed': String(filterLang === 'en'), onclick: () => { filterLang = 'en'; render(); } }, h('span', { class: 'pick-name', text: 'English' })),
      h('button', { type: 'button', class: 'pick' + (filterLang === 'ko' ? '' : ''), 'aria-pressed': String(filterLang === 'ko'), onclick: () => { filterLang = 'ko'; render(); } }, h('span', { class: 'pick-name', text: '한국어' })),
      h('button', { type: 'button', class: 'pick', 'aria-pressed': String(filterLang === 'all'), onclick: () => { filterLang = 'all'; render(); } }, h('span', { class: 'pick-name', text: 'All' })),
    );
    body.appendChild(langRow);

    const list = snapshot.filter((p) => filterLang === 'all' || (p.language || 'en') === filterLang);

    if (!list.length) {
      body.appendChild(h('p', { class: 'step-empty', text: 'No personas yet. Use + New persona below.' }));
    }

    list.forEach((p) => body.appendChild(rowFor(p)));

    body.appendChild(h('div', { class: 'picks', style: { marginTop: '8px' } },
      h('button', { type: 'button', class: 'pick', onclick: addNew }, h('span', { class: 'pick-name', text: '+ New persona' })),
      h('button', { type: 'button', class: 'pick', onclick: () => exportJson() }, h('span', { class: 'pick-name', text: 'Download JSON' })),
    ));

    body.appendChild(h('p', { class: 'hint', text: 'Edits are saved to server/data/profiles/<id>.yaml. The page reloads the persona list right after.' }));
  }

  function rowFor(p) {
    const editing = rowFor._editing === p.id;
    const id = h('code', { text: p.id, style: { fontSize: '11px', color: 'var(--ink-3)' } });
    const head = h('div', { class: 'sum', 'data-state': 'ready' },
      h('span', { class: 'sum-dot', style: { background: p.accent || '#8ab4ff' } }),
      h('span', { class: 'sum-name', text: p.name || p.id }),
      h('span', { class: 'sum-what', text: p.title || '' }),
      h('span', { class: 'tag', text: (p.language || 'en').toUpperCase() }),
      h('span', { class: 'sum-test', text: p.group || 'task' }),
    );
    head.onclick = () => { rowFor._editing = editing ? null : p.id; render(); };
    if (!editing) {
      // Append policy chips so the operator can see the persona's turn-taking posture at a glance.
      const pol = p.policies || {};
      const yld = pol.yield && typeof pol.yield.default === 'number' ? pol.yield.default : null;
      const eot = pol.end_of_turn && typeof pol.end_of_turn.default === 'number' ? pol.end_of_turn.default : null;
      if (yld != null || eot != null) {
        const tags = [];
        if (yld != null) tags.push(h('span', { class: 'tag', text: `yield ${yld.toFixed(2)}`, title: 'probability of yielding when talked over' }));
        if (eot != null) tags.push(h('span', { class: 'tag', text: `eot ${eot.toFixed(2)}`, title: 'end-of-turn threshold' }));
        const tagWrap = h('div', { style: { display: 'flex', gap: '6px', flexWrap: 'wrap', padding: '0 14px 10px' } }, ...tags);
        return h('div', { class: 'sums', style: { marginBottom: '6px' } }, head, tagWrap);
      }
      return head;
    }

    const name = h('input', { type: 'text', value: p.name || '', placeholder: 'Name (e.g. 하은)', oninput: (e) => p.name = e.target.value });
    const title = h('input', { type: 'text', value: p.title || '', placeholder: 'Title (회화 튜터)', oninput: (e) => p.title = e.target.value });
    const tagline = h('input', { type: 'text', value: p.tagline || '', placeholder: 'One-line tagline', oninput: (e) => p.tagline = e.target.value });
    const lang = h('select', { onchange: (e) => p.language = e.target.value },
      ['en', 'ko', 'zh'].map((l) => h('option', { value: l, text: l, selected: (p.language || 'en') === l })));
    const group = h('select', { onchange: (e) => p.group = e.target.value },
      ['task', 'fun'].map((g) => h('option', { value: g, text: g, selected: (p.group || 'task') === g })));

    const swatches = h('div', { class: 'picks', style: { marginTop: '4px' } },
      SWATCHES.map((c) => h('button', { type: 'button', class: 'pick' + ((p.accent || '').toLowerCase() === c ? ' maybe' : ''), onclick: () => { p.accent = c; render(); } },
        h('span', { class: 'pick-name', text: c, style: { fontFamily: 'var(--mono)' } }))),
    );

    // Turn-taking policies: two knobs the persona exposes. `yield.default` is the
    // probability that the agent yields when the user interrupts; `end_of_turn.default`
    // is the probability that the agent considers the user finished after a quiet beat.
    p.policies = p.policies || {};
    p.policies.yield = p.policies.yield || { default: 0.5 };
    p.policies.end_of_turn = p.policies.end_of_turn || { default: 0.65 };

    const policyField = (label, key, hint) => {
      const value = Number(p.policies[key]?.default ?? 0.5);
      const display = h('span', { class: 'field-note', text: value.toFixed(2) });
      const slider = h('input', {
        type: 'range', min: '0', max: '1', step: '0.05', value: String(value),
        style: { width: '100%', accentColor: p.accent },
        oninput: (e) => {
          const v = Number(e.target.value);
          p.policies[key] = { default: v };
          display.textContent = v.toFixed(2);
        },
      });
      return h('div', { class: 'field wide' },
        h('label', null, h('span', { text: label }), h('span', { class: 'field-side' }, display)),
        slider, hint ? h('p', { class: 'hint', text: hint }) : null,
      );
    };

    const policiesBlock = h('div', { class: 'field wide' },
      h('label', null, h('span', { text: 'Turn-taking policies' })),
      h('div', { class: 'fields' },
        policyField('yield on interrupt', 'yield', 'Higher = stops more easily when talked over.'),
        policyField('end-of-turn threshold', 'end_of_turn', 'Higher = treats short silences as the user finishing.'),
      ),
    );

    const save = h('button', {
      type: 'button', class: 'primary', text: 'Save', onclick: async () => {
        try { await api('PATCH', '/api/profiles', { edit: [{ id: p.id, name: p.name, title: p.title, tagline: p.tagline, language: p.language, group: p.group, accent: p.accent, policies: p.policies }] }); }
        catch (e) { opts.toast && opts.toast(String(e.message || e), true); return; }
        rowFor._editing = null;
        await refresh();
        opts.onSaved && opts.onSaved();
      }
    });
    const del = h('button', {
      type: 'button', class: 'ghost', text: 'Delete', onclick: async () => {
        if (!confirm(`Delete persona "${p.name}"?`)) return;
        try { await api('PATCH', '/api/profiles', { remove: [p.id] }); }
        catch (e) { opts.toast && opts.toast(String(e.message || e), true); return; }
        rowFor._editing = null;
        await refresh();
        opts.onSaved && opts.onSaved();
      }
    });

    return h('div', { class: 'sums', style: { marginBottom: '6px' } },
      head,
      h('div', { class: 'fields', style: { padding: '10px 14px 14px', borderTop: '1px solid var(--line)' } },
        h('div', { class: 'field' }, h('label', null, h('span', { text: 'Name' })), h('div', { class: 'input' }, name)),
        h('div', { class: 'field' }, h('label', null, h('span', { text: 'Title' })), h('div', { class: 'input' }, title)),
        h('div', { class: 'field wide' }, h('label', null, h('span', { text: 'Tagline' })), h('div', { class: 'input' }, tagline)),
        h('div', { class: 'field' }, h('label', null, h('span', { text: 'Language' })), h('div', { class: 'input select' }, lang)),
        h('div', { class: 'field' }, h('label', null, h('span', { text: 'Group' })), h('div', { class: 'input select' }, group)),
        h('div', { class: 'field wide' }, h('label', null, h('span', { text: 'Accent' })), swatches, id),
        policiesBlock,
        h('div', { style: { display: 'flex', gap: '8px', justifyContent: 'flex-end' } }, del, save),
      ),
    );
  }

  function addNew() {
    // Optimistic: push a stub and let the operator edit; save on confirm.
    const stub = {
      id: 'new-' + Math.random().toString(36).slice(2, 6),
      name: 'New persona', title: '', tagline: '',
      accent: SWATCHES[Math.floor(Math.random() * SWATCHES.length)],
      language: filterLang === 'ko' ? 'ko' : 'en', group: 'task',
    };
    snapshot.push(stub);
    rowFor._editing = stub.id;
    render();
  }

  function exportJson() {
    const blob = new Blob([JSON.stringify(snapshot, null, 2)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url; a.download = 'profiles.json'; document.body.appendChild(a); a.click(); a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  // Mount the sheet lazily — the HTML is added by init().
  function mount() {
    if ($('personas')) return;
    const wrap = h('div', { class: 'sheet-wrap', id: 'personas', hidden: true });
    wrap.appendChild(h('div', { class: 'sheet-backdrop', onclick: close }));
    wrap.appendChild(h('section', { class: 'sheet', role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': 'personasTitle' },
      h('header', { class: 'drawer-head setup-head' },
        h('h2', { id: 'personasTitle', text: 'Personas' }),
        h('span', { class: 'tag', text: 'lyra.privseai.com' }),
        h('button', { type: 'button', class: 'icon', onclick: close, 'aria-label': 'Close' },
          h('span', { html: '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>' })),
      ),
      h('div', { class: 'sheet-body', id: 'personasBody' }),
      h('footer', { class: 'sheet-foot' },
        h('button', { type: 'button', class: 'ghost', onclick: close, text: 'Done' }),
      ),
    ));
    document.body.appendChild(wrap);
  }

  // Public API
  window.JevPersonas = {
    init(o) {
      opts = o || {};
      mount();
      document.addEventListener('keydown', (e) => {
        if ($('personas').hidden) return;
        if (e.key === 'Escape') close();
      });
    },
    open(target) { open(target); },
    close,
    refresh,
  };
})();
