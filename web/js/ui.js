const numberFormats = new Map();

export function fmt(value, digits = 2) {
  if (!Number.isFinite(value)) return '—';
  if (!numberFormats.has(digits)) {
    numberFormats.set(digits, new Intl.NumberFormat('zh-CN', {
      minimumFractionDigits: digits,
      maximumFractionDigits: digits,
    }));
  }
  return numberFormats.get(digits).format(value);
}

export const pct = (value, digits = 1) => Number.isFinite(value) ? `${fmt(value * 100, digits)}%` : '—';
export const signed = (value, digits = 2) => Number.isFinite(value) ? `${value > 0 ? '+' : ''}${fmt(value, digits)}` : '—';

export function escapeHtml(value) {
  const escapes = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };
  return String(value ?? '').replace(/[&<>"']/g, character => escapes[character]);
}

export function sectionHead(title, subtitle = '', rightHtml = '') {
  return `<header class="panel-head"><div><h2>${escapeHtml(title)}</h2>${subtitle ? `<p>${escapeHtml(subtitle)}</p>` : ''}</div>${rightHtml}</header>`;
}

export function metrics(entries) {
  return `<dl class="metric-list">${entries.map(([label, value]) =>
    `<div><dt>${escapeHtml(label)}</dt><dd>${escapeHtml(value)}</dd></div>`).join('')}</dl>`;
}

export function sectorOptions(state, index) {
  return state.sectors.map(sector =>
    `<option value="${sector.index}" ${sector.index === index ? 'selected' : ''}>${escapeHtml(sector.name_zh)}</option>`).join('');
}

export const sectorFields = [
  ['admin_price_weight', '行政定价权重', 0, 1],
  ['rationing_weight', '实物配给权重', 0, 1],
  ['bailout_rate', '纾困比例', 0, 1],
];

function policyValue(policy, name, slot, sector) {
  const value = policy[name];
  if (slot === 'all') return value.reduce((total, entry) => total + entry, 0) / value.length;
  return slot === 'sector' ? value[sector] : value;
}

const inputValue = value => Number.isFinite(value) ? Number(value.toFixed(6)) : '';

export function policyField(policy, [name, label, minimum, maximum, step = 0.001], slot = '', sector = 0) {
  const value = inputValue(policyValue(policy, name, slot, sector));
  return `<div class="policy-row" data-policy-field="${name}" data-slot="${slot}">
    <span>${escapeHtml(label)}</span>
    <input type="range" aria-label="${escapeHtml(label)}滑块" min="${minimum}" max="${maximum}" step="${step}" value="${value}">
    <input type="number" aria-label="${escapeHtml(label)}数值" min="${minimum}" max="${maximum}" step="any" value="${value}">
  </div>`;
}

export function sectorControls(state, index) {
  return `<div class="sector-controls">
    <label class="field control-line"><span>选择部门</span><select data-sector-select aria-label="选择部门">${sectorOptions(state, index)}</select></label>
    ${sectorFields.map(field => policyField(state.policy, field, 'sector', index)).join('')}
  </div>`;
}

const heldRows = new WeakMap();

function displayPolicyValue(row, value) {
  for (const input of row.querySelectorAll('input')) input.value = inputValue(value);
  paintRange(row.querySelector('input[type=range]'));
}

function paintRange(input) {
  const progress = (input.valueAsNumber - Number(input.min)) / (Number(input.max) - Number(input.min));
  input.style.setProperty('--range', `${progress * 100}%`);
}

export function syncPolicy(container, state, sector) {
  for (const select of container.querySelectorAll('[data-sector-select]')) select.value = sector;
  for (const row of container.querySelectorAll('[data-policy-field]')) {
    const { policyField, slot } = row.dataset;
    const held = heldRows.get(row);
    if ((!held || (slot === 'sector' && held.sector !== sector)) && !row.querySelector('[data-editing]')) {
      displayPolicyValue(row, policyValue(state.policy, policyField, slot, sector));
    }
  }
}

export function bindPolicy(container, app) {
  let staged = new Map();
  let timer;

  function flush() {
    clearTimeout(timer);
    if (!staged.size) return;
    const changes = staged;
    staged = new Map();
    app.mutate('/api/policy', state => {
      const policy = structuredClone(state.policy);
      for (const { name, slot, sector, value } of changes.values()) {
        if (slot === 'all') policy[name].fill(value);
        else if (slot === 'sector') policy[name][sector] = value;
        else policy[name] = value;
      }
      return { policy };
    }).catch(() => {}).finally(() => {
      for (const entry of changes.values()) {
        if (heldRows.get(entry.row) === entry) heldRows.delete(entry.row);
      }
      if (app.state) syncPolicy(container, app.state, app.sector);
    });
  }

  function stage(row, value) {
    const { policyField: name, slot } = row.dataset;
    const entry = { row, name, slot, sector: app.sector, value };
    heldRows.set(row, entry);
    staged.set(row, entry);
    clearTimeout(timer);
    timer = setTimeout(flush, 120);
  }

  container.addEventListener('input', event => {
    const input = event.target;
    const row = input.closest('[data-policy-field]');
    if (!row) return;
    if (input.type === 'range') {
      displayPolicyValue(row, input.valueAsNumber);
      stage(row, input.valueAsNumber);
    } else if (input.type === 'number') {
      input.dataset.editing = '';
    }
  });

  container.addEventListener('change', event => {
    const input = event.target;
    if (input.matches('[data-sector-select]')) {
      flush();
      app.selectSector(Number(input.value));
      return;
    }
    const row = input.closest('[data-policy-field]');
    if (!row) return;
    if (input.type === 'number') {
      delete input.dataset.editing;
      if (Number.isFinite(input.valueAsNumber)) {
        const value = Math.min(Number(input.max), Math.max(Number(input.min), input.valueAsNumber));
        displayPolicyValue(row, value);
        stage(row, value);
      } else {
        syncPolicy(container, app.state, app.sector);
      }
    }
    flush();
  });

  container.addEventListener('keydown', event => {
    if (event.key === 'Enter' && event.target.matches('[data-policy-field] input[type=number]')) event.target.blur();
  });

  container.addEventListener('focusout', event => {
    if (event.target.matches('[data-policy-field] input[data-editing]')) {
      delete event.target.dataset.editing;
      syncPolicy(container, app.state, app.sector);
    }
  });

  return flush;
}

export function meter(label, value, ratio, tone = '') {
  return `<div class="meter ${tone}"><div><span>${escapeHtml(label)}</span><strong>${escapeHtml(value)}</strong></div><div class="meter-track"><span style="--fill:${Number.isFinite(ratio) ? Math.max(0, Math.min(100, ratio * 100)) : 0}%"></span></div></div>`;
}
