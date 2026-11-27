import {
  bindPolicy, escapeHtml as esc, fmt, meter, metrics, pct, policyField,
  sectionHead, sectorControls, sectorOptions, signed, syncPolicy,
} from './ui.js';

const categories = [
  ['定价配给', [
    ['admin_price_weight', '全行业行政定价', 0, 1, 0.001, 'all'],
    ['rationing_weight', '全行业实物配给', 0, 1, 0.001, 'all'],
    ['price_band_limit', '价格波动带宽', 0.01, 1],
    ['bailout_rate', '全行业纾困比例', 0, 1, 0.001, 'all'],
    ['guided_price', '所选部门指导价格', 0.05, 50, 0.01, 'sector'],
  ]],
  ['治理民主', [
    ['workplace_democracy', '工作场所民主', 0, 1],
    ['centralization_degree', '中央集权度', 0, 1],
    ['share_capital', '资本分配权重', 0, 1],
    ['share_labor', '劳动分配权重', 0, 1],
    ['share_state', '国家分配权重', 0, 1],
  ]],
  ['财税生态', [
    ['income_tax_base', '基础所得税率', 0, 0.65],
    ['income_tax_progressivity', '所得税累进率', 0, 0.5],
    ['corp_tax_rate', '企业税率', 0, 0.6],
    ['vat_rate', '增值税率', 0, 0.35],
    ['carbon_tax_rate', '碳税率', 0, 0.30],
    ['welfare_transfer_share', '福利转移占比', 0, 0.25],
    ['public_investment_share', '公共投资占比', 0.05, 0.50],
  ]],
  ['金融遥测', [
    ['policy_interest_rate', '政策利率', 0, 0.25],
    ['reserve_requirement', '准备金率', 0.02, 0.40],
    ['car_minimum', 'CAR 下限', 0.04, 0.25],
    ['lcr_minimum', 'LCR 下限', 0.05, 0.50],
    ['stock_market_openness', '股票市场开放度', 0, 1],
    ['lolr_facility_cap', '最后贷款人额度', 0, 1],
    ['policy_credit_quota', '政策信贷配额', 0, 1],
    ['bankruptcy_equity_threshold', '破产净值阈值', -0.5, 0.2],
    ['telemetry_investment', '遥测投资占比', 0, 0.08],
    ['audit_probability', '稽核概率', 0, 1],
    ['audit_penalty_mult', '稽核惩罚倍数', 0.5, 10, 0.01],
    ['ratchet_coefficient', '棘轮系数', 0, 1],
    ['whistleblower_bounty', '举报奖励', 0, 0.10],
  ]],
];

const ledgers = ['SFC 复式与部类', '人口生态与叙事', 'POMDP 迷雾与稽查'];
const anchors = [
  ['market', '市场基准'], ['keynesian', '凯恩斯'], ['ogas', 'OGAS'], ['angang', '鞍钢宪法'],
];
const ledgerNodes = [
  ['households', '住户部门', 'HOUSEHOLDS', 24, 31],
  ['firms', '企业部门', 'FIRMS', 548, 31],
  ['state', '政府部门', 'GOVERNMENT', 24, 173],
  ['bank', '银行体系', 'BANKING', 548, 173],
];
const departments = [
  ['DeptI', 'I · 生产资料', 24, 40, 'start', 'dept_i_share'],
  ['DeptII', 'II · 消费资料', 476, 692, 'end', 'dept_ii_share'],
];

function kpiSpark(history, extract) {
  const values = history.slice(-24).map(extract).filter(Number.isFinite);
  if (values.length < 2) return '';
  const low = Math.min(...values);
  const span = Math.max(...values) - low || 1;
  const path = values.map((value, index) =>
    `${index ? 'L' : 'M'}${index * 100 / (values.length - 1)},${31 - ((value - low) / span) * 25}`).join(' ');
  return `<svg class="kpi-spark" viewBox="0 0 100 35" aria-hidden="true"><path class="spark-fill" d="${path} L100,35 H0Z"/><path class="spark-line" d="${path}" vector-effect="non-scaling-stroke"/></svg>`;
}

function kpis(state) {
  const { latest_report: current, report_history: history, ledger } = state;
  const prior = history.at(-2);
  const gdp = current?.real_gdp;
  const delta = prior?.real_gdp ? gdp / prior.real_gdp - 1 : null;
  const cards = [
    ['实际 GDP', 'REAL OUTPUT', fmt(gdp, 2), `失业率 ${pct(current?.unemployment_rate)}`,
      Number.isFinite(delta) ? `${signed(delta * 100)}% MoM` : '', delta < 0 ? 'negative' : 'positive', r => r.real_gdp],
    ['社会稳定度', 'SOCIAL STABILITY', pct(current?.politics.social_stability_index),
      `政策公信力 ${pct(current?.politics.policy_credibility)}`, '', 'positive', r => r.politics.social_stability_index],
    ['供应链瓶颈', 'SUPPLY BOTTLENECK', pct(current?.supply_chain_bottleneck),
      `短缺率 ${pct(current?.shortage_ratio)}`, '', 'amber', r => r.supply_chain_bottleneck],
    ['货币供应 M1', 'BANKING & SFC', fmt(current?.money_supply_m1, 2),
      `CAR ${pct(ledger.bank_car)} · LCR ${pct(ledger.bank_lcr)}`,
      ledger.exact_conservation_ok ? `${esc(ledger.net_financial_assets_raw)}_i128` : '守恒失败', ledger.exact_conservation_ok ? 'positive' : 'negative', r => r.money_supply_m1],
  ];
  return cards.map(([label, caption, value, detail, flag, tone, read]) => `
    <article class="kpi-card ${tone}"><div class="kpi-top"><h2>${label}</h2><span>${caption}</span></div>
    <div class="kpi-value">${value}</div>${kpiSpark(history, read)}
    <div class="kpi-bottom"><span>${detail}</span>${flag ? `<span class="kpi-flag">${flag}</span>` : ''}</div></article>`).join('');
}

function diagram() {
  return `<svg class="ledger-svg" viewBox="0 0 732 254" aria-labelledby="ledger-diagram-title">
    <title id="ledger-diagram-title">Godley–Lavoie 复式账本，选择账户查看金额</title>
    <defs><pattern id="ledger-grid" width="18" height="18" patternUnits="userSpaceOnUse"><path d="M18 0H0v18" fill="none" class="svg-grid-line"/></pattern></defs>
    <rect width="732" height="254" fill="url(#ledger-grid)"/>
    <path class="ledger-link" d="M107 93v35h518V93M107 173v-45m518 45v-45M366 109v19"/>
    <text class="ledger-wire-label" x="207" y="121">存款</text><text class="ledger-wire-label" x="498" y="121">信贷</text>
    <text class="ledger-wire-label" x="118" y="155">国债</text><text class="ledger-wire-label" x="616" y="155" text-anchor="end">准备金</text>
    <rect class="ledger-core" x="285" y="69" width="162" height="43" rx="6"/>
    <text class="ledger-core-label" x="366" y="95" text-anchor="middle" id="diagram-sfc">SFC</text>
    ${ledgerNodes.map(([id, title, en, x, y]) => `<g class="ledger-node" data-ledger-node="${id}" tabindex="0" role="button" aria-label="${title}" transform="translate(${x} ${y})">
      <rect width="160" height="62" rx="7"/><circle cx="15" cy="16" r="3"/>
      <text x="27" y="21">${title}</text><text x="13" y="43" class="ledger-node-en">${en}</text></g>`).join('')}
  </svg>`;
}

function accountLines(state, account) {
  const ledger = state.ledger;
  if (account === 'households') return [
    ['低 MPC 住户存款', fmt(ledger.hh_low_mpc_deposits, 4)], ['高 MPC 住户存款', fmt(ledger.hh_high_mpc_deposits, 4)],
  ];
  if (account === 'firms') return [
    ['部门存款合计', fmt(state.sectors.reduce((sum, sector) => sum + sector.firm_deposits, 0), 4)],
    ['信贷负债', fmt(ledger.bank_loans_total, 4)],
  ];
  if (account === 'state') return [
    ['财政存款', fmt(ledger.gov_deposits, 4)], ['国债负债', fmt(ledger.gov_bonds_liab, 4)],
  ];
  return [
    ['准备金', fmt(ledger.bank_reserves, 4)], ['信贷资产', fmt(ledger.bank_loans_total, 4)],
    ['持有国债', fmt(ledger.bank_gov_bonds, 4)], ['存款负债', fmt(ledger.bank_deposits_liab, 4)],
    ['银行权益', fmt(ledger.bank_equity, 4)], ['累计 NPL 核销', fmt(ledger.cumulative_npl_writeoffs, 4)],
  ];
}

function departmentFlow() {
  return `<svg class="dept-svg" viewBox="0 0 732 115" role="group" aria-label="第一和第二部类的产出占比与再生产失衡">
    <path class="dept-wire" d="M256 50h205l-7 -6m7 6-7 6m22 9H271l7 6m-7-6 7-6"/>
    ${departments.map(([id, title, x, labelX, align, field]) => `<g class="dept-node" data-dept-node="${id}" role="button" tabindex="0" aria-label="${title}">
      <rect class="dept-box" x="${x}" y="18" width="232" height="78" rx="7"/>
      <text x="${labelX}" y="47" text-anchor="${align}">${title}</text>
      <text class="dept-value" x="${labelX}" y="77" text-anchor="${align}" data-dept-value="${field}"></text>
    </g>`).join('')}
    <text class="ledger-wire-label" x="366" y="91" text-anchor="middle" data-dept-imbalance></text>
  </svg>`;
}

function departmentTable(state, department) {
  const sectors = state.sectors.filter(sector => sector.department === department);
  return `<table class="data-table">
    <caption class="sr-only">所选部类部门明细</caption>
    <thead><tr><th scope="col">部门</th><th scope="col">产出</th><th scope="col">需求</th><th scope="col">库存</th></tr></thead>
    <tbody>${sectors.map(sector => `<tr><th scope="row">${esc(sector.name_zh)}</th>
      <td>${fmt(sector.output)}</td><td>${fmt(sector.demand)}</td><td>${fmt(sector.inventory)}</td></tr>`).join('')}</tbody></table>`;
}

function demographicView(report) {
  const d = report?.demographics;
  const { ecology: e, politics: p } = report ?? {};
  return `<div class="ledger-pair">
    <section class="inset surface-section"><h3>Leslie 五年龄组</h3>
    <svg class="population-svg" viewBox="0 0 350 175" role="img" aria-label="五个 Leslie 年龄组，当前接口未提供各组人数">
    <path d="M175 8v155" class="ledger-link"/>
    ${['65+', '50–64', '30–49', '15–29', '0–14'].map((age, index) => `<g transform="translate(0 ${index * 31 + 10})"><path class="svg-grid-line" d="M22 13h115m76 0h115"/><text x="175" y="18" text-anchor="middle">${age}</text></g>`).join('')}
    </svg>
    <p class="muted">接口未提供分组人数。</p>
    ${metrics([['总人口', fmt(d?.total_population)], ['有效劳动力', fmt(d?.effective_labor_force)], ['抚养比', pct(d?.dependency_ratio)]])}
    </section>
    <section class="inset surface-section"><h3>四级技能分布</h3>
    ${['基础','职业','技术','研究'].map(label => meter(label, '—', null)).join('')}
    <p class="muted">接口未提供等级份额。</p>
    ${metrics([['技能错配', pct(d?.skill_mismatch_index)], ['技能生产率倍数', fmt(d?.skill_productivity_mult)], ['月度再培训率', pct(d?.retraining_rate_monthly)]])}
    </section></div>
    <div class="ledger-pair"><section class="inset surface-section"><h3>DSK 碳循环</h3>
    ${metrics([['温度距平', Number.isFinite(e?.temperature_anomaly_c) ? `${signed(e.temperature_anomaly_c)} °C` : '—'], ['碳存量', fmt(e?.carbon_stock)], ['月排放', fmt(e?.monthly_emissions)]])}
    ${meter('化石能源剩余', pct(e?.fossil_reserve_ratio), e?.fossil_reserve_ratio)}</section>
    <section class="inset surface-section"><h3>SIR 叙事传播</h3>
    ${meter('囤积叙事', pct(p?.narrative_hoarding), p?.narrative_hoarding, 'amber')}
    ${meter('挤兑叙事', pct(p?.narrative_bank_run), p?.narrative_bank_run, 'negative')}
    ${meter('政策公信力', pct(p?.policy_credibility), p?.policy_credibility, 'positive')}
    </section></div>`;
}

export function mountCockpit(root, app) {
  let category = 0;
  let ledgerTab = 0;
  let account = 'bank';
  let department = '';
  let activeAnchor = '';
  let anchorPolicy = '';
  root.innerHTML = `
    <div class="kpi-grid" data-kpis></div>
    <section class="crisis-strip" aria-label="危机与制度锚点">
      <div><div class="strip-heading"><h2>外部冲击</h2><span class="tag" data-shock-status>—</span></div><div class="button-row" data-shocks></div></div>
      <div><div class="strip-heading"><h2>制度参考锚点</h2><span class="tag">24D</span></div><div class="button-row">${anchors.map(([id, label]) => `<button type="button" data-anchor="${id}" aria-pressed="false">${label}</button>`).join('')}</div></div>
    </section>
    <div class="cockpit-layout">
      <section class="panel policy-panel">${sectionHead('政策工具抽屉', '连续政策原语', '<span class="section-mark" aria-hidden="true">Φ</span>')}
        <div class="panel-body">
          <div class="segmented category-tabs" aria-label="政策类别">${categories.map(([name], index) => `<button type="button" data-category="${index}" aria-pressed="${index === 0}">${name}</button>`).join('')}</div>
          <div class="policy-fields" data-fields></div>
          <div class="inset reform-preview"><h3>改革成本预览</h3><div data-reform></div></div>
          <div class="sector-box"><h3>分部门参数</h3><div data-sector-fields></div></div>
        </div>
      </section>
      <section class="panel ledger-panel">${sectionHead('国家账本', '资产负债 · 人口生态 · 部分可观测决策')}
        <div class="segmented ledger-tabs" role="group" aria-label="账本分类">${ledgers.map((name, index) => `<button type="button" data-ledger-tab="${index}" aria-pressed="${index === 0}">${name}</button>`).join('')}</div>
        <div class="panel-body ledger-content">
          <div data-ledger-view="0">
            <div class="ledger-chart-title"><h3>Godley–Lavoie 资产负债网络</h3><span class="muted">选择部门查看账面金额</span></div>
            <div class="ledger-diagram">${diagram()}</div>
            <div class="inset ledger-detail" data-account></div>
            <div class="ledger-chart-title"><h3>部类再生产</h3><span class="muted">选择部类查看部门产出</span></div>
            <div class="dept-flow">${departmentFlow()}</div>
            <div class="table-scroll dept-detail" data-dept-detail hidden></div>
            <div class="ledger-gauges" data-gauges></div>
          </div>
          <div data-ledger-view="1" hidden></div>
          <div data-ledger-view="2" hidden>
            <div data-forensics class="ledger-pair"></div>
            <div class="inset surface-section signals"><h3>弱信号简报</h3><ul class="signal-list" data-signals></ul></div>
            <div class="ledger-pair">
              <form class="inset surface-section form-stack" data-audit><h3>定向稽查</h3>
                <label class="field"><span>部门</span><select name="sector"></select></label>
                <label class="field"><span>稽查强度</span><input name="intensity" type="number" required min="0" max="1" step="any" value="0.8"></label>
                <button class="primary" type="submit">派遣稽查</button>
                <ul class="signal-list" data-audits></ul>
              </form>
              <section class="inset surface-section"><h3>央行前瞻指引</h3><p class="muted">承诺月度通胀目标</p>
                <div class="button-row"><button type="button" data-guide="0">0.00%</button><button type="button" data-guide="0.002">+0.20%</button><button type="button" data-guide="0.005">+0.50%</button></div>
              </section>
            </div>
            <form class="inset surface-section form-stack" data-memo><h3>跨期战略备忘录</h3>
              <textarea name="note" aria-label="战略备忘录" placeholder="记录下一期需要复核的信号或政策承诺" rows="3" required></textarea>
              <button class="primary" type="submit">写入备忘录</button><ul class="signal-list" data-memos></ul>
            </form>
          </div>
        </div>
      </section>
    </div>`;

  const find = selector => root.querySelector(selector);
  const all = selector => [...root.querySelectorAll(selector)];
  const audit = find('[data-audit]');
  const memo = find('[data-memo]');
  const flushPolicy = bindPolicy(find('.policy-panel'), app);

  function showCategory() {
    all('[data-category]').forEach(button => button.setAttribute('aria-pressed', Number(button.dataset.category) === category));
    find('[data-fields]').innerHTML = categories[category][1].map(field =>
      policyField(app.state.policy, field, field[5] ?? '', app.sector)).join('');
    syncPolicy(root, app.state, app.sector);
  }

  function showAccount(state) {
    for (const node of all('[data-ledger-node]')) {
      node.setAttribute('aria-pressed', node.dataset.ledgerNode === account);
    }
    find('[data-account]').innerHTML = `<h3>${ledgerNodes.find(node => node[0] === account)[1]}</h3>${metrics(accountLines(state, account))}`;
  }

  function showDepartment(state) {
    const detail = find('[data-dept-detail]');
    for (const node of all('[data-dept-node]')) node.setAttribute('aria-pressed', node.dataset.deptNode === department);
    detail.hidden = !department;
    if (department) detail.innerHTML = departmentTable(state, department);
  }

  function chooseDiagramNode(node) {
    if (node.dataset.ledgerNode) {
      account = node.dataset.ledgerNode;
      showAccount(app.state);
    } else {
      department = department === node.dataset.deptNode ? '' : node.dataset.deptNode;
      showDepartment(app.state);
    }
  }

  function paintLedger(state) {
    const { latest_report: report, latest_obs: obs } = state;
    if (ledgerTab === 0) {
      const marxian = report?.marxian;
      const finance = report?.finance;
      find('#diagram-sfc').textContent = state.ledger.exact_conservation_ok ? 'NFA ≡ 0ᵢ₁₂₈' : 'SFC · ERR';
      showAccount(state);
      for (const value of all('[data-dept-value]')) value.textContent = pct(marxian?.[value.dataset.deptValue]);
      find('[data-dept-imbalance]').textContent = `再生产失衡 ${pct(marxian?.reproduction_imbalance)}`;
      showDepartment(state);
      find('[data-gauges]').innerHTML = [
        meter('TRPF · 一般利润率', pct(marxian?.general_profit_rate), marxian?.general_profit_rate, 'positive'),
        meter('OCC · 资本有机构成', fmt(marxian?.organic_composition_occ), marxian?.organic_composition_occ / 10),
        meter('Minsky · 庞氏融资', pct(finance?.minsky_ponzi_share), finance?.minsky_ponzi_share, 'negative'),
        meter('HHI · 集中度', fmt(finance?.hhi_concentration, 4), finance?.hhi_concentration),
      ].join('');
    } else if (ledgerTab === 1) {
      find('[data-ledger-view="1"]').innerHTML = demographicView(report);
    } else {
      find('[data-forensics]').innerHTML = `<section class="inset surface-section"><h3>物理遥测法证</h3>
        ${meter('Physical Forensic Gap', pct(obs?.physical_forensic_gap), obs?.physical_forensic_gap, 'amber')}
        ${metrics([['用电遥测', fmt(obs?.telemetry_electricity_index)], ['货运遥测', fmt(obs?.telemetry_freight_index)]])}</section>
        <section class="inset surface-section"><h3>黑市溢价</h3><div class="forensic-value ${obs?.black_market_premium > 0 ? 'negative' : ''}">${pct(obs?.black_market_premium, 2)}</div>
        <p class="muted">POMDP · T${obs?.tick ?? '—'}</p></section>`;
      const list = (selector, data, empty) => {
        find(selector).innerHTML = data?.length ? data.map(item => `<li>${esc(item)}</li>`).join('') : `<li class="muted">${empty}</li>`;
      };
      list('[data-signals]', obs?.weak_signal_briefs, '当前无弱信号简报。');
      list('[data-audits]', state.audit_history.slice(0, 4), '尚无稽查记录。');
      list('[data-memos]', obs?.agent_memos, '尚无备忘录。');
    }
  }

  find('[data-shocks]').innerHTML = app.state.shock_options.map(({ id, label_zh }) =>
    `<button type="button" data-shock="${esc(id)}" aria-pressed="false">${esc(label_zh)}</button>`).join('');
  find('[data-sector-fields]').innerHTML = sectorControls(app.state, app.sector);
  audit.elements.sector.innerHTML = sectorOptions(app.state, app.sector);
  showCategory();

  root.addEventListener('click', event => {
    const node = event.target.closest('[data-ledger-node], [data-dept-node]');
    if (node) chooseDiagramNode(node);
    const button = event.target.closest('button');
    if (!button) return;
    const data = button.dataset;
    if (data.category !== undefined) {
      flushPolicy();
      category = Number(data.category);
      showCategory();
    } else if (data.ledgerTab !== undefined) {
      ledgerTab = Number(data.ledgerTab);
      all('[data-ledger-tab]').forEach(item => item.setAttribute('aria-pressed', item === button));
      all('[data-ledger-view]').forEach(item => { item.hidden = Number(item.dataset.ledgerView) !== ledgerTab; });
      paintLedger(app.state);
    } else if (data.anchor) {
      flushPolicy();
      app.mutate('/api/anchor', { anchor: data.anchor }).then(state => {
        activeAnchor = data.anchor;
        anchorPolicy = JSON.stringify(state.policy);
        update(app.state, 'anchor');
      }).catch(() => {});
    } else if (data.shock) {
      app.mutate('/api/shock', { shock: data.shock, duration: data.shock === 'None' ? 0 : 10 }).catch(() => {});
    } else if (data.guide !== undefined) {
      app.mutate('/api/guidance', { monthly_inflation_target: Number(data.guide) }).catch(() => {});
    }
  });

  root.addEventListener('keydown', event => {
    if (['Enter', ' '].includes(event.key) && event.target.matches('[data-ledger-node], [data-dept-node]')) {
      event.preventDefault();
      chooseDiagramNode(event.target);
    }
  });

  root.addEventListener('input', event => {
    if (event.target.closest('[data-policy-field]') && activeAnchor) {
      activeAnchor = '';
      all('[data-anchor]').forEach(button => button.setAttribute('aria-pressed', false));
    }
  });

  audit.elements.sector.addEventListener('change', () => app.selectSector(Number(audit.elements.sector.value)));
  audit.addEventListener('submit', event => {
    event.preventDefault();
    app.mutate('/api/audit', { sector_index: Number(audit.elements.sector.value), intensity: audit.elements.intensity.valueAsNumber }).catch(() => {});
  });
  memo.addEventListener('submit', event => {
    event.preventDefault();
    const field = memo.elements.note;
    const original = field.value;
    const note = original.trim();
    if (note) app.mutate('/api/memo', { note }).then(() => { if (field.value === original) field.value = ''; }).catch(() => {});
  });

  function update(state, changed) {
    if (changed === 'theme') return;
    find('[data-kpis]').innerHTML = kpis(state);
    find('[data-shock-status]').textContent = state.shock_ticks_remaining ? `剩余 ${state.shock_ticks_remaining} 月` : '无激活冲击';
    for (const button of all('[data-shock]')) button.setAttribute('aria-pressed', button.dataset.shock === state.active_shock);
    if (activeAnchor && anchorPolicy !== JSON.stringify(state.policy)) activeAnchor = '';
    for (const button of all('[data-anchor]')) button.setAttribute('aria-pressed', button.dataset.anchor === activeAnchor);
    syncPolicy(root, state, app.sector);
    audit.elements.sector.value = app.sector;
    const { reform_fiscal_cost_share: cost, disorganization_multiplier: multiplier } = state.costs;
    find('[data-reform]').innerHTML = meter('Φ_reform · 财政成本占比', pct(cost, 2), cost / 0.18)
      + meter('Ω_disorg · 失序损耗', pct(1 - multiplier, 2), (1 - multiplier) / 0.45, 'negative');
    paintLedger(state);
  }
  return update;
}
