import { escapeHtml, fmt, metrics, pct, sectionHead, signed } from './ui.js';

const WIDTH = 720;
const HEIGHT = 340;
const MECHANISMS = [
  ['enable_reform_costs', '制度改革成本', '财政支出与重组扰动'],
  ['enable_downward_wage_rigidity', '工资向下刚性', '抑制名义工资下调'],
  ['enable_endogenous_bank_credit', '内生银行信贷', '贷款派生存款'],
  ['enable_workplace_democracy_tfp', '车间民主与 TFP', '基层参与促进生产率'],
  ['enable_capital_deepening_trpf', '资本深化与 TRPF', '资本结构与利润率演化'],
  ['enable_financial_accelerator', '金融加速器', '资产估值与融资反馈'],
  ['enable_demographics', 'Leslie 人口动态', '年龄结构与有效劳动力'],
  ['enable_ecology', 'DSK 气候与资源', '碳积累、气候损害与储量'],
  ['enable_politics', '政治稳定与叙事', '政策信誉、怨愤与舆情反馈'],
];

// Schematic geographical outline, projected with the same transform as the live hubs.
const OUTLINE = [
  [73, 40], [76, 40], [79, 43], [80, 46], [85, 49], [89, 48], [91, 46], [96, 43],
  [104, 42], [111, 44], [116, 46], [117, 50], [121, 51], [123, 53], [127, 52],
  [130, 49], [134, 48], [133, 45], [130, 43], [127, 41], [124, 39], [121, 40],
  [120, 38], [122, 37], [120, 35], [121, 33], [122, 31], [121, 29], [120, 27],
  [118, 25], [115, 23], [112, 22], [110, 21], [108, 22], [107, 21], [105, 23],
  [102, 22], [100, 22], [98, 24], [97, 28], [93, 29], [90, 28], [87, 28],
  [84, 29], [81, 31], [78, 33], [79, 35], [75, 37], [74, 38],
];
const HAINAN = [[108.6, 19.4], [110.2, 20], [111, 19.7], [110.6, 18.7], [109.6, 18.3]];
const TAIWAN = [[120, 23.1], [121, 24.9], [122, 25.3], [121.6, 23.9], [120.7, 22.1]];
const LABELS = {
  nw_res: [-15, 26, 'end', '西北能源'],
  ne_heavy: [16, -12, 'start', '东北重工'],
  mid_agri: [-14, 20, 'end', '中部主粮'],
  se_coast: [-12, 28, 'end', '东南沿海'],
  core_hub: [16, 16, 'start', '核心都市'],
};
const PILOT_METRICS = [
  ['观测名义 GDP', 'mean_observed_gdp', fmt, (delta) => signed(delta)],
  ['观测短缺率', 'mean_observed_shortage', pct, (delta) => `${signed(delta * 100)} pp`],
  ['观测月度通胀', 'mean_observed_inflation', pct, (delta) => `${signed(delta * 100)} pp`],
];

function project(lon, lat) {
  return [42 + (lon - 73) * 10.1, 19 + (54 - lat) * 8.4];
}

function polygon(coords) {
  return coords.map(([lon, lat]) => project(lon, lat).join(',')).join(' ');
}

function routePath(from, to, index) {
  const [x1, y1] = project(from.lon, from.lat);
  const [x2, y2] = project(to.lon, to.lat);
  const bend = index % 2 === 0 ? 0.19 : -0.19;
  const cx = (x1 + x2) / 2 + (y1 - y2) * bend;
  const cy = (y1 + y2) / 2 + (x2 - x1) * bend;
  return `M ${x1} ${y1} Q ${cx} ${cy} ${x2} ${y2}`;
}

function loadBand(ratio) {
  if (ratio >= 0.85) return 'high';
  if (ratio >= 0.55) return 'mid';
  return 'low';
}

function mapMarkup() {
  return `
    <div class="map-viewport">
      <svg class="spatial-svg" viewBox="0 0 ${WIDTH} ${HEIGHT}" tabindex="0"
        aria-label="中国五区物流拓扑图，方向键平移，加减键缩放">
        <defs>
          <pattern id="spatialGrid" patternUnits="userSpaceOnUse" width="28" height="28">
            <path class="map-grid" d="M28 0H0V28" fill="none"/>
          </pattern>
          <clipPath id="spatialLandClip"><polygon points="${polygon(OUTLINE)}"/></clipPath>
        </defs>
        <rect width="${WIDTH}" height="${HEIGHT}" fill="url(#spatialGrid)"/>
        <g data-map-layer>
          <polygon class="map-land" points="${polygon(OUTLINE)}"/>
          <polygon class="map-land" points="${polygon(HAINAN)}"/>
          <polygon class="map-land" points="${polygon(TAIWAN)}"/>
          <g class="map-contour" clip-path="url(#spatialLandClip)" fill="none">
            <path d="M70 134Q208 70 340 145T620 151M57 153Q218 89 333 166T620 169M54 173Q208 111 322 186T619 185M59 197Q214 134 324 208T629 201M66 221Q217 170 328 235T629 219M79 245Q240 205 336 263T633 242"/>
            <path d="M147 32Q158 116 112 224M192 31Q216 122 174 266M241 26Q263 129 225 279M287 32Q314 114 274 286M343 34Q365 140 322 311M393 35Q412 145 371 314M446 33Q474 137 422 313M497 28Q537 133 477 310" stroke-dasharray="2 9"/>
          </g>
          <g data-map-corridors></g>
          <g data-map-hubs></g>
        </g>
        <g class="map-compass" transform="translate(35 37)" aria-hidden="true">
          <text x="0" y="-10" text-anchor="middle">N</text>
          <path d="M0 -4L6 13L0 9L-6 13Z"/>
        </g>
        <text class="map-coordinate" x="24" y="${HEIGHT - 17}" aria-hidden="true">73°E — 134°E</text>
      </svg>
      <div class="map-controls button-row" aria-label="地图缩放">
        <button type="button" data-map-zoom="out" aria-label="缩小地图">−</button>
        <button type="button" data-map-zoom="in" aria-label="放大地图">+</button>
        <button type="button" data-map-zoom="reset" aria-label="复位地图">复位</button>
      </div>
      <div class="map-tooltip" role="tooltip" hidden></div>
    </div>
    <div class="map-legend" aria-label="走廊负载图例">
      <span class="map-corridor is-low"><i></i>低负载 &lt;55%</span>
      <span class="map-corridor is-mid"><i></i>繁忙 ≥55%</span>
      <span class="map-corridor is-high"><i></i>饱和 ≥85%</span>
    </div>
    <div class="map-detail"></div>`;
}

function setupMap(root) {
  const viewport = root.querySelector('.map-viewport');
  const svg = viewport.querySelector('svg');
  const layer = svg.querySelector('[data-map-layer]');
  const corridorLayer = svg.querySelector('[data-map-corridors]');
  const hubLayer = svg.querySelector('[data-map-hubs]');
  const tooltip = viewport.querySelector('.map-tooltip');
  const detail = root.querySelector('.map-detail');
  const motion = matchMedia('(prefers-reduced-motion: reduce)');
  const camera = { scale: 1, x: 0, y: 0 };
  let selection;
  let current;
  let topology;
  let drag;
  let dragged = false;
  let hovering;

  function drawCamera() {
    camera.x = Math.max(WIDTH * (0.7 - camera.scale), Math.min(WIDTH * 0.3, camera.x));
    camera.y = Math.max(HEIGHT * (0.7 - camera.scale), Math.min(HEIGHT * 0.3, camera.y));
    layer.setAttribute('transform', `translate(${camera.x} ${camera.y}) scale(${camera.scale})`);
  }

  function point(event) {
    return new DOMPoint(event.clientX, event.clientY).matrixTransform(svg.getScreenCTM().inverse());
  }

  function zoom(factor, center = { x: WIDTH / 2, y: HEIGHT / 2 }) {
    const scale = Math.max(0.8, Math.min(3.5, camera.scale * factor));
    const ratio = scale / camera.scale;
    camera.x = center.x - (center.x - camera.x) * ratio;
    camera.y = center.y - (center.y - camera.y) * ratio;
    camera.scale = scale;
    drawCamera();
  }

  function renderDetail() {
    if (!selection) return;
    const focusedCorridor = detail.contains(document.activeElement) ? document.activeElement.dataset.mapId : null;
    const { id, kind } = selection;
    if (kind === 'hub') {
      const region = current.regions.find(({ index }) => index === id);
      if (!region) return;
      const corridors = current.corridors.flatMap((corridor, index) => {
        const { from_idx, to_idx, from_name, to_name, load_ratio } = corridor;
        const other = from_idx === id ? to_name : to_idx === id ? from_name : '';
        return other ? [`<button type="button" class="map-corridor is-${loadBand(load_ratio)}"
          data-map-kind="corridor" data-map-id="${index}"><i></i>${escapeHtml(other)} <strong>${pct(load_ratio)}</strong></button>`] : [];
      });
      detail.innerHTML = `<div><h3>${escapeHtml(region.name_zh)}</h3><div class="muted">${escapeHtml(region.specialization)}</div></div>
        ${metrics([['人口占比', pct(region.population_share)], ['地租压力', `${fmt(region.land_rent_index)}×`],
          ['枢纽坐标', `${fmt(region.lon, 1)}°E · ${fmt(region.lat, 1)}°N`]])}
        <div class="map-corridor-list" aria-label="相连物流走廊">${corridors.join('')}</div>`;
      if (focusedCorridor !== null) detail.querySelector(`[data-map-id="${focusedCorridor}"]`)?.focus({ preventScroll: true });
    } else {
      const corridor = current.corridors[id];
      if (!corridor) return;
      detail.innerHTML = `<h3>${escapeHtml(corridor.from_name)} ↔ ${escapeHtml(corridor.to_name)}</h3>
        ${metrics([['负载率', pct(corridor.load_ratio)], ['当前负载', fmt(corridor.current_load)],
          ['运力', fmt(corridor.capacity)], ['货运成本率', pct(corridor.freight_cost_rate, 2)]])}`;
    }
  }

  function select(target) {
    const kind = target.dataset.mapKind;
    const id = Number(target.dataset.mapId);
    selection = { kind, id };
    markSelection();
    renderDetail();
    if (!svg.contains(target)) svg.querySelector(`[data-map-kind="${kind}"][data-map-id="${id}"]`)?.focus();
  }

  function markSelection() {
    for (const item of svg.querySelectorAll('[data-map-kind]')) {
      const selected = selection?.kind === item.dataset.mapKind && selection.id === Number(item.dataset.mapId);
      item.classList.toggle('is-selected', selected);
      item.setAttribute('aria-pressed', String(selected));
    }
  }

  function showTooltip(target, clientX, clientY) {
    const id = Number(target.dataset.mapId);
    const data = target.dataset.mapKind === 'hub'
      ? current.regions.find(({ index }) => index === id)
      : current.corridors[id];
    if (!data) return;
    hovering = { target, clientX, clientY };
    tooltip.textContent = target.dataset.mapKind === 'hub'
      ? `${data.name_zh} · 人口 ${pct(data.population_share)}`
      : `${data.from_name} ↔ ${data.to_name} · ${pct(data.load_ratio)}`;
    tooltip.hidden = false;
    const bounds = viewport.getBoundingClientRect();
    tooltip.style.left = `${Math.max(8, Math.min(bounds.width - tooltip.offsetWidth - 8, clientX - bounds.left + 12))}px`;
    tooltip.style.top = `${Math.max(8, Math.min(bounds.height - tooltip.offsetHeight - 8, clientY - bounds.top + 14))}px`;
  }

  function hideTooltip() {
    hovering = null;
    tooltip.hidden = true;
  }

  root.addEventListener('click', (event) => {
    const control = event.target.closest('[data-map-zoom]');
    if (control) {
      if (control.dataset.mapZoom === 'reset') {
        Object.assign(camera, { scale: 1, x: 0, y: 0 });
        drawCamera();
      } else zoom(control.dataset.mapZoom === 'in' ? 1.25 : 0.8);
      return;
    }
    const target = event.target.closest('[data-map-kind]');
    if (target && (!svg.contains(target) || !dragged)) select(target);
  });
  svg.addEventListener('wheel', (event) => {
    event.preventDefault();
    zoom(event.deltaY < 0 ? 1.12 : 1 / 1.12, point(event));
  }, { passive: false });
  svg.addEventListener('pointerdown', (event) => {
    if (event.button !== 0 || !event.isPrimary) return;
    const p = point(event);
    drag = { id: event.pointerId, startX: p.x, startY: p.y, x: camera.x, y: camera.y };
    dragged = false;
  });
  svg.addEventListener('pointermove', (event) => {
    if (drag?.id === event.pointerId) {
      const p = point(event);
      const dx = p.x - drag.startX;
      const dy = p.y - drag.startY;
      if (dragged || Math.hypot(dx, dy) > 5) {
        if (!dragged) svg.setPointerCapture(event.pointerId);
        dragged = true;
        hideTooltip();
        camera.x = drag.x + dx;
        camera.y = drag.y + dy;
        drawCamera();
        return;
      }
    }
    const target = event.target.closest('[data-map-kind]');
    if (target) showTooltip(target, event.clientX, event.clientY);
    else hideTooltip();
  });
  for (const type of ['pointerup', 'pointercancel', 'lostpointercapture', 'pointerleave']) {
    svg.addEventListener(type, () => {
      drag = null;
      hideTooltip();
    });
  }
  svg.addEventListener('focusin', (event) => {
    const item = event.target.closest('[data-map-kind]');
    if (!item) return;
    const bounds = item.getBoundingClientRect();
    showTooltip(item, bounds.left + bounds.width / 2, bounds.bottom);
  });
  svg.addEventListener('focusout', hideTooltip);
  svg.addEventListener('keydown', (event) => {
    const item = event.target.closest('[data-map-kind]');
    if (item && ['Enter', ' '].includes(event.key)) select(item);
    else if (event.key === '+' || event.key === '=') zoom(1.25);
    else if (event.key === '-') zoom(0.8);
    else if (event.key === 'ArrowLeft') camera.x += 24;
    else if (event.key === 'ArrowRight') camera.x -= 24;
    else if (event.key === 'ArrowUp') camera.y += 24;
    else if (event.key === 'ArrowDown') camera.y -= 24;
    else return;
    event.preventDefault();
    event.stopPropagation();
    drawCamera();
  });

  function syncMotion() {
    if (motion.matches) svg.pauseAnimations?.();
    else svg.unpauseAnimations?.();
  }

  motion.addEventListener('change', syncMotion);
  return function updateMap(state) {
    current = state;
    const regions = new Map(state.regions.map((region) => [region.index, region]));
    const signature = JSON.stringify([
      state.regions.map(({ index, id, lon, lat }) => [index, id, lon, lat]),
      state.corridors.map(({ from_idx, to_idx }) => [from_idx, to_idx]),
    ]);
    if (signature !== topology) {
      topology = signature;
      hideTooltip();
      selection = state.regions.length ? { kind: 'hub', id: state.regions[0].index } : null;
      corridorLayer.innerHTML = state.corridors.map(({ from_idx, to_idx }, index) => {
        const path = routePath(regions.get(from_idx), regions.get(to_idx), index);
        const duration = (2.9 + index * 0.31).toFixed(2);
        return `<g class="map-corridor" data-map-kind="corridor" data-map-id="${index}" role="button" tabindex="0">
          <path class="map-route-hit" d="${path}" fill="none" stroke="transparent" stroke-width="15" pointer-events="stroke"/>
          <path class="map-route" id="spatialRoute${index}" d="${path}" fill="none" vector-effect="non-scaling-stroke"/>
          <circle class="map-pulse" r="3.2" pointer-events="none">
            <animateMotion dur="${duration}s" repeatCount="indefinite"><mpath href="#spatialRoute${index}"/></animateMotion>
          </circle>
        </g>`;
      }).join('');
      hubLayer.innerHTML = state.regions.map((region) => {
        const [x, y] = project(region.lon, region.lat);
        const [dx, dy, anchor, label] = LABELS[region.id] ?? [12, -13, 'start', region.name_zh];
        return `<g class="map-hub" data-map-kind="hub" data-map-id="${region.index}" role="button" tabindex="0" transform="translate(${x} ${y})">
          <circle r="15" fill="transparent"/><circle class="map-hub-ring" r="10"/><circle class="map-hub-core" r="4.5"/>
          <text class="map-label" x="${dx}" y="${dy}" text-anchor="${anchor}">${escapeHtml(label)}</text>
        </g>`;
      }).join('');
      syncMotion();
    }

    for (const [index, item] of [...corridorLayer.children].entries()) {
      const corridor = state.corridors[index];
      const band = loadBand(corridor.load_ratio);
      for (const key of ['low', 'mid', 'high']) item.classList.toggle(`is-${key}`, band === key);
      item.setAttribute('aria-label', `${corridor.from_name} 至 ${corridor.to_name} · 负载 ${pct(corridor.load_ratio)}`);
    }
    for (const item of hubLayer.children) {
      const region = regions.get(Number(item.dataset.mapId));
      item.setAttribute('aria-label', `${region.name_zh} · 人口 ${pct(region.population_share)}`);
    }
    markSelection();
    renderDetail();
    if (hovering) showTooltip(hovering.target, hovering.clientX, hovering.clientY);
  };
}

function setupMatrix(root) {
  const host = root.querySelector('.matrix-scroll');
  const detail = root.querySelector('.matrix-detail');
  let current;
  let signature;
  let selected = { from: 0, to: 0 };

  function showCell({ from, to } = selected) {
    const coefficient = current.a_matrix[from]?.[to];
    if (!Number.isFinite(coefficient)) return;
    const source = current.sectors[from];
    const destination = current.sectors[to];
    detail.innerHTML = `<span><strong>${escapeHtml(source.name_zh)} → ${escapeHtml(destination.name_zh)}</strong>
      <small class="muted">每单位目标部门产出的直接投入</small></span><span class="matrix-value">a<sub>${from + 1},${to + 1}</sub> = ${fmt(coefficient, 4)}</span>`;
  }

  const readCell = (button) => ({ from: Number(button.dataset.from), to: Number(button.dataset.to) });
  const cellAt = ({ from, to }) => host.querySelector(`[data-from="${from}"][data-to="${to}"]`);
  function setTabStop(cell) {
    host.querySelector('button[tabindex="0"]')?.setAttribute('tabindex', '-1');
    cell.tabIndex = 0;
  }

  host.addEventListener('pointerover', (event) => {
    const button = event.target.closest('.matrix-cell');
    if (button) showCell(readCell(button));
  });
  host.addEventListener('pointerleave', () => showCell());
  host.addEventListener('focusin', (event) => {
    const button = event.target.closest('.matrix-cell');
    if (button) showCell(readCell(button));
  });
  host.addEventListener('focusout', (event) => {
    if (!host.contains(event.relatedTarget)) showCell();
  });
  host.addEventListener('click', (event) => {
    const button = event.target.closest('.matrix-cell');
    if (!button) return;
    cellAt(selected)?.setAttribute('aria-pressed', 'false');
    selected = readCell(button);
    button.setAttribute('aria-pressed', 'true');
    setTabStop(button);
    showCell();
  });
  host.addEventListener('keydown', (event) => {
    const button = event.target.closest('.matrix-cell');
    if (!button) return;
    const position = readCell(button);
    if (event.key === 'ArrowLeft') position.to -= 1;
    else if (event.key === 'ArrowRight') position.to += 1;
    else if (event.key === 'ArrowUp') position.from -= 1;
    else if (event.key === 'ArrowDown') position.from += 1;
    else if (event.key === 'Home') position.to = 0;
    else if (event.key === 'End') position.to = current.sectors.length - 1;
    else return;
    event.preventDefault();
    event.stopPropagation();
    const next = cellAt(position);
    if (next) {
      setTabStop(next);
      next.focus();
    }
  });

  return function updateMatrix(state) {
    current = state;
    const { sectors, a_matrix: matrix } = state;
    const nextSignature = JSON.stringify([sectors.map(({ name_zh }) => name_zh), matrix]);
    if (signature === nextSignature) return;
    signature = nextSignature;
    const maximum = Math.max(0.0001, ...matrix.flat());
    const header = sectors.map(({ name_zh }, index) => `<th scope="col" title="${escapeHtml(name_zh)}" aria-label="${escapeHtml(name_zh)}">${String(index + 1).padStart(2, '0')}</th>`).join('');
    const rows = matrix.map((row, from) => {
      const source = escapeHtml(sectors[from].name_zh);
      const cells = row.map((value, to) => {
        const isSelected = from === selected.from && to === selected.to;
        const label = `${source} → ${escapeHtml(sectors[to].name_zh)} · ${fmt(value, 4)}`;
        return `<td><button type="button" class="matrix-cell" style="--heat:${value / maximum * 100}%"
          data-from="${from}" data-to="${to}" tabindex="${isSelected ? 0 : -1}" aria-label="${label}" aria-pressed="${isSelected}"></button></td>`;
      }).join('');
      return `<tr><th scope="row"><span class="matrix-index">${String(from + 1).padStart(2, '0')}</span> ${source}</th>${cells}</tr>`;
    }).join('');
    host.innerHTML = `<table class="klems-table" aria-label="KLEMS 十二部门投入产出系数矩阵">
      <thead><tr><th scope="col">投入 ↓ / 产出 →</th>${header}</tr></thead><tbody>${rows}</tbody></table>`;
    showCell();
  };
}

function comparisonMarkup(result) {
  const { baseline, intervention, tick, seed } = result;
  const rows = PILOT_METRICS.map(([label, field, format, formatDelta]) => {
    const delta = intervention[field] - baseline[field];
    return `<tr><th scope="row">${label}</th><td>${format(baseline[field])}</td>
      <td>${format(intervention[field])}</td><td>${formatDelta(delta)}</td></tr>`;
  }).join('');
  return `<div class="pilot-result-heading"><strong>${escapeHtml(intervention.sector_name_zh)}</strong><span class="tag">#${seed} · T${tick} · ${intervention.horizon_ticks} 期</span></div>
    <div class="table-scroll"><table class="data-table"><thead><tr><th scope="col">期间均值</th><th scope="col">A 基线</th>
      <th scope="col">B 干预</th><th scope="col">Δ</th></tr></thead><tbody>${rows}</tbody></table></div>
    <p class="muted">两组结果各自包含 POMDP 观测噪声，差值同时反映政策与噪声。</p>`;
}

export function mountSpatial(root, app) {
  root.innerHTML = `<div class="spatial-layout split-layout">
    <div class="spatial-main">
      <section class="panel spatial-map">
        ${sectionHead('五区物流拓扑', '空间遥测', '<span class="tag" data-spatial-counts></span>')}
        ${mapMarkup()}
      </section>
      <section class="panel spatial-matrix">
        ${sectionHead('KLEMS 技术矩阵', '部门直接投入系数', '<span class="tag">12 × 12</span>')}
        <div class="panel-body"><div class="matrix-scroll"></div><div class="matrix-detail"></div></div>
      </section>
    </div>
    <aside class="spatial-lab">
      <section class="panel spatial-ablation">
        ${sectionHead('机制消融', '科学实验', '<span class="tag" data-ablation-count></span>')}
        <div class="experiment-switches">${MECHANISMS.map(([key, label, description]) => `
          <label class="experiment-switch"><span><strong>${label}</strong><small class="muted">${description}</small></span>
            <input type="checkbox" role="switch" data-ablation="${key}" aria-label="${label}"></label>`).join('')}</div>
        <form class="panel-body control-line" data-seed-form>
          <label class="field"><span>世界种子</span><input type="number" name="seed" min="0" max="9007199254740991" step="1" required></label>
          <button type="submit">重置</button>
        </form>
      </section>
      <section class="panel spatial-pilot">
        ${sectionHead('政策试点沙箱', 'POMDP 对照实验', '<span class="tag">6 期 · A/B</span>')}
        <div class="panel-body">
          <form class="pilot-fields" data-pilot-form>
            <label class="field"><span>试点部门</span><select name="sector"></select></label>
            <div class="control-line">
              <label class="field"><span>行政定价权重</span><input name="admin" type="number" min="0" max="1" step="0.001" value="0.68"></label>
              <label class="field"><span>遥测投资占比</span><input name="telemetry" type="number" min="0" max="0.08" step="0.001" value="0.045"></label>
            </div>
            <button type="submit" class="primary">运行六期 A/B 试点</button>
          </form>
          <div class="pilot-result" aria-live="polite"><p class="empty">运行后查看基线与干预结果。</p></div>
        </div>
      </section>
    </aside>
  </div>`;

  const renderMap = setupMap(root);
  const renderMatrix = setupMatrix(root);
  const counts = root.querySelector('[data-spatial-counts]');
  const ablationCount = root.querySelector('[data-ablation-count]');
  const switches = [...root.querySelectorAll('[data-ablation]')];
  const seedForm = root.querySelector('[data-seed-form]');
  const seedInput = seedForm.elements.namedItem('seed');
  const seedButton = seedForm.querySelector('button');
  const pilotForm = root.querySelector('[data-pilot-form]');
  const pilotSector = pilotForm.elements.namedItem('sector');
  const pilotAdmin = pilotForm.elements.namedItem('admin');
  const pilotTelemetry = pilotForm.elements.namedItem('telemetry');
  const pilotButton = pilotForm.querySelector('button');
  const resultHost = root.querySelector('.pilot-result');
  let previousTick;
  let previousSeed;
  let previousSnapshot;
  let sectorOptions;
  let result;
  let renderedResult;
  let pilotPending = false;

  function updateAblation(state) {
    const active = MECHANISMS.filter(([key]) => state.ablation[key]).length;
    ablationCount.textContent = `${active} / ${MECHANISMS.length} 启用`;
    for (const input of switches) {
      if (!input.disabled) input.checked = state.ablation[input.dataset.ablation];
    }
  }

  function renderPilot(state) {
    const candidate = result ?? state.last_pilot;
    if (candidate === renderedResult || pilotPending) return;
    renderedResult = candidate;
    if (result) resultHost.innerHTML = comparisonMarkup(result);
    else if (candidate) {
      resultHost.innerHTML = `<div class="pilot-result-heading"><strong>${escapeHtml(candidate.sector_name_zh)}</strong><span class="tag">最近试点 · ${candidate.horizon_ticks} 期</span></div>${metrics([
        ['观测名义 GDP', fmt(candidate.mean_observed_gdp)], ['观测短缺率', pct(candidate.mean_observed_shortage)],
        ['观测月度通胀', pct(candidate.mean_observed_inflation)],
      ])}`;
    } else resultHost.innerHTML = '<p class="empty">运行后查看基线与干预结果。</p>';
  }

  for (const input of switches) {
    input.addEventListener('change', async () => {
      const key = input.dataset.ablation;
      const enabled = input.checked;
      input.disabled = true;
      try {
        await app.mutate('/api/ablation', (state) => ({ ablation: { ...state.ablation, [key]: enabled } }));
      } catch {
        // The command queue reports backend errors; the switch reads the authoritative state.
      } finally {
        input.disabled = false;
        updateAblation(app.state);
      }
    });
  }

  seedForm.addEventListener('submit', async (event) => {
    event.preventDefault();
    seedButton.disabled = true;
    seedButton.textContent = '重置中…';
    try {
      const state = await app.mutate('/api/reset', { seed: seedInput.valueAsNumber, warmup_ticks: 24 });
      seedInput.value = state.world_seed;
    } catch {
      // The command queue displays the error.
    } finally {
      seedButton.disabled = false;
      seedButton.textContent = '重置';
    }
  });

  pilotSector.addEventListener('change', () => app.selectSector(Number(pilotSector.value)));
  pilotForm.addEventListener('submit', async (event) => {
    event.preventDefault();
    const input = { sector_index: Number(pilotSector.value), horizon_ticks: 6 };
    const overrides = {};
    if (pilotAdmin.value !== '') overrides.admin_price_override = pilotAdmin.valueAsNumber;
    if (pilotTelemetry.value !== '') overrides.telemetry_override = pilotTelemetry.valueAsNumber;
    pilotPending = true;
    pilotButton.disabled = true;
    pilotButton.textContent = '运行对照中…';
    resultHost.setAttribute('aria-busy', 'true');
    try {
      await app.run('六期政策试点', async ({ request, commit }) => {
        const baseline = await request('/api/pilot', input);
        try {
          const intervention = await request('/api/pilot', { ...input, ...overrides });
          if (baseline.state.tick !== intervention.state.tick || baseline.state.world_seed !== intervention.state.world_seed) {
            commit(intervention.state);
            throw new Error('两组试点的世界快照不同，请重新运行试点。');
          }
          result = {
            baseline: baseline.pilot,
            intervention: intervention.pilot,
            tick: intervention.state.tick,
            seed: intervention.state.world_seed,
          };
          commit(intervention.state);
        } catch (error) {
          if (app.state.tick === baseline.state.tick && app.state.world_seed === baseline.state.world_seed) commit(baseline.state);
          throw error;
        }
      });
    } catch {
      // The command queue displays the error.
    } finally {
      pilotPending = false;
      pilotButton.disabled = false;
      pilotButton.textContent = '运行六期 A/B 试点';
      resultHost.removeAttribute('aria-busy');
      renderPilot(app.state);
    }
  });

  return function updateSpatial(state) {
    if (state !== previousSnapshot) {
      previousSnapshot = state;
      if (result?.seed !== state.world_seed || !state.last_pilot) result = null;
      if (previousSeed !== state.world_seed || state.tick < previousTick) {
        if (document.activeElement !== seedInput) seedInput.value = state.world_seed;
      }
      previousSeed = state.world_seed;
      previousTick = state.tick;
      counts.textContent = `${state.regions.length} 区域 · ${state.corridors.length} 走廊`;
      renderMap(state);
      renderMatrix(state);
      updateAblation(state);
      renderPilot(state);
    }
    const options = state.sectors.map(({ index, name_zh }) => `<option value="${index}">${escapeHtml(name_zh)}</option>`).join('');
    if (options !== sectorOptions) {
      pilotSector.innerHTML = options;
      sectorOptions = options;
    }
    pilotSector.value = app.sector;
  };
}
