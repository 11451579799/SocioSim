import { mountCockpit } from './cockpit.js';
import { mountTerminal } from './terminal.js';
import { mountSpatial } from './spatial.js';
import { mountArena } from './arena.js';

const workbenches = {
  cockpit: ['GOVERNANCE / COMMAND', '政经沙盘指挥台', '连续政策工具、危机干预与国家复式账本', mountCockpit],
  terminal: ['MARKETS / BH98', '宏观行情盘口', '宏观行情、估值与十二部门深度', mountTerminal],
  spatial: ['GEOGRAPHY / LAB', '空间地图与消融', '区域物流、生产技术矩阵与反事实试点', mountSpatial],
  arena: ['EVALUATION / REPLAY', '竞技评测与回溯', '分配制度对照、策略代理与列式历史查询', mountArena],
};
const mutationLabels = {
  '/api/step': '推演中',
  '/api/policy': '更新政策',
  '/api/anchor': '切换制度锚点',
  '/api/shock': '更新外部冲击',
  '/api/ablation': '更新消融配置',
  '/api/audit': '派遣稽查',
  '/api/guidance': '发布前瞻指引',
  '/api/memo': '写入战略备忘录',
  '/api/pilot': '运行沙盒',
  '/api/llm/decide': '等待模型响应',
  '/api/reset': '重置世界种子',
};
const feedbackLabels = { '/api/arena': '运行三方竞技', '/api/sql': '执行 DataFusion 查询' };
const byId = id => document.getElementById(id);
const tabs = [...document.querySelectorAll('[data-view]')];
const stepButtons = [...document.querySelectorAll('[data-ticks]')];
const updates = new Map();
const pending = new Map();
let snapshot = null;
let activeView = 'cockpit';
let selectedSector = 0;
let queue = Promise.resolve();
let queued = 0;
let playing = false;
let autoplayTimer;
let automaticStep = false;
let connected = false;
let connectionIssue = '';
let connecting = false;
let activeFrame = 0;
let refreshReason = 'state';

async function request(path, body) {
  let response;
  try {
    response = await fetch(path, body === undefined ? { cache: 'no-store' } : {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
    });
  } catch (error) {
    connected = false;
    connectionIssue = '无法连接本地 Rust 服务';
    paintTransport();
    throw new Error(connectionIssue, { cause: error });
  }
  if (!connected) {
    connected = true;
    connectionIssue = '';
    paintTransport();
  }
  const payload = await response.json();
  if (!response.ok || payload.error) throw new Error(payload.error || `HTTP ${response.status}`);
  return payload;
}

function commit(state) {
  if (!state?.ledger || !Array.isArray(state.report_history)) throw new Error('Rust 快照格式无效');
  snapshot = state;
  if (!state.ledger.exact_conservation_ok) setPlaying(false);
  scheduleRender('state');
}

function notify(message, tone = 'info') {
  const stack = byId('toasts');
  const toast = document.createElement('div');
  toast.className = `toast ${tone}`;
  const content = document.createElement('span');
  content.textContent = message;
  const dismiss = document.createElement('button');
  dismiss.type = 'button';
  dismiss.textContent = '×';
  dismiss.setAttribute('aria-label', '关闭通知');
  dismiss.onclick = () => toast.remove();
  toast.append(content, dismiss);
  stack.append(toast);
  while (stack.children.length > 4) stack.firstElementChild.remove();
  setTimeout(() => toast.remove(), tone === 'error' ? 9500 : 4400);
}

async function tracked(label, task) {
  const token = Symbol(label);
  pending.set(token, label);
  paintTransport();
  try {
    return await task();
  } catch (error) {
    notify(error.message || String(error), 'error');
    throw error;
  } finally {
    pending.delete(token);
    paintTransport();
  }
}

const app = {
  get state() { return snapshot; },
  get sector() { return selectedSector; },
  selectSector(index) {
    if (!snapshot?.sectors.some(sector => sector.index === index) || selectedSector === index) return;
    selectedSector = index;
    scheduleRender('sector');
  },
  notify,
  run(label, task) {
    queued++;
    paintTransport();
    const result = queue.then(() => tracked(label, () => task({ request, commit, getState: () => snapshot })));
    queue = result.catch(() => {}).finally(() => {
      queued--;
      paintTransport();
    });
    return result;
  },
  mutate(path, bodyOrBuilder, { quiet = false } = {}) {
    if (path === '/api/reset') setPlaying(false);
    return app.run(mutationLabels[path] || '写入 Rust', async ({ request, commit, getState }) => {
      const body = typeof bodyOrBuilder === 'function' ? bodyOrBuilder(getState()) : bodyOrBuilder;
      const reply = await request(path, body);
      const next = reply.state ?? (reply.ledger ? reply : null);
      if (next) {
        commit(next);
        if (!quiet && path !== '/api/policy') {
          notify(next.status_message, next.ledger.exact_conservation_ok ? 'success' : 'error');
        }
      }
      return reply;
    });
  },
  read(path, body) {
    return tracked(feedbackLabels[path] || '读取 Rust', () => request(path, body));
  },
};

function paintTransport() {
  const play = byId('play');
  play.disabled = !snapshot || !snapshot.ledger.exact_conservation_ok;
  play.setAttribute('aria-pressed', playing);
  play.innerHTML = playing ? '<span aria-hidden="true">Ⅱ</span> 暂停' : '<span aria-hidden="true">▶</span> 播放';
  for (const button of stepButtons) button.disabled = !snapshot || queued > 0 || !snapshot.ledger.exact_conservation_ok;
  byId('seed').disabled = !snapshot;
  const status = byId('live-status');
  const processing = pending.size > 0 || connecting || queued > 0;
  const dot = byId('live-dot');
  dot.className = processing ? 'processing' : connected ? 'online' : connectionIssue ? 'offline' : '';
  status.textContent = [...pending.values()].at(-1) || (connecting ? '连接 Rust' : queued ? '等待提交' : connected ? 'RUST 已连接' : connectionIssue || '等待连接');
  byId('activity').hidden = !processing;
  byId('main').setAttribute('aria-busy', processing);
  if (!snapshot) return;
  const label = byId('conservation');
  const exact = snapshot.ledger.exact_conservation_ok;
  label.classList.toggle('failed', !exact);
  label.classList.toggle('verified', exact);
  label.lastElementChild.textContent = exact ? `SFC ≡ ${snapshot.ledger.net_financial_assets_raw}_i128` : 'SFC · 守恒失败';
}

function render() {
  activeFrame = 0;
  if (!snapshot) return;
  const [label, title, description, mount] = workbenches[activeView];
  byId('view-label').textContent = label;
  byId('view-title').textContent = title;
  byId('view-description').textContent = description;
  byId('current-tick').textContent = `T${snapshot.tick}`;
  byId('current-seed').textContent = `SEED #${snapshot.world_seed}`;
  const engineStatus = byId('engine-status');
  if (engineStatus.textContent !== snapshot.status_message) engineStatus.textContent = snapshot.status_message;
  const seed = byId('seed');
  const currentSeed = String(snapshot.world_seed);
  const temporary = seed.querySelector('[data-custom-seed]');
  if (temporary && temporary.value !== currentSeed) temporary.remove();
  if (![...seed.options].some(option => option.value === currentSeed)) {
    const option = new Option(`#${currentSeed}`, currentSeed);
    option.dataset.customSeed = '';
    seed.add(option);
  }
  seed.value = currentSeed;
  byId('initial').hidden = true;
  const panel = byId(`view-${activeView}`);
  panel.hidden = false;
  if (!updates.has(activeView)) updates.set(activeView, mount(panel, app));
  updates.get(activeView)(snapshot, refreshReason);
  refreshReason = 'state';
  paintTransport();
}

function scheduleRender(reason) {
  if (!activeFrame || refreshReason === 'theme' || reason !== 'theme') refreshReason = reason;
  if (!activeFrame) activeFrame = requestAnimationFrame(render);
}

function switchView(view, focus = false) {
  activeView = view;
  for (const tab of tabs) {
    const selected = tab.dataset.view === view;
    tab.setAttribute('aria-selected', selected);
    tab.tabIndex = selected ? 0 : -1;
    const panel = byId(tab.getAttribute('aria-controls'));
    panel.hidden = !selected || !snapshot;
    if (focus && selected) tab.focus();
  }
  if (snapshot) {
    scheduleRender('view');
  } else {
    const [label, title, description] = workbenches[view];
    byId('view-label').textContent = label;
    byId('view-title').textContent = title;
    byId('view-description').textContent = description;
  }
}

function setTheme(mode) {
  document.documentElement.dataset.theme = mode;
  const light = mode === 'light';
  try { localStorage.setItem('sociosim-theme', mode); } catch { /* Browser storage is optional. */ }
  const button = byId('theme');
  button.title = light ? '切换至 Obsidian Command' : '切换至 Swiss Daylight';
  button.setAttribute('aria-label', button.title);
  button.lastElementChild.textContent = light ? '夜间' : '日间';
  document.querySelector('meta[name="theme-color"]').content = light ? '#F5F2EB' : '#0D1015';
  scheduleRender('theme');
}

function scheduleAutoplay(delay = 1000 / Number(byId('speed').value)) {
  clearTimeout(autoplayTimer);
  if (playing && !automaticStep) autoplayTimer = setTimeout(advanceAutomatically, delay);
}

async function advanceAutomatically() {
  if (!playing) return;
  if (queued) {
    scheduleAutoplay(75);
    return;
  }
  automaticStep = true;
  const start = performance.now();
  try {
    await app.mutate('/api/step', { ticks: 1 }, { quiet: true });
  } catch {
    setPlaying(false);
  } finally {
    automaticStep = false;
    scheduleAutoplay(Math.max(0, 1000 / Number(byId('speed').value) - (performance.now() - start)));
  }
}

function setPlaying(on) {
  playing = Boolean(on && snapshot?.ledger.exact_conservation_ok);
  scheduleAutoplay(playing ? 0 : undefined);
  paintTransport();
}

function manualStep(ticks) {
  if (!snapshot?.ledger.exact_conservation_ok || queued) return;
  app.mutate('/api/step', { ticks }, { quiet: true }).catch(() => {});
}

async function connect() {
  connecting = true;
  const initial = byId('initial');
  const retry = byId('retry');
  initial.querySelector('p').textContent = '正在读取 Rust 模拟快照…';
  retry.hidden = true;
  paintTransport();
  try {
    commit(await request('/api/state'));
  } catch (error) {
    initial.querySelector('p').textContent = `连接失败 · ${error.message}`;
    retry.hidden = false;
  } finally {
    connecting = false;
    paintTransport();
  }
}

byId('play').addEventListener('click', () => setPlaying(!playing));
byId('speed').addEventListener('change', () => scheduleAutoplay());
byId('theme').addEventListener('click', () => setTheme(document.documentElement.dataset.theme === 'light' ? 'dark' : 'light'));
byId('retry').addEventListener('click', connect);
byId('seed').addEventListener('change', event => {
  const seed = Number(event.target.value);
  app.mutate('/api/reset', { seed, warmup_ticks: 24 }).catch(() => scheduleRender('state'));
});
for (const button of stepButtons) button.addEventListener('click', () => manualStep(Number(button.dataset.ticks)));
for (const tab of tabs) tab.addEventListener('click', () => switchView(tab.dataset.view));

document.addEventListener('keydown', event => {
  if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey || event.isComposing) return;
  const target = event.target;
  if (target.closest('input, textarea, select, [contenteditable]:not([contenteditable=false])')) return;
  const index = tabs.indexOf(target);
  if (index >= 0 && ['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) {
    const delta = event.key === 'ArrowRight' ? 1 : -1;
    const next = event.key === 'Home' ? 0 : event.key === 'End' ? tabs.length - 1 : (index + delta + tabs.length) % tabs.length;
    event.preventDefault();
    switchView(tabs[next].dataset.view, true);
  } else if (/^[1-4]$/.test(event.key) && !event.repeat) {
    event.preventDefault();
    switchView(tabs[Number(event.key) - 1].dataset.view);
  } else if (event.code === 'Space' && !event.repeat && !target.closest('button, a, [role=button]')) {
    event.preventDefault();
    setPlaying(!playing);
  } else if (event.key === 'ArrowRight' && !event.repeat) {
    event.preventDefault();
    manualStep(1);
  }
});

let savedTheme;
try { savedTheme = localStorage.getItem('sociosim-theme'); } catch { /* Use the default theme. */ }
setTheme(savedTheme === 'light' ? 'light' : 'dark');
connect();
