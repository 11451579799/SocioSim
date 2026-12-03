import { fmt, pct, signed, escapeHtml, sectionHead, metrics } from './ui.js';

const teams = [
  { key: 'market', name: 'Market', color: 'var(--green)' },
  { key: 'ogas', name: 'OGAS LP', color: 'var(--accent)' },
  { key: 'angang', name: 'Angang', color: 'var(--blue)' },
];

const axes = [
  { label: '实际产出', field: 'mean_real_gdp', format: fmt, scale: (x, maxGdp) => x / maxGdp },
  { label: '就业率', field: 'mean_unemployment', format: pct, scale: x => 1 - x, inverse: true },
  { label: '供给满足率', field: 'mean_shortage_ratio', format: pct, scale: x => 1 - x, inverse: true },
  { label: '社会稳定', field: 'mean_stability', format: pct, scale: x => x },
  { label: '生态健康', field: 'ecology_health', format: pct, scale: x => x },
  { label: '价格价值贴合', field: 'mean_price_value_deviation', format: pct, scale: x => 1 - x, inverse: true },
];

const trajectoryMetrics = [
  { label: '实际 GDP', read: r => r.real_gdp, format: fmt },
  { label: '短缺率', read: r => r.shortage_ratio, format: pct },
  { label: '月度通胀', read: r => r.inflation_monthly, format: pct },
  { label: '利润率', read: r => r.marxian.general_profit_rate, format: pct },
  { label: '社会稳定', read: r => r.politics.social_stability_index, format: pct },
];

const failureModes = [
  ['CobwebOverSteering', '蛛网过度转向'],
  ['NaiveGullibility', '轻信噪声'],
  ['GoodhartExploitation', '古德哈特指标套利'],
  ['InstitutionalMismatch', '制度错配'],
];

const presets = [
  ['宏观快照', 'SELECT tick, real_gdp, shortage_ratio, inflation_monthly\nFROM ticks\nORDER BY tick DESC\nLIMIT 24'],
  ['部类与利润', 'SELECT tick, general_profit_rate, occ, bottleneck\nFROM ticks\nORDER BY tick DESC\nLIMIT 24'],
  ['股指与气候', 'SELECT tick, stock_index, social_stability, carbon_temp\nFROM ticks\nORDER BY tick DESC\nLIMIT 24'],
  ['运行汇总', 'SELECT COUNT(*) AS months, AVG(real_gdp) AS avg_gdp,\n       AVG(unemployment_rate) AS avg_unemployment,\n       MAX(shortage_ratio) AS peak_shortage\nFROM ticks'],
];

const radarPoint = (i, radius) => {
  const angle = i * Math.PI / 3 - Math.PI / 2;
  return [280 + Math.cos(angle) * radius, 146 + Math.sin(angle) * radius];
};

const radarPoints = radius => axes.map((_, i) => radarPoint(i, radius).join(',')).join(' ');

function radarMarkup(result) {
  const maxGdp = result ? Math.max(1, ...teams.map(team => result[team.key].mean_real_gdp)) : 1;
  const grid = [0.25, 0.5, 0.75, 1].map(r =>
    `<polygon points="${radarPoints(100 * r)}" fill="none" class="arena-chart-grid"/>`
  ).join('');
  const plots = result ? teams.map(team => {
    const points = axes.map((axis, i) => {
      const radius = 100 * Math.min(1, Math.max(0, axis.scale(result[team.key][axis.field], maxGdp)));
      return radarPoint(i, radius).join(',');
    }).join(' ');
    return `<polygon points="${points}" fill="${team.color}" fill-opacity=".12"
      stroke="${team.color}" stroke-width="2" vector-effect="non-scaling-stroke"/>`;
  }).join('') : '';
  const labels = axes.map((axis, i) => {
    const [x, y] = radarPoint(i, 130);
    return `<g class="arena-radar-point" data-axis="${i}" role="button" tabindex="0" aria-label="${axis.label}">
      <rect x="${x - 44}" y="${y - 11}" width="88" height="22" rx="4" fill="transparent"/>
      <text x="${x}" y="${y}" dominant-baseline="middle" text-anchor="middle" class="arena-axis-label">${axis.label}</text>
    </g>`;
  }).join('');
  return `<svg class="arena-chart" viewBox="0 0 560 292" role="group" aria-label="三方六维帕累托雷达">
    ${grid}
    ${axes.map((_, i) => {
      const [x, y] = radarPoint(i, 100);
      return `<line x1="280" y1="146" x2="${x}" y2="${y}" class="arena-chart-grid"/>`;
    }).join('')}
    ${plots}${labels}
  </svg>`;
}

function radarValues(result, axisIndex) {
  const axis = axes[axisIndex];
  if (!result) return '运行竞技后可查看各制度的轴值。';
  return teams.map(team => {
    const raw = result[team.key][axis.field];
    return `<span><b>${team.name}</b> ${axis.format(axis.inverse ? 1 - raw : raw)}</span>`;
  }).join('');
}

function legendMarkup() {
  return teams.map(team =>
    `<span><i class="arena-series-key" style="--series:${team.color}"></i>${team.name}</span>`
  ).join('');
}

function trajectoryMarkup(result, metricIndex) {
  const metric = trajectoryMetrics[metricIndex];
  const reports = result ? teams.map(team => result[`${team.key}_reports`]) : [];
  const all = reports.flat();
  const values = all.map(metric.read).filter(Number.isFinite);
  const minTick = all.length ? Math.min(...all.map(report => report.tick)) : 1;
  const maxTick = all.length ? Math.max(...all.map(report => report.tick)) : minTick;
  const rawMin = values.length ? Math.min(...values) : 0;
  const rawMax = values.length ? Math.max(...values) : 1;
  const margin = (rawMax - rawMin || Math.abs(rawMax) || 1) * 0.09;
  const low = rawMin - margin;
  const high = rawMax + margin;
  const x = tick => 67 + (tick - minTick) / (maxTick - minTick || 1) * 581;
  const y = value => 140 - (value - low) / (high - low) * 122;
  const grid = [0, 0.25, 0.5, 0.75, 1].map(fraction => {
    const value = low + (high - low) * fraction;
    const yPos = y(value);
    return `<line x1="67" y1="${yPos}" x2="648" y2="${yPos}" class="arena-chart-grid"/>
      <text x="61" y="${yPos}" dominant-baseline="middle" text-anchor="end" class="arena-axis-label">
        ${all.length ? metric.format(value) : '—'}</text>`;
  }).join('');
  const ticks = [...new Set([0, 0.25, 0.5, 0.75, 1].map(
    f => Math.round(minTick + (maxTick - minTick) * f)
  ))].map(tick =>
    `<text x="${x(tick)}" y="160" text-anchor="middle" class="arena-axis-label">T${tick}</text>`
  ).join('');
  const paths = teams.map((team, i) => {
    const coords = (reports[i] ?? []).flatMap(report => {
      const value = metric.read(report);
      return Number.isFinite(value) ? [`${x(report.tick).toFixed(2)},${y(value).toFixed(2)}`] : [];
    }).join(' ');
    return `<polyline points="${coords}" stroke="${team.color}" fill="none"
      stroke-width="2" vector-effect="non-scaling-stroke"/>`;
  }).join('');
  const svg = `<svg class="arena-chart arena-trajectory" viewBox="0 0 670 175" role="img"
    aria-label="${metric.label}三方月度轨迹"${all.length ? ' tabindex="0"' : ''}>
    ${grid}${all.length ? ticks : ''}${paths}
    <line data-trajectory-cursor x1="0" x2="0" y1="18" y2="140"
      stroke="var(--muted)" stroke-dasharray="4 4" visibility="hidden"/>
  </svg>`;
  return { svg, reports, x, minTick, maxTick };
}

function diagnosticsMarkup(result) {
  return failureModes.map(([id, label]) => {
    const rows = result ? teams.map(team => {
      const finding = result[team.key].diagnostics.find(item => item.mode === id);
      if (!finding) return '';
      return `<div class="arena-diagnostic-row">
        <span>${team.name}</span><meter min="0" max="1" value="${finding.severity}"
          aria-label="${team.name} ${escapeHtml(finding.mode_zh)}严重度"></meter>
        <strong>${pct(finding.severity)}</strong>
      </div>`;
    }).join('') : '';
    const summaries = result ? teams.flatMap(team => {
      const finding = result[team.key].diagnostics.find(item => item.mode === id);
      return finding ? [`<p><b>${team.name}</b> ${escapeHtml(finding.summary_zh)}</p>`] : [];
    }).join('') : '';
    return `<article class="arena-diagnostic">
      <h3>${label}</h3><span class="muted">${id}</span>
      ${rows || '<p class="muted">等待竞技结果</p>'}
      ${summaries ? `<details><summary>诊断依据</summary>${summaries}</details>` : ''}
    </article>`;
  }).join('');
}

function reportMarkup(report, state) {
  const live = report.tick === state.tick;
  const assets = live ? state.ledger : null;
  const fiscalEntries = [
    ['M1 货币存量', fmt(report.money_supply_m1)],
    ['国债 / 年化 GDP', pct(report.gov_debt_to_gdp_annual)],
    ['资本充足率 CAR', pct(report.bank_car)],
    ['流动性覆盖率 LCR', pct(report.bank_lcr)],
    ['银行贷款', assets ? fmt(assets.bank_loans_total) : '—'],
    ['银行权益', assets ? fmt(assets.bank_equity) : '—'],
    ['净金融资产 i128', assets ? escapeHtml(assets.net_financial_assets_raw) : '—'],
  ];
  return `<div class="arena-report">
    <h3>宏观实况</h3>
    ${metrics([
      ['实际 GDP', fmt(report.real_gdp)], ['名义 GDP', fmt(report.nominal_gdp)],
      ['月度通胀', `${signed(report.inflation_monthly * 100)}%`],
      ['短缺率', pct(report.shortage_ratio)],
      ['社会稳定', pct(report.politics.social_stability_index)],
      ['利润率', pct(report.marxian.general_profit_rate)],
    ])}
    <h3>${live ? '当前 SFC 账本' : '历史金融摘要'}</h3>
    ${metrics(live ? fiscalEntries : fiscalEntries.slice(0, 4))}
    ${live ? '' : '<p class="muted">历史报告含 M1、政府债务比率、CAR 和 LCR。逐账户账本来自当前期快照。</p>'}
  </div>`;
}

function compareCells(left, right) {
  const l = left.trim();
  const r = right.trim();
  if (/^[+-]?\d+$/.test(l) && /^[+-]?\d+$/.test(r)) {
    const a = BigInt(l);
    const b = BigInt(r);
    return a < b ? -1 : Number(a > b);
  }
  if (l && r && Number.isFinite(Number(l)) && Number.isFinite(Number(r))) {
    return Number(l) - Number(r);
  }
  return left.localeCompare(right, 'zh-CN', { numeric: true });
}

export function mountArena(root, app) {
  root.innerHTML = `<div class="arena-workbench">
    <div class="arena-grid split-layout">
      <section class="panel">
        ${sectionHead('三方竞技场', 'Market / OGAS LP / Angang', '<span class="tag" data-arena-seed></span>')}
        <div class="panel-body">
          <div class="control-line">
            <div class="segmented" role="group" aria-label="竞技期数">
              ${[60, 120, 240].map(tick =>
                `<button type="button" data-horizon="${tick}" aria-pressed="${tick === 120}">${tick} 期</button>`
              ).join('')}
            </div>
            <label class="field">冲击情景 <select data-arena-shock></select></label>
            <button class="primary" type="button" data-run-arena>启动竞技</button>
          </div>
          <div class="arena-legend">${legendMarkup()}</div>
          <div data-arena-radar></div>
          <div data-arena-axis class="arena-legend" aria-live="polite"></div>
          <p class="muted">GDP 按本轮最高值归一。其余五轴按 0–1 比例绘制。选择轴标签查看数值。</p>
          <div class="control-line">
            <h3>月度轨迹</h3>
            <label class="field"><span class="sr-only">轨迹指标</span><select data-arena-metric>
              ${trajectoryMetrics.map(({ label }, i) => `<option value="${i}">${label}</option>`).join('')}
            </select></label>
          </div>
          <div data-arena-trajectory></div>
          <div data-trajectory-values class="arena-legend" aria-live="off"></div>
        </div>
      </section>
      <section class="panel">
        ${sectionHead('模型分配器', 'POMDP / JSON Schema')}
        <div class="panel-body">
          <form data-llm-provider autocomplete="off">
            <label class="field">Base URL <input type="url" data-llm-base required></label>
            <label class="field">模型 <input type="text" data-llm-model required></label>
            <label class="field">API Key <input type="password" data-llm-key autocomplete="new-password"></label>
            <label class="control-line"><input type="checkbox" data-llm-clear> 清除当前密钥</label>
            <button type="submit">应用模型配置</button>
            <p class="muted" data-llm-provider-status role="status">留空保留当前密钥。</p>
          </form>
          <div class="control-line">
            <button type="button" data-run-llm>请求决策</button>
          </div>
          <label class="control-line"><input type="checkbox" data-llm-apply> 采纳并执行建议工具</label>
          <p class="muted" data-llm-message aria-live="polite"></p>
          <details open>
            <summary data-llm-source>实时 POMDP 输入</summary>
            <pre class="arena-json" data-llm-input tabindex="0"></pre>
          </details>
          <details data-llm-request hidden>
            <summary data-llm-request-title>最近一次请求输入</summary>
            <pre class="arena-json" data-llm-request-input tabindex="0"></pre>
          </details>
          <details open>
            <summary>Schema 校验结果</summary>
            <pre class="arena-json" data-llm-output tabindex="0">等待模型返回</pre>
          </details>
        </div>
      </section>
    </div>
    <section class="panel">
      ${sectionHead('控制论失效诊断')}
      <div class="panel-body arena-diagnostics" data-arena-diagnostics></div>
    </section>
    <div class="arena-replay-grid split-layout">
      <section class="panel">
        ${sectionHead('历史账本回溯', 'TICK REPLAY', '<output class="tag" data-replay-tick></output>')}
        <div class="panel-body">
          <label class="field"><span class="sr-only">历史推演月份</span><input type="range" min="0" max="0" value="0" data-replay-input></label>
          <div class="control-line">
            <span class="muted" data-replay-span></span><button type="button" data-replay-live>回到最新期</button>
          </div>
          <div data-replay-report></div>
        </div>
      </section>
      <section class="panel">
        ${sectionHead('DataFusion 56 SQL', 'PARQUET / TICKS')}
        <div class="panel-body">
          <div class="button-row" aria-label="SQL 预设">
            ${presets.map(([label], i) => `<button type="button" data-sql-preset="${i}">${label}</button>`).join('')}
          </div>
          <label class="field"><span class="sr-only">SQL 查询</span>
            <textarea class="arena-sql-editor" rows="5" spellcheck="false" data-sql-editor>${escapeHtml(presets[0][1])}</textarea>
          </label>
          <div class="control-line">
            <button type="button" class="primary" data-run-sql>执行查询</button><kbd>Ctrl + Enter</kbd>
            <output class="muted" data-sql-summary aria-live="polite"></output>
          </div>
          <p class="arena-path muted" data-sql-path hidden></p>
          <div class="table-scroll" data-sql-grid hidden><table class="data-table">
            <caption class="sr-only">SQL 查询结果</caption><thead></thead><tbody></tbody>
          </table></div>
        </div>
      </section>
    </div>
  </div>`;

  const find = selector => root.querySelector(selector);
  const arenaButton = find('[data-run-arena]');
  const shock = find('[data-arena-shock]');
  const metricSelect = find('[data-arena-metric]');
  const chart = find('[data-arena-trajectory]');
  const chartValues = find('[data-trajectory-values]');
  const radar = find('[data-arena-radar]');
  const axisDetail = find('[data-arena-axis]');
  const llmButton = find('[data-run-llm]');
  const llmSource = find('[data-llm-source]');
  const llmInput = find('[data-llm-input]');
  const llmRequest = find('[data-llm-request]');
  const llmOutput = find('[data-llm-output]');
  const llmMessage = find('[data-llm-message]');
  const providerForm = find('[data-llm-provider]');
  const providerBase = find('[data-llm-base]');
  const providerModel = find('[data-llm-model]');
  const providerKey = find('[data-llm-key]');
  const providerClear = find('[data-llm-clear]');
  const providerStatus = find('[data-llm-provider-status]');
  const replay = find('[data-replay-input]');
  const liveButton = find('[data-replay-live]');
  const sqlButton = find('[data-run-sql]');
  const sqlEditor = find('[data-sql-editor]');
  const sqlSummary = find('[data-sql-summary]');
  const sqlPath = find('[data-sql-path]');
  const sqlGrid = find('[data-sql-grid]');
  const sqlHead = sqlGrid.querySelector('thead');
  const sqlBody = sqlGrid.querySelector('tbody');
  let horizon = 120;
  let arenaResult;
  let chosenAxis = 0;
  let metricIndex = 0;
  let trajectory;
  let hoveredTick;
  let replayIndex;
  let previousState;
  let sqlResult;
  let sqlSort;

  function showAxis(index) {
    chosenAxis = index;
    axisDetail.innerHTML = `<strong>${axes[index].label}</strong>${radarValues(arenaResult, index)}`;
    for (const axis of radar.querySelectorAll('[data-axis]')) {
      axis.setAttribute('aria-pressed', String(Number(axis.dataset.axis) === index));
    }
  }

  function showTrajectoryTick(tick) {
    if (!arenaResult || tick === hoveredTick) return;
    hoveredTick = tick;
    const cursor = chart.querySelector('[data-trajectory-cursor]');
    cursor.setAttribute('visibility', 'visible');
    cursor.setAttribute('x1', trajectory.x(tick));
    cursor.setAttribute('x2', trajectory.x(tick));
    const metric = trajectoryMetrics[metricIndex];
    chartValues.innerHTML = `<strong>T${tick}</strong>` + teams.map((team, i) => {
      const report = trajectory.reports[i].find(item => item.tick === tick);
      return `<span><i class="arena-series-key" style="--series:${team.color}"></i>
        ${team.name} <b>${report ? metric.format(metric.read(report)) : '—'}</b></span>`;
    }).join('');
  }

  function renderTrajectory() {
    trajectory = trajectoryMarkup(arenaResult, metricIndex);
    chart.innerHTML = trajectory.svg;
    hoveredTick = undefined;
    chartValues.textContent = '运行竞技后比较各制度的月度指标。';
    showTrajectoryTick(trajectory.maxTick);
  }

  function renderArena() {
    radar.innerHTML = radarMarkup(arenaResult);
    showAxis(chosenAxis);
    renderTrajectory();
    find('[data-arena-diagnostics]').innerHTML = diagnosticsMarkup(arenaResult);
    renderArenaSeed();
  }

  function renderArenaSeed() {
    const seed = arenaResult?.market.world_seed ?? app.state?.world_seed;
    find('[data-arena-seed]').textContent = arenaResult
      ? `结果 #${seed} · ${arenaResult.market.ticks} 期`
      : `种子 #${seed ?? '—'}`;
  }

  async function runArena() {
    if (arenaButton.disabled) return;
    arenaButton.disabled = true;
    arenaButton.textContent = '推演中…';
    const body = { ticks: horizon };
    if (shock.value) body.shock = shock.value;
    try {
      arenaResult = await app.read('/api/arena', body);
      renderArena();
      const collapsed = teams.filter(team => arenaResult[team.key].collapsed);
      app.notify(`#${arenaResult.market.world_seed} · ${arenaResult.market.ticks} 期竞技完成${collapsed.length ?
        ` · 崩溃轨迹 ${collapsed.map(team => team.name).join(' / ')}` : ''}`);
    } catch {
      // The app reports HTTP errors through the shared toast.
    } finally {
      arenaButton.disabled = false;
      arenaButton.textContent = '启动竞技';
    }
  }

  function llmPayload(state) {
    return JSON.stringify({ observation: state.latest_obs, current_policy: state.policy }, null, 2);
  }

  function renderLlmSource(state) {
    llmSource.textContent = state.latest_obs
      ? `实时 POMDP 输入 · T${state.latest_obs.tick}`
      : '实时 POMDP 输入';
    llmInput.textContent = state.latest_obs ? llmPayload(state) : '等待观测';
  }

  function showProvider(state) {
    providerBase.value = state.base_url;
    providerModel.value = state.model;
    providerStatus.textContent = state.has_api_key ? '密钥已配置，留空保留。' : '当前未配置密钥。';
  }

  async function updateProvider(event) {
    event.preventDefault();
    const button = providerForm.querySelector('button');
    button.disabled = true;
    try {
      const update = {
        base_url: providerBase.value,
        model: providerModel.value,
        api_key: providerClear.checked ? null : providerKey.value,
      };
      providerKey.value = '';
      showProvider(await app.read('/api/ai/provider', update));
      providerClear.checked = false;
    } catch (error) {
      providerStatus.textContent = error.message;
    } finally {
      button.disabled = false;
    }
  }

  async function runLlm() {
    if (llmButton.disabled) return;
    const body = { apply: find('[data-llm-apply]').checked };
    llmButton.disabled = true;
    llmButton.textContent = '请求中…';
    llmMessage.textContent = '等待模型返回工具调用。';
    llmOutput.textContent = 'Schema 校验等待模型返回';
    try {
      const reply = await app.run('模型分配器', async ({ request, commit, getState }) => {
        const snapshot = getState();
        llmRequest.hidden = false;
        find('[data-llm-request-title]').textContent =
          `最近一次请求输入 · T${snapshot.latest_obs?.tick ?? '—'}`;
        find('[data-llm-request-input]').textContent = llmPayload(snapshot);
        const result = await request('/api/llm/decide', body);
        if (result.state) commit(result.state);
        return result;
      });
      llmMessage.textContent = reply.message;
      llmOutput.textContent = JSON.stringify({
        ok: reply.ok, tool_call: reply.tool_call, message: reply.message,
      }, null, 2);
    } catch (error) {
      llmMessage.textContent = error.message;
      llmOutput.textContent = '请求结束';
    } finally {
      llmButton.disabled = false;
      llmButton.textContent = '请求决策';
    }
  }

  function renderReplay(state) {
    const reports = state?.report_history ?? [];
    const last = reports.length - 1;
    replay.max = Math.max(last, 0);
    replay.disabled = last < 1;
    liveButton.disabled = replayIndex === undefined || last < 0;
    if (last < 0) {
      find('[data-replay-report]').textContent = '等待推演报告。';
      return;
    }
    const i = Math.min(replayIndex ?? last, last);
    const report = reports[i];
    replay.value = i;
    replay.setAttribute('aria-valuetext', `T${report.tick}`);
    find('[data-replay-tick]').value = `T${report.tick}`;
    find('[data-replay-span]').textContent = `T${reports[0].tick} — T${reports[last].tick}`;
    find('[data-replay-report]').innerHTML = reportMarkup(report, state);
  }

  function renderSqlRows() {
    const rows = [...sqlResult.rows];
    if (sqlSort) {
      rows.sort((a, b) => sqlSort.order * compareCells(a[sqlSort.column], b[sqlSort.column]));
    }
    for (const [i, th] of Array.from(sqlHead.querySelectorAll('th')).entries()) {
      const selected = sqlSort?.column === i;
      th.setAttribute('aria-sort', selected ? (sqlSort.order > 0 ? 'ascending' : 'descending') : 'none');
      th.querySelector('span').textContent = selected ? (sqlSort.order > 0 ? ' ↑' : ' ↓') : '';
    }
    sqlBody.innerHTML = rows.map(row =>
      `<tr>${row.map(cell => `<td>${escapeHtml(cell)}</td>`).join('')}</tr>`
    ).join('');
  }

  async function runSql() {
    if (sqlButton.disabled) return;
    const sql = sqlEditor.value.trim();
    if (!sql) {
      sqlSummary.value = '请输入 SQL 查询。';
      return;
    }
    sqlButton.disabled = true;
    sqlSummary.value = '正在查询…';
    try {
      sqlResult = await app.read('/api/sql', { sql });
      sqlSort = undefined;
      sqlPath.textContent = sqlResult.parquet_path;
      sqlPath.hidden = !sqlResult.parquet_path;
      sqlSummary.value = `预览 ${sqlResult.rows.length} 行${sqlResult.rows.length === 32 ? '（返回上限）' : ''}`;
      sqlGrid.hidden = !sqlResult.headers.length;
      sqlHead.innerHTML = `<tr>${sqlResult.headers.map((header, i) =>
        `<th scope="col"><button type="button" data-sql-sort="${i}">${escapeHtml(header)}<span></span></button></th>`
      ).join('')}</tr>`;
      renderSqlRows();
    } catch (error) {
      sqlSummary.value = error.message;
      sqlPath.hidden = true;
      sqlGrid.hidden = true;
    } finally {
      sqlButton.disabled = false;
    }
  }

  root.addEventListener('click', event => {
    const horizonButton = event.target.closest('[data-horizon]');
    if (horizonButton) {
      horizon = Number(horizonButton.dataset.horizon);
      for (const button of root.querySelectorAll('[data-horizon]')) {
        button.setAttribute('aria-pressed', String(button === horizonButton));
      }
    }
    const axis = event.target.closest('[data-axis]');
    if (axis) showAxis(Number(axis.dataset.axis));
    const preset = event.target.closest('[data-sql-preset]');
    if (preset) {
      sqlEditor.value = presets[Number(preset.dataset.sqlPreset)][1];
      sqlEditor.focus();
    }
    const sort = event.target.closest('[data-sql-sort]');
    if (sort) {
      const column = Number(sort.dataset.sqlSort);
      sqlSort = { column, order: sqlSort?.column === column ? -sqlSort.order : 1 };
      renderSqlRows();
    }
  });
  radar.addEventListener('keydown', event => {
    const axis = event.target.closest('[data-axis]');
    if (!axis || !['Enter', ' '].includes(event.key)) return;
    event.preventDefault();
    event.stopPropagation();
    showAxis(Number(axis.dataset.axis));
  });
  metricSelect.addEventListener('change', () => {
    metricIndex = Number(metricSelect.value);
    renderTrajectory();
  });
  chart.addEventListener('pointermove', event => {
    if (!arenaResult) return;
    const svg = chart.querySelector('svg');
    const matrix = svg.getScreenCTM();
    if (!matrix) return;
    const { x } = new DOMPoint(event.clientX, event.clientY).matrixTransform(matrix.inverse());
    const fraction = Math.min(1, Math.max(0, (x - 67) / 581));
    showTrajectoryTick(Math.round(trajectory.minTick + fraction * (trajectory.maxTick - trajectory.minTick)));
  });
  chart.addEventListener('keydown', event => {
    if (!arenaResult || !['ArrowLeft', 'ArrowRight'].includes(event.key)) return;
    event.preventDefault();
    event.stopPropagation();
    const next = hoveredTick + (event.key === 'ArrowLeft' ? -1 : 1);
    showTrajectoryTick(Math.min(trajectory.maxTick, Math.max(trajectory.minTick, next)));
  });
  replay.addEventListener('input', () => {
    const at = Number(replay.value);
    replayIndex = at === Number(replay.max) ? undefined : at;
    renderReplay(app.state);
  });
  liveButton.addEventListener('click', () => {
    replayIndex = undefined;
    renderReplay(app.state);
  });
  sqlEditor.addEventListener('keydown', event => {
    if (!event.ctrlKey || event.key !== 'Enter' || event.isComposing) return;
    event.preventDefault();
    void runSql();
  });
  arenaButton.addEventListener('click', runArena);
  llmButton.addEventListener('click', runLlm);
  providerForm.addEventListener('submit', updateProvider);
  void app.read('/api/ai/provider').then(showProvider).catch(error => {
    providerStatus.textContent = error.message;
  });
  sqlButton.addEventListener('click', runSql);
  renderArena();

  return function update(state) {
    if (!state) return;
    const available = state.shock_options;
    if (!shock.options.length) {
      shock.innerHTML = '<option value="">沿用主仿真冲击</option>' + available.map(option =>
        `<option value="${escapeHtml(option.id)}">${escapeHtml(option.label_zh)}</option>`
      ).join('');
    }
    renderArenaSeed();
    if (previousState && (previousState.world_seed !== state.world_seed || previousState.tick > state.tick)) {
      replayIndex = undefined;
    }
    previousState = state;
    renderReplay(state);
    renderLlmSource(state);
  };
}
