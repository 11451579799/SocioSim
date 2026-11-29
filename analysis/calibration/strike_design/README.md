# 罢工损失机制：证据、候选校准与诊断预注册

状态：设计说明；不是生产参数决定，也没有新增数据下载，本目录也未独立运行模拟（文中含团队 Round 9 动态结果）。引用口径为 2026-11-29 在线官方资料。Round 8 的 Legacy 20,000 tick 对照末 4,000 tick 窗口：失业率 22.987%、真实 GDP 165.122、工资份额 0.34107；其本身不是新的 Round 9 观测。保留历史峰谷失业率约 39.23%/34.84%作为参照，不与末窗均值混用。

## 源码现状与可识别量

`crates/sim-core/src/politics.rs:156-160` 先计算净 grievance excess `h=max(g−0.32−deterrence+0.10×elite_overproduction,0)`，再用 `0.28×(1−exp(−2.4h))`；其半饱和点为 `ln(2)/2.4=0.28881`。`politics.rs:163-220` 在五个地区逐区计算并按人口份额聚合。`crates/sim-core/src/engine.rs:1052-1062` 把行政劳动份额先从劳动力中扣除，再乘 `(1−strike_labor_loss)`形成生产劳动上限。`engine.rs:1032-1037`政治模块保留由现行政策、困难和 grievance 驱动的反馈。因此，改变 wedge 振幅或曲线只改变政治劳动损失通道；不应被解释为创造需求。

BLS 的年度 Major Work Stoppages 表包含涉及至少 1,000 人、持续至少一个完整班次的重大停工。BLS 将 idle days 除以 CES 就业和可工作日得到 estimated working time 的百分比；这是停工发生率、持续时间和规模合成的总暴露率，不是“发生罢工时平均损失强度”。BLS 还说明该项目不捕捉由投入短缺导致的其他企业二次闲置。[BLS 年表与注释](https://www.bls.gov/web/wkstp/annual-listing.htm)、[计算方法](https://www.bls.gov/opub/hom/wsp/calculation.htm)、[停工范围](https://www.bls.gov/wsp/home.htm)。ILO 的统计定义涵盖劳资争议造成的暂时停工，并提醒各国覆盖、工人计数和可比性差异。[ILO 定义与测量](https://webapps.ilo.org/ilostat-files/SSM/SSM7/E/GB.html)。这些资料可约束观测口径，不能直接识别模型的 grievance 系数。

Fed G.17 的利用率是工业生产指数除以可持续产能指数，覆盖制造业、采矿、公用事业；不是全经济劳动利用率，也不等同于罢工率。[Fed G.17 方法](https://www.federalreserve.gov/releases/g17/capnotes.htm)。工资份额应以同一期间、同一范围的名义劳动报酬除以名义增加值/产出。BLS 定义劳动份额为当前美元劳动报酬除以当前美元增加值；BEA 员工报酬包括工资薪金与补充报酬。[BLS 劳动份额口径](https://www.bls.gov/opub/hom/opt/calculation.htm)、[BEA 报酬定义](https://www.bea.gov/help/glossary/compensation-employees-paid)。不要把真实 GDP 与名义报酬直接相除，也不要把员工报酬与包含自雇混合收入的宽口径劳动补偿当成同一分子。

## 三种候选设计

| 设计 | 形式与目标 | 优点 | 代价/重校准 |
|---|---|---|---|
| 连续比例、缩放或封顶基准 | 保留连续 grievance 曲线，统一乘以 `a` 或设上限。可用 BLS 的 aggregate idle-time share 约束总体长期均值，但要明确模型 `strike_labor_loss` 是就业/劳动供给损失，BLS 口径仅作外部锚。 | 最少随机性，容易与旧轨迹逐 tick 比较；易做零参数退化测试。 | 无法表达“多数月份零停工、少数月份集中停工”；若把 BLS 总停工暴露率误当条件强度会错配。若默认启用，所有依赖政治/劳动力楔子的结果需重跑。 |
| 随机事件发生率 × 条件强度 | 每期以 `p(g, policy)` 抽取停工事件，事件发生时以有界持续期/参与份额产生 loss；校准 `E[incidence × duration × exposure]`，而不是把条件峰值对齐年均 BLS 比率。 | 可以匹配零值频率、尾部和年 idle days；更像停工事件生成过程。 | 新增种子与抽样噪声；单条 20k 路径不能区分机制效应和抽样波动。需要多种子与更长区间，固定随机流、预先登记 BLS 年度聚合目标，并对照确定性均值场。 |
| 部门暴露与相关冲击 | 对行业/部门设 `p_s`、强度/持续期及投入链溢出；共同 grievance 因子加部门/地区冲击，按就业或劳动小时/增加值权重合成。 | 能表达关键行业聚集、地区相关及供应链二次损失；适于解释 GDP 与劳动损失不成比例。 | BLS 重大停工样本有门槛，不能代表小型行动；行业口径需映射到模型部门，增加参数和协方差结构。要重做部门矩、相关性、加权就业与 GDP 目标校准，且没有足够数据时只能列敏感性情景。 |

建议先用确定性的低楔子映射做一个因果可读的诊断，不以此宣布默认参数；只有它显示政策相关效应稳健且观测矩可识别后，再评估随机事件或部门结构。未来若机制仅 opt-in 且默认严格为零，未启用默认轨迹理论上可保持不变；需以默认轨迹哈希验证。只要改变默认、通用政治状态或共享随机流，则旧 33 项套件、`phase_sweep`、SMM 及工资 v5-v7 结果都必须重基线/重估，旧产物归档保留以供复现，不覆盖。若只增加一个默认关闭的序列化选项并不改变旧默认逻辑，需核验序列化与轨迹哈希后，非 strike 结果可保留。

BLS annual-table anchor for the scale of the aggregate measure: reported major-stoppage idle days were 16,673,000 in 2023 and 3,364,100 in 2024. Because this numerator aggregates workers and duration for threshold-qualified stoppages and divides by estimated work time, it is an annual incidence-duration exposure, not intensity conditional on an event. Source: https://www.bls.gov/web/wkstp/annual-listing.htm.

## Preregistered low-wedge diagnostic

Use the same-vintage Legacy seed-42 20,000-tick control, default policy/ablation, and CreditDemandAnchor On at .30; compare the same final 4,000 ticks and same full-run running-peak drawdown definition. Keep politics, grievance formation, and state-policy feedback active. Preserve current net excess `h=max(grievance-.32-deterrence+.10*elite_overproduction,0)` and preregister `loss=.02*(1-exp(-ln(2)*max(h,0)/.50))`. This caps applied labor loss at 2% and sets half-saturation at h=.50, versus current .28881. Both are sensitivity choices, not estimated latent grievance coefficients. Report h distribution, nonzero-loss ticks, means/quantiles, regional aggregation, and binding-limit counts. If comparing the Legacy plan floor, keep it a separate one-factor diagnostic: existing sector capacity/derating can preempt a floor, and a plan floor does not create aggregate demand or guarantee sales.

## Static arithmetic: frozen plans, not forecasts

Round 8 Legacy last-4,000-tick means anchor these calculations: labor force 93.140, administrative jobs 1.440, actual productive employment 70.290, planned productive labor 75.031, applied strike loss 19.923%, real GDP 165.122, and wage share 0.341066. Administrative jobs are already employed and must not be added to unemployment.

**Hold measured plans fixed and release the existing strike wedge:** assume planned productive labor 75.031 and administrative jobs 1.440 are both realized. Unemployment is `1-(75.031+1.440)/93.140 = 17.897%` (16.669 million), 5.090 pp below the observed control at 22.987%. This isolates only contemporaneous labor-cap arithmetic. It freezes plans and all other state; it is not the endogenous strike-off run. In the observed control, the decomposition is 19.615 pp from applied strike loss and 3.372 pp from unused productive labor.

**0.82 capacity-plan scenario:** `0.82*369.89 = 303.310` is a gross sector-output plan quantity, not net final-product real GDP. Multiplying by labor intensity 0.2655 (`75.031/282.63`) to 0.2792 gives productive jobs 80.529-84.684; adding already-employed administrative jobs gives total employment 81.969-86.124 and unemployment 11.994-7.532% (11.170-7.016 million). This assumes the plan requires those workers and is realized; it does not imply new aggregate demand.

For a consistent fixed-productivity translation, anchor real GDP per productive job at `165.122/70.2895`. The frozen measured plan 75.031 corresponds to real GDP 176.261; capacity-plan cases correspond to GDP 189.176-198.937. Hold compensation per total employed job at `(0.341066*165.122)/(70.2895+1.4404)=0.78513`, with prices unchanged: wage shares are 0.34063 for the frozen measured plan and 0.34020-0.33990 for capacity-plan cases. If instead real GDP is held fixed at 165.122, wage-share sensitivity is 0.36361 for the measured plan and 0.38975-0.40951 for capacity-plan employment. These are conditional fixed-weight calculations, not forecasts; the dynamic strike-off actually produces end-window real GDP 38.544 and wage share 0.08218.

## Round 9 dynamic results: same vintage

All rows use isolated archive source commit `78cc1ceb0faa08d3a8ea5b7c015465dd1d606abe`, seed 42, default policy/ablation, CreditDemandAnchor On=.30, and 20,000 ticks. T1 performed 100,000 exact per-tick SFC checks across five paths, with max raw residual zero. Means below use ticks 16,001-20,000; drawdown is the maximum fall from the running GDP peak over the whole trajectory.

| Preset and path | Applied strike loss, window mean | Unemployment, window mean | Real GDP, window mean | Wage share, window mean | Max GDP drawdown (peak to trough tick) |
|---|---:|---:|---:|---:|---:|
| Legacy control | 19.923% | 22.987% | 165.122 | .34107 | 34.844% (4,390 to 10,479) |
| Legacy strike-off | 0% (raw politics metric .25823) | 57.126% | 38.544 | .08218 | 84.691% (539 to 14,188) |
| Legacy low-wedge plus utilization-plan | 1.543% | 57.126% | 38.544 | .08218 | 84.528% (543 to 14,188) |
| KeynesianSfc control | 23.436% | 23.074% | 135.767 | .52636 | 25.045% (2 to 787) |
| KeynesianSfc strike-off | 0% (raw politics metric .23816) | 38.551% | 99.150 | .88829 | 48.039% (1,545 to 14,188) |

The dynamic strike-off paths are endogenous collapses, not causal estimates of a pure strike effect: policies, political state, orders, output, and balance sheets evolve jointly. In Legacy control, the window decomposition is 19.615 pp from applied strike loss and 3.372 pp from unused productive labor. In strike-off, capacity is 91.700 while desired/actual productive labor is only 38.493, leaving 53.207 unused; the final-window sector audit records temporary derating as first constraint in 47,502/48,000 sector-months, productive capacity in 498. The dual path reduces its effective wedge to .015426 but does not lift realized output, GDP, or jobs over strike-off.

The 0.82*pre-derating-capacity plan floor raised plans in 182 sector-months over the full run (67 ticks with any pre-cap raise); after cap application it raised 27 sector-months in 27 ticks. It raised none during the final 4,000 ticks. Dual versus strike-off mean desired/actual productive labor changed by only .000003, GDP by .000002, and closing inventory value by -.0000087; final-window inventory values were 28.124460 and 28.124452. It did not lift realized output or accumulated stocks in this run. This is a measured null result for this trajectory, not proof that plan floors generally do nothing.

Evidence files: `../strike_wedge/summary.csv`, `trajectory_audit.csv`, `binding_counts.csv`, `key_ticks.csv`, `raw_archive_index.csv`, and `../planned_labor/sector_decomposition.csv`. Raw traces larger than 2 MB remain ignored under `target/strike_wedge_raw/`. The T1 README contains command recipes, source/vintage hashes and trajectory audit details. The T2 README contains the no-run preregistration, source equations, G3 criteria and constraint interpretation.
