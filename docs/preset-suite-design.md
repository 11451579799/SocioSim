# 预设套件设计草案 v0.1（多元主义制度签名）

状态：**设计草案，未实现、未提交**。等待 `analysis/phase_sweep/discriminate/` 判别实验结论后再决定是否落地。
作者：主线程（lead）；代码执行方：Codex worker。评审：待用户确认。

---

## 0. 这份文档要解决什么

问题不是"再加几个预设"，而是三件事被压在了一起：

1. 是否要一个"多元主义 / 非资本主义"的**默认**预设；
2. 若要，它应该长什么样才不失学术认可度；
3. 现有 6 个预设的标签有多少是**声称大于实现**的。

本文的立场（先给结论，后文给证据）：

- **默认不动**：`WorldPhysics::default()` 继续返回 legacy 指纹，只把显示名改成 `sfc_baseline`，并在文档写死"混合基线，不对应任何单一学派"。理由见 §4。
- **多元主义做成套件**：以 `(PhysicsPreset, PolicyPrimitives 覆盖)` 的组合表达"制度签名"，**不新增 enum 值**。理由见 §3.0。
- **学术风险不在"选哪个默认"，在标签诚实性**：§2.5 列出了两处现有机制撑不起常见叙事的地方，任何预设叙事都必须绕开或明说。

---

## 1. 现状：6 个预设的真实指纹

基线 `WorldPhysics::legacy()`（`crates/sim-core/src/physics.rs:136`，同时是 `Default`）：

| 字段 | 值 |
|---|---|
| wage_regime | PhillipsCurve |
| price_regime | ExcessDemandTatonnement |
| credit_regime | EndogenousDepositCreation |
| bank_resolution_regime | CapitalBufferCap |
| tech_regime | CapitalDeepeningTrpf |
| budget_constraint | LegacyPolicyDriven |
| phillips_slope / target_employment | 0.08 / 0.94 |
| price_adjustment_speed | 0.12 |
| labor_value_weight / brock_hommes_beta | 0.0 / 1.0 |
| inventory_lag | 0.25 |
| hard_rationing | false |
| input_substitution_elasticity | 0.0 |
| cost_markup / wage_inflation_indexation | 0.18 / 0.25 |
| external_finance_elasticity | 0.9 |
| grievance_diffusion | 0.12 |
| government_consumption_share | 0.14 |
| normal_capacity_utilization | 0.82 |
| investment_utilization_sensitivity | 0.030 |
| investment_profit_sensitivity | 0.020 |
| investment_q_sensitivity | 0.010 |
| investment_adjustment_speed | 0.18 |
| demographic_regime | Stationary |

`legacy` **不是古典经济学**：价格是超额需求 tatonnement、工资是菲利普斯曲线、货币内生、有政策驱动的软预算与最后贷款人。它是"凯恩斯-菲利普斯混合基线"。最接近"古典"的现有预设是 `Dsge`（MarketClearing + FlexibleWalrasian + HardBudget + ExogenousTfp），但它仍是 DSGE 而不是古典。

其余 5 个预设相对 legacy 的**完整差异**（未列字段 = legacy 值）：

| 预设 | 差异字段 |
|---|---|
| KeynesianSfc | wage RigidSticky；price CostPlusMarkup；tech SchumpeterianEndogenous；budget SoftBudgetWithMonetaryBackstop；input_substitution_elasticity 0.35；wage_inflation_indexation 0.45 |
| 政治经济学（`PhysicsPreset::Marxian`，wire id `marxian`） | wage MarxianReserveArmy；price LaborValueAnchored；bank InsolvencyWriteOffWithContagion；budget HardBudget；labor_value_weight 0.65；wage_inflation_indexation 0.50；grievance_diffusion 0.25；`marxian_value_price_wage_adjustment` 0（未推广实验参数） |
| Dsge | wage MarketClearing；price FlexibleWalrasian；credit ReserveConstrainedLoanableFunds；tech ExogenousTfp；budget HardBudget；price_adjustment_speed 0.45；input_substitution_elasticity 1.2；external_finance_elasticity 0.25；government_consumption_share 0.10 |
| Austrian | wage MarketClearing；price BrockHommes；credit ReserveConstrained；bank InsolvencyWriteOff；tech Schumpeterian；budget HardBudget；price_adjustment_speed 0.30；brock_hommes_beta 4.0；input_substitution_elasticity 0.8；external_finance_elasticity 1.3 |
| Ogas | wage RigidSticky；price Administered；credit StateQuotaPriority；budget SoftBudgetWithMonetaryBackstop；hard_rationing true；government_consumption_share 0.18 |

注意：`PhysicsPreset` 只有 6 个值（`physics.rs:230`），`ALL` 数组决定前端下拉与测试遍历；前端 `frontend/src/lib/physics-presets.ts` 逐字段镜像，`frontend/src/lib/types.ts` 有同名联合类型。**任何 enum 变更都是 5 处联动**。

---

## 2. 机制接线审计（claim ↔ mechanism）

### 2.1 全局事实

26 个 WorldPhysics 字段全部在 `engine.rs` 被消费（grep `physics.<field>` 计数均 ≥1），没有死字段。但**消费位置全在对应枚举分支内**，因此在别的分支下该参数是惰性的。例如在 `price_regime = CostPlusMarkup` 时改 `brock_hommes_beta` 完全无效（只在 `finance.rs` 的 BrockHommes 分支读）。

推论：**预设的"指纹"必须只写在该预设实际走到的分支里**，否则是死参数——这正是 §5 验收标准要卡的点。

### 2.2 关键接线点

| 机制 | 位置 | 事实 |
|---|---|---|
| 工资 | engine.rs:900-913 | PhillipsCurve / RigidSticky / MarketClearing / MarxianReserveArmy 四分支；MarketClearing 用 `prev_emp_rate / target_employment` 的 clamp[0.85,1.15] 作反供给 |
| 分红分配 | engine.rs:1441-1442 | `to_cap = dist*share_capital`，`to_lab = dist*share_labor`，`to_state = (dist − to_cap − to_lab).max_zero()` |
| 救助 | engine.rs:1463-1473 | HardBudget → 强制 0.0；SoftBudgetWithMonetaryBackstop → `bailout_rate.max(0.75)`；LegacyPolicyDriven → 用 policy 向量原值 |
| 配给 | engine.rs:967-971 | `hard_rationing = true` 时 rho 恒 1.0（全部门配额目标），`rationing_weight` 被忽略 |
| 工作场所民主 | engine.rs:918-923 | `1.0 + 0.14*sqrt(dem*(0.4+0.6*share_labor))` 的 TFP 乘子，受 ablation 开关 `enable_workplace_democracy_tfp` 控制（**默认 true**，engine.rs:348） |
| 税务 | engine.rs:1125-1134 | 高 MPC 家庭按 `income_tax_base` 征，低 MPC 按 `0.04*(base+progressivity)` |
| 财政支出 | engine.rs:1148-1151 | 福利 = `prev_nom_gdp_est * welfare_transfer_share`；公共投资 = 同式 × `public_investment_share`（clamp 0.05–0.50） |
| 政策利率 | engine.rs:1396/1522、finance.rs:137/230 | 只作为外生政策利率进入融资成本与资产定价，**没有从信贷需求回到利率的反馈** |
| 技术 | engine.rs:1550-1580 | 三分支；`CapitalDeepeningTrpf` 额外走 engine.rs:1580 的 TRPF 逻辑 |

### 2.3 四条硬约束（写预设前必须知道）

1. **`share_capital + share_labor ≤ 1.0`**。余数自动归 state；若两者之和 > 1，两条 `mul_rate` 的分红之和会超过可分配额，state 份额被 `.max_zero()` 吞掉，差额会从企业存款里凭空多划走 → 直接破坏 SFC 残差。**分红份额之和必须 ≤1，建议恰好 =1**。
2. **soft budget 下 `bailout_rate` 是无效参数**（被 `.max(0.75)` 覆盖）。想让"选择性救助"有意义，必须用 `LegacyPolicyDriven`。
3. **`hard_rationing = true` 时 `rationing_weight` 完全无效**（rho 恒 1.0）。
4. **`hard_rationing` 与 market clearing 互斥**（`validate_physics`，physics.rs:214）——任何"市场出清 + 配给"的组合会在 API 层被拒。

### 2.4 三个结构性缺口

这三条决定了"古典 / 货币主义"现在**无法诚实标定**：

1. **没有利率出清轴**。`policy_interest_rate` 是外生政策利率；`ReserveConstrainedLoanableFunds` 按 policy.rs:6-14 的注释只是"新增贷款还需要银行自有资产支撑的储备余量"，是银行资产负债表约束，**不是可贷资金市场出清**。古典的 Say's law、货币主义的利率传导、奥地利的时间偏好，都缺同一个闭合。
2. **货币是内生的**。默认 `EndogenousDepositCreation`，没有基础货币/货币乘数/货币数量规则。货币主义需要一个**名义锚轴**（货币数量规则 / 通胀目标 / 商品本位）。
3. **没有商品本位**。MELT 是劳动单位记账（labor unit of account），不是可兑换的商品锚，金本位的物价-铸币流动机制无法表达。

### 2.5 两处"标签撑不起叙事"的地方（学术风险最高）

1. **`workplace_democracy` 不进投资函数**。它只进：MarxianReserveArmy 的工资谈判（engine.rs:906-912）、TFP 努力乘子（918-923）、政治张力（politics.rs:152）、人口（demographics.rs:113）。投资方程（engine.rs:1520 附近）只读 `policy_interest_rate`，**不读任何治理变量**。
   → 任何"工人参与/控制投资决策"的预设叙事都是**虚假声明**。可以说"民主治理提高努力与工资份额"，不能说"资本配置由劳动者决定"。
2. **没有劳动供给弹性参数**。MarketClearing 工资只是 `prev_emp_rate/target_employment` 的反供给 clamp。供给学派的"减税→劳动供给↑"只能靠 `income_tax_base/progressivity` 的收入分配渠道近似，**不能声称供给侧弹性**。
   → 若要诚实支持供给学派，需要新增一个连续参数（劳动供给弹性），这是唯一不必改 enum 就能补的缺口。

---

## 3. 套件提案

### 3.0 为什么不新增 enum 值

`PhysicsPreset` 加值要同步：physics.rs 的 enum + ALL + physics()、`frontend/src/lib/types.ts` 联合类型、`frontend/src/lib/physics-presets.ts` 逐字段镜像、`web/API_CONTRACT.md`、以及遍历 ALL 的测试与前端下拉。改 5 处只为加标签，不划算。

更稳的表达：**套件条目 = `{id, physics: PhysicsPreset, policy: PolicyPrimitives 覆盖, claims, literature}`**。物理闭合只从现有 6 个里选（或后来新增的），制度差异全落在 policy 向量——这本来也是引擎的真实结构（闭合与政策向量正交，physics.rs:56 注释明确写了）。

### 3.1 五个条目

#### A. `sfc_baseline`（默认；数值 = legacy，零改动）
- 闭合：legacy 全字段不动。
- policy：`PolicyPrimitives::default()` 全不动。
- 文献锚：Godley & Lavoie (2007) SFC 账本体系；Lavoie (2014)。
- 声称：完整 SFC 账本闭合、需求决定产出、内生货币、菲利普斯工资。
- **不能声称**：成本加成价格（实际是 excess-demand tatonnement）、古典出清、任何学派代表。
- 迁移成本：零。214,000 tick 审计基线与 refined2 全部保持有效。

#### B. `social_democratic`（社会民主协调型）
- physics：wage RigidSticky；price CostPlusMarkup；tech SchumpeterianEndogenous；budget **LegacyPolicyDriven**（为了保住"选择性救助"的语义，避开 0.75 强制）；cost_markup 0.20；wage_inflation_indexation 0.50；government_consumption_share 0.20；grievance_diffusion 0.15。
- policy：share_capital 0.55 / share_labor 0.35 / share_state 0.10（和 =1.0）；welfare_transfer_share 0.12；income_tax_base 0.25；income_tax_progressivity 0.20；public_investment_share 0.20；workplace_democracy 0.40；lolr_facility_cap 0.35；bailout_rate 0.15；car_minimum 0.10。
- 声称：强劳动谈判（高 indexation + 高 share_labor）、再分配（税+福利）、公共投资、最后贷款人。
- 不能声称：劳动供给弹性、投资民主化。
- 预期可观测差异：工资份额↑、失业率↓、债务/GDP↑。

#### C. `state_led_developmental`（发展型国家 / Ogas 强化）
- physics：wage RigidSticky；price Administered；credit StateQuotaPriority；budget SoftBudgetWithMonetaryBackstop；tech SchumpeterianEndogenous；hard_rationing true；government_consumption_share 0.22；input_substitution_elasticity 0.20；inventory_lag 0.30。
- policy：policy_credit_quota 0.35；admin_price_weight 0.35；public_investment_share 0.30；centralization_degree 0.70；policy_interest_rate 0.020；share_capital 0.45 / share_labor 0.25 / share_state 0.30；workplace_democracy 0.15；income_tax_base 0.20。
- 声称：信贷配额 + 管制价格 + 全额配额目标 + 货币化软预算（强制 bailout ≥0.75 是**有意为之**，符合"国家兜底"叙事）。
- 不能声称：市场出清（validate 会拒）、价格由边际成本决定。
- 注意：`hard_rationing=true` 使 `rationing_weight` 无效，不要在同一预设里同时声明"部门差异化配给"。

#### D. `worker_cooperative`（工人合作型）
- physics：wage RigidSticky；price CostPlusMarkup；credit EndogenousDepositCreation；bank CapitalBufferCap；tech CapitalDeepeningTrpf；budget HardBudget；hard_rationing false；cost_markup 0.12；wage_inflation_indexation 0.45；grievance_diffusion 0.20。
- policy：share_capital 0.30 / share_labor 0.50 / share_state 0.20；workplace_democracy 0.85；income_tax_base 0.18；corp_tax_rate 0.15；bailout_rate 0.0；car_minimum 0.10。
- 声称：民主治理的努力乘子（engine.rs:918-923）、高劳动分红份额、硬预算约束、低加成。
- **不能声称：投资由劳动者决定**（见 §2.5-1）。这是本套件里最容易写出虚假声明的一条，文档必须显式写出这句。
- 风险：`share_state=0.20` 在经济叙事上别扭（余数进政府账户），需要在"合作基金/社会基金"与"政府"之间择一说法，不要两头都占。

#### E. `market_liberal`（市场自由 / 无最后贷款人）
- physics：wage MarketClearing；price FlexibleWalrasian；credit ReserveConstrainedLoanableFunds；bank InsolvencyWriteOffWithContagion；tech ExogenousTfp；budget HardBudget；price_adjustment_speed 0.45；external_finance_elasticity 0.30；government_consumption_share 0.08；inventory_lag 0.15。
- policy：lolr_facility_cap 0.0；bailout_rate 0.0；car_minimum 0.12；welfare_transfer_share 0.02；share_capital 0.75 / share_labor 0.15 / share_state 0.10；workplace_democracy 0.05；income_tax_base 0.12；policy_credit_quota 0.0。
- 声称：市场出清、硬预算、无救助、破产传染。
- 不能声称：古典（无利率出清轴、无商品本位，见 §2.4）。

### 3.2 共同约束

- 五条全部保持 `investment_utilization_sensitivity = 0.030`（远离 0.075–0.078 的待判定悬崖）。**判别实验出结论前不要在任何预设里碰这条轴。**
- 五条全部满足 `share_capital + share_labor + share_state = 1.0`（§2.3-1）。
- 五条全部走 `validate_physics`（含 hard_rationing × market clearing 互斥）。
- 五条都不新增 enum 值，因此不触发前端镜像改动。

---

## 4. 默认策略

**2026-11-28 决断变更：默认闭合已从 Off 翻为 On（`g = 0.30`）。** 本节保留原“不动默认”的论证作为历史记录，并写明为何放弃它、以及翻转后哪些不变量仍然成立。

### 4.1 原始立场（历史，已放弃）

**默认保持 legacy 数值，只改显示名。**

理由：
1. 214,000 tick 的审计基线、refined/refined2 全部网格都以 legacy 为起点；改默认 = 全部失效重跑。
2. 默认值的学术功能是"最可复现的参照点"，不是"最像现实"。设成融合/非资本主义预设，等于把规范立场预置进仪器，是"失去学术认可度"最快的路径。
3. `WorldPhysics::default()` 在代码里被广泛使用（含 chaos、web 默认请求），改它等于改所有隐性基线。

若用户坚持要"融合预设作为默认"，退路是：`default` 仍返回 legacy，但**新会话/新世界的初始请求**带 `physics = state_led_developmental`。这样默认值（API 语义）不变，观感可变——两者可分离。

### 4.2 为什么改：原立场的前提被 G3 证伪

上述论证假设“legacy 数值本身是健康参照点”，只要不复权就不损失学术性。20,000 tick × 3 seed 的 33 配置审计（`analysis/preset_impl/v3/suite_20k_v3.csv` 的前身 `suite_20k.csv`）证伪了这个前提：

- **30/33 格末 1,000 tick 私人债务为 0**；`legacy` 与 `marxian` 工资份额归零、末失业率 88%。
- 即长期吸引子是“无债务、低活动、工资份额归零”的死态：数学上有界，经济学上死掉。
- G3（长程健康）原始通过率 0/33；只把 state_led 的失业率 −7.2~−7.8pp 记为制度位移后才 3/33。

这不是“中立仪器”，而是**仪器缺陷**：一个把信贷需求恒等于投资融资缺口、且还本不受约束的模型，必然把债务清到零。保持默认 Off 等于把已知缺陷固定为参照点。因此翻转默认，并把“可复原性”作为翻转的前提条件（Off 路径逐字节不变，见 4.3）。

### 4.3 翻转后的不变量与代价

1. **Off 路径逐字节未变**：显式 Off 的 2,000 tick CSV sha256 = `024c7cc1dc52f8cb90844b7e534c35904aecf1bceca418c57415efd79848a734`，`trajectory_fnv1a64 = 3e709264a4a3eaca`，与翻默认前的参考文件完全相同（`SOCIO_ANCHOR_OFF=1` 可复验，见 `crates/sim-core/examples/preset_impl_baseline.rs`）。
2. **旧结果的哈希不可与新基线互比**：`analysis/phase_sweep/refined.csv`、`refined2.csv`、`discriminate2/`、§10 的 20k 表全部以 Off 起跑，须标注 `provenance = credit_anchor_default_off`；新基线产物一律标 `credit_anchor_default_on_v3`。
3. **新基线的可复现锚**：`analysis/preset_impl/v3/suite_20k_v3.csv`（33 行 = 11 配置 × 3 seed，逐 tick exact SFC 残差 0，共 660,000 tick），由 `crates/sim-core/examples/preset_suite_longrun.rs` 生成；`analysis/phase_sweep/v3/` 存四个 alpha 的 20k 与 0.0770 的 60k。
4. **前端镜像同步**：`frontend/src/lib/physics-presets.ts` 的 legacy 条目 `credit_demand_anchor` 已改 `'on'`；`web/API_CONTRACT.md` 与 `frontend/src/lib/types.ts` 已含五个诊断字段。要 Off 的调用方必须在请求里显式写 `physics.credit_demand_anchor = 'off'`（serde 缺省现在解析为 On）。V5 后，Legacy 还显式启用两项劳动机制；历史 G1 通过在新 Legacy 初始值上把两项系数强制置零复现旧基线，见 `analysis/preset_impl/wage_task2/v5_baselines/`。
5. **测试口径**：`boom_bust` 与 `high_gain_investment` 两个守护“纯投资-估值循环”的测试已显式 pin Off，因为 On 下债务锚会削弱谷底的 EFP 特征（trough EFP 0.013 < peak 0.019，杠杆 0.212）——这是机制效应，不是回归。

### 4.4 仍未解决的

- 在本节所述 v3 信贷锚默认阶段，G3 为 15/33；债务不再归零，但 `legacy` 工资份额仍为 0、state_led 的债务/GDP 涨到 23.2（见 §11.5.2 与 §11.5.3）。V5 后只有 Legacy 与 `sfc_baseline` 采用通过严格行标准的劳动参数；完整 33 行审计为 21/33，通过目标六行，27 个其他轨迹保持 v4 哈希不变，见 §11.5.4。信贷锚只处理债务归零，不是长程健康的完整解。
- 默认翻转属 semver 级语义变更：任何引用旧 `trajectory_fnv1a64` 的外部脚本都需重取基线。

---

## 5. 落地顺序与验收

1. 判别实验已结（§10）：参数面干净，结论是**有限时间暂态**，可谈预设。
2. 0.075–0.078 **不**作为不稳定区间；只记录为“2,000 tick 视界下易发生长深谷”的区域。任何预设都不得用 2,000 tick 末值充当稳健性证据。
3. 套件实现为数据结构（不改 enum），每条约 1 个 JSON 文件 + 一个 resolver 函数 + 测试。
4. 每个预设跑 **20,000 tick × 3 seed**，逐 tick SFC 断言；cargo test 全绿。长程验收三条（均可机检，取代原“2,000 tick 内 GDP 未崩”）：
   - **有界性 / 非吸收态**：GDP、资本存量、就业不得落到退化边界（典型失败态是交接记录里那个已退化的 fork 世界：wage_share≈1e-4、employment≈0.26、debt=0）；
   - **回归性**：末 20% 与首 20% 的均值带一致（GDP 均值偏差 ≤10%、失业率偏差 ≤5pp），即轨迹不是单向漂移；
   - **恢复时间可陈述**：若出现深谷，必须记录谷深、谷长、恢复 tick；恢复超过 120 tick（10 年）或永不恢复时，标为“长萧条 regime，不用于交互式预设”，但**不**算数值缺陷。
   深谷本身不是失败：默认 0.030 的最大回撤已有 24%，Minsky 型模型本就该产生衰退。
5. **死参数验收**：每个预设必须列出"相对 baseline 必须显著偏离的 3 个指标"（工资份额/失业率/债务比/产能利用率/救助流量等），实测不偏离即视为该预设无效，不许上线。
6. 每个预设附"声明清单"（claimed）与"未实现声明"（not claimed），未实现项从叙事里删掉——这是 §2.5 的直接对策。

---

## 6. 开放问题（需要用户决断）

1. 默认值到底动不动？（本文建议不动；"观感默认"可用初始请求实现）
2. 是否要补两条闭合轴（利率出清、名义锚）？补它们才能诚实支持古典/货币主义，但这是**新机制**，不是新预设，工作量与风险都远大于套件本身。
3. 是否补一个"劳动供给弹性"连续参数？（唯一不改 enum 就能救供给学派的缺口）
4. `worker_cooperative` 的 `share_state` 叙事：合作基金还是政府？
5. 套件放哪：`web/API_CONTRACT.md` 附录，还是新建 `docs/`？

> **用户 2026-11-28 决断**：① 默认不动；② 补利率出清轴与名义锚轴；③ 补劳动供给弹性。三件事均参考高认可度文献，且**先设计、后实现**，实现等判别实验结论。

---

## 7. 三条新增机制的设计（待实现，未落代码）

三条都是"补闭合"，不是"加预设"。共同要求：默认关闭/中性，关闭时逐 tick 数值与 legacy 完全一致（否则 214,000 tick 基线与 refined2 全部失效）。

### 7.1 利率出清轴（Interest Rate Closure）

**问题**：`policy_interest_rate` 是外生政策利率（engine.rs:1396、1522；finance.rs:137、230），没有"信贷需求 → 利率"的反馈；`ReserveConstrainedLoanableFunds` 只是银行储备约束（policy.rs:6-14），不是可贷资金出清。结果是模型无法表达挤出、自然利率缺口、货币政策的利率传导。

**设计**：新增枚举 `InterestRateClosure`（默认 `PolicyExogenous` = 现行为）：

| 分支 | 方程 | 文献锚 |
|---|---|---|
| PolicyExogenous（默认） | r_L = r_policy + spread | 现状 |
| LoanableFundsClearing | r_L = r_policy + spread_base + κ·(L_d − L_s)/L_s，clamp 到 [0, r_max] | Bernanke & Blinder (1988) CC-LM；Wicksell (1898) 自然利率 vs 市场利率 |
| NaturalRateGap | r_n = 预期实际资本回报（利润率近似）；Δr = λ·(r_n − r) | Wicksell (1898)；Woodford (2003) 新魏克塞尔框架 |

- 新参数：`interest_clearing_sensitivity` κ（默认 0，即关闭）、`natural_rate_adjustment` λ（默认 0）。
- **SFC 安全性**：只改信贷的**价格**，不改数量；利率已存在于利息支付与融资成本路径，因此不新增账目。逐 tick 断言仍然必须为 0。
- **能声称**：信贷供求对利率的反馈、挤出、货币政策利率传导。
- **不能声称**：Say's law（收入自动转化为支出仍不存在）、完全的可贷资金市场（银行仍是内生货币创造者，只是价格受需求影响）。

### 7.2 名义锚轴（Nominal Anchor）

**问题**：默认 `EndogenousDepositCreation`，无基础货币、无货币乘数；MELT 是劳动单位记账，不是可兑换商品锚。货币主义的"货币数量规则"与古典的"物价-铸币流动机制"都无处落脚。

**设计**：新增枚举 `NominalAnchor`（默认 `EndogenousCredit` = 现行为）：

| 分支 | 机制 | 文献锚 | 诚实边界 |
|---|---|---|---|
| EndogenousCredit（默认） | 现状，无锚 | — | — |
| InflationTarget | 政策利率对通胀缺口与产出缺口反应：r = r* + π + 0.5(π−π*) + 0.5·gap，clamp ≥0 | Taylor (1993)；Svensson (1997) | 这是**利率规则型**名义锚，不是货币数量论 |
| MonetaryAggregateRule | 新增存款/信贷的**数量上限**按 McCallum 规则给出：Δb = Δx* − Δv + 0.5(x*−x)；触顶时未获融资的投资需求落空 | McCallum (1988) | 是"数量上限近似"，**不是**完整货币乘数模型，必须写进声明 |
| PriceLevelTarget | 价格水平（非通胀率）偏离目标带时反向调节政策利率/基础货币 | Svensson (1999) | **不实现金本位**；任何"商品本位/金本位"叙事在纯信用模型里都是过度声称 |

- 新参数：`inflation_target`、`output_gap_weight`、`money_growth_target`、`price_level_band`，全部默认中性。
- **SFC 安全性**：MonetaryAggregateRule 是**放贷前**的数量约束，不产生孤儿账目；未获融资的投资需求必须走已有的"投资不足"路径，不能凭空记一笔负债。
- **不能声称**：金本位的可兑换性、货币乘数的完整链条。

### 7.3 劳动供给弹性（Labor Supply Elasticity）

**问题**：MarketClearing 工资只是 `prev_emp_rate / target_employment` 的 clamp[0.85,1.15] 反供给（engine.rs:900-905），劳动力规模外生；供给学派"减税→参与率↑"没有通道。

**设计**：新增连续参数 `labor_supply_elasticity` ε（默认 0.0 = 现行为），以及参考工资 `w_ref`（初始化时的税后实际工资，随趋势缓慢更新）：

```
N^s_t = N_pop,t · participation_base · (w_after_tax,t / w_ref)^ε
participation 截断到 [0.20, 0.95]
```

- 进入点：劳动配给的分母（engine.rs:970 一带的 `labor_cap`）、失业率定义、工资菲利普斯里的就业率。
- **SFC 安全性**：纯实际侧数量，不碰 Money；所有影响经既有工资→价格→名义 GDP 路径传导。但会改变失业率分母，**必须重跑 SFC 断言与 40 项测试**。
- 校准（文献区间）：Keane (2011) 综述——主力男性未补偿弹性约 0.1，女性更高，总体 Frisch 约 0.3；Chetty (2012) 指出优化摩擦使**观测**弹性系统性偏低，因此实现时应同时报告"结构性弹性"与"有效弹性"两个口径。建议预设取值 ε=0.25，敏感性扫描 0.10/0.25/0.40。
- **能声称**：税后工资→参与率→就业的供给侧通道，且弹性有文献区间支撑。
- **不能声称**：精确的 Frisch 弹性识别（我们只有校准，没有估计）。

### 7.4 与套件的关系

- 三条全部默认中性 ⇒ 现有 6 预设指纹不变，`validate_physics` 兼容旧存档（沿用 physics.rs:315 的 `serde(default)` + 删字段还原测试的写法）。
- 新增的"古典"与"货币主义"标签只有在 7.1 + 7.2 都落地后才允许写；供给学派标签需要 7.3。
- 套件条目从 `{physics, policy}` 扩成 `{physics, policy, interest_closure?, nominal_anchor?, labor_supply_elasticity?}`——但**默认全部为空**，不改变既有条目。

---

## 8. 关于"0.075→0.078 悬崖"的方法论修正（重要）

我先前口头提过"把月度步长减半看阈值是否移动"。**这条对当前引擎不成立**：引擎是**离散月度映射**（`engine.step()` 一次 = 一个月），不存在可调的 dt，"月"就是模型本身的时间单位。减半步长等于换一个模型，不是数值检验。

对离散映射，判定"结构性 vs 数值"的正当手段只有三条（已写进派发给 Codex 的判别实验）：

1. **全路径截断审计**：把 step() 调用链里所有 clamp/max/min/saturating 的触达计数打出来（已排除投资限幅与劳动力配给）。
2. **参数连续化 + 标度关系**：细化网格看崩塌起始时刻是否随参数连续前移（`t_c ∝ log(1/(p*−p))` 型），而非阶跃。
3. **有限时间 Lyapunov 指数**：λ 过零落在阈值附近 ⇒ 吸引子失稳（结构性）；λ 无过零 ⇒ 支持数值解释。

文献上这条阈值有明确对应物：Kaleckian 增长模型里"正常产能利用率"是否稳定，正是 Harrodian instability 争论的核心——Hein, Lavoie & van Treeck (2011) *Some instability puzzles in Kaleckian models of growth and distribution: a critical survey*（Metroeconomica）；Skott (2012) 对 Kaleckian 投资函数的批评；Nikiforos (2016) 对 utilization controversy 的综述。若判别实验判为结构性，则 0.075–0.078 应表述为**该投资函数族的不稳定边界**，并引这三篇作为理论预期，而不是当作新发现。**（真判别已做：结论是“有限时间暂态”而非边界，见 §10。）**

数值方法参考：Kuznetsov (1998) *Elements of Applied Bifurcation Theory*（连续化/延拓）。注意其方法针对连续系统，对离散映射只能取其"参数延拓 + 指数判据"部分。

---

## 10. 判别实验结果与对预设标定的约束（2026-11-28 核实）

**结论：支持“有限时间暂态”，不支持参数分岔。** 证据在 `analysis/phase_sweep/discriminate2/`（seed=42，speed=0.18，20,000 tick，逐 tick i128 SFC 残差全 0）。

| util_sens | 首次跌破初值一半 | t=20,000 GDP | 最大回撤 |
|---|---:|---:|---:|
| 0.0700 | 无 | 135.885 | 44.3% |
| 0.0750 | 无 | 135.864 | 49.6% |
| 0.0765 | 无 | 135.857 | 52.6% |
| 0.0770 | 1047 | 135.855 | 91.2% |

关键事实：`0.0770` 第 1047 tick 跌破 77.65（初值 155.30 的一半），深谷持续到约第 4,600 tick（第 4,680 tick GDP=71.17），随后在第 4,700–4,790 tick 内从 81.9 回升到 134.7，最终与其余三格收敛到同一水平（相差 <0.03）。**同一组参数在 2,000 tick 时“已崩”，在 20,000 tick 时与“稳”格无差别。**

多种子：`0.0765` 与 `0.0770` 各 8 个 seed（42/1/2/3/5/8/13/21），2,000 tick 内仍严格 8/8 对 8/8，越线时刻 1007–1144。即深谷本身对种子稳健，但“是否越线”取决于观测视界。

### 由该结果直接推出的四条约束

1. **0.0765–0.0770 不得表述为不稳定边界**，它只是“2,000 tick 内是否发生深谷”的等值线；README 中“阈值/悬崖”措辞需按此更正。
2. **任何 ≤2,000 tick 的“崩塌”结论一律作废**，包括按 2,000 tick 末值做的相图分区。稳健性判据须 ≥20,000 tick，并同时记录最大回撤、是否越线、恢复所需 tick。**判据不是“不许深谷”，而是有界 + 可回归 + 恢复时间可陈述**（见 §5 第 4 条）。
3. **§8 第 3 条判据当前不可执行**：全状态 Benettin 需要引擎可克隆或可序列化，但 `SimulationEngine` 持有 `ChaCha8Rng` 与 `SpatialEconomyGraph`（仅 Clone、未 Serialize），`Money(i128)` 也无保持精确 SFC 的浮点重标定映射。要做真 Lyapunov 得先加“可复现状态 + 重整化”接口，属机制改动，不在本轮。
4. **默认值 `investment_utilization_sensitivity = 0.030` 只在 2,000 tick 内验证过**。它在边界下有 2.5 倍余量，按本实验推断不会触发深谷，但这是推断而非实测；套件验收前须补 0.030 的 20,000 tick 长跑。

**对套件的直接影响**：§3 五条套件都以 0.030 为基线，不受该阈值影响；但 §5 验收标准须升级为 20,000 tick 视界下的有界性 / 回归性 / 恢复时间三条，而不是“不许出现深谷”。

### 10.1 v3 复核：默认翻转后上述结论只对 Off 成立（2026-11-28）

§4 把 `CreditDemandAnchor` 默认翻为 On（g=0.30）后，同一组四格重跑（`analysis/phase_sweep/v3/`，provenance `credit_anchor_default_on_v3`，seed=42，speed=0.18，逐 tick SFC=0）：

| util_sens | t=20,000 GDP（On） | 后续 |
|---|---:|---|
| 0.0700 | 135.972 | — |
| 0.0750 | 135.941 | — |
| 0.0765 | 135.930 | 60,000 tick 末值 135.940（仍稳定） |
| 0.0770 | 28.951 | **60,000 tick 末值 28.898，失业 85.58%，最大回撤 92.48%** |

关键差异：`0.0770` 在 20k 时已经是“崩且不回”的形态，60k 末值比 20k 还低（28.898 vs 28.951），首次跌破半值在第 681 tick。**在 On 默认下，0.0770 不是有限时间暂态，而是持续/近吸收态的深度萧条**；Off 下“四点收敛、深谷后回升”的结论仅对 Off 成立，不能外推到当前默认。

因此 §10 的四条约束仍有效，但第 1、2 条须补一句“分默认值陈述”：

1. （更正）0.0765–0.0770 即使在 On 下也只是“深谷边界”的候选；On 下 0.0770 的证据是 60k 持续不回归，这**更接近真实分岔**，但只有单 seed，尚不足以宣称不稳定边界。
2. （新增）凡引用 20k 表的分区结论，必须同时声明 `credit_demand_anchor` 的取值；On 与 Off 的轨迹哈希不可互比（见 §4.3 第 2 条）。
3. **下一步**：0.0770 在 On 下补 3–5 个 seed × 60k，确认“持续萧条”是参数效应而非 seed 巧合；在此之前，文档只写“单 seed 的 60k 观测”。

债务锚并未消除崩溃机制，而是让崩溃后的债务继续存在（L ≈ g·K^nom，K 崩则 L* 崩，但还本被展期约束卡住）。这解释了为什么 On 下 0.0770 不再回升：Off 时债务清到 0 反而给了一个“重置”出口。

---

## 11. 信贷需求锚（CreditDemandAnchor）——修长程死态（2026-11-28 设计，未落代码）

> 命名警告：本节的"锚"是**信贷需求侧的存量锚**，与 §7.2 的 `NominalAnchor`（货币政策名义锚：通胀目标 / 货币总量规则 / 价格水平目标）**不是同一物**。代码里禁止共用 `anchor` 前缀。

### 11.1 现象与机制

33 格 20,000 tick 长跑（`analysis/preset_impl/suite_20k.csv`）中，30/33 格在末 1,000 tick 把私人债务清到 0，随后工资份额归零、末失业率 88%。机制是模型设定的直接结果，不是均衡：

```
B^inv_t = Σ_s max(0, wage_bill_{s,t} − firm_deposits_{s,t})
B_t = max(B^inv_t, ΔL^d_t)
R^sched_t = Σ_s max(0, 0.15 · (firm_deposits_{s,t} − 0.20 · K^real_{s,t}))
R_t = min(R^sched_t, max(0, L_{t−1} − L*_t))
L_t = L_{t−1} + B_t − R_t
```

`B^inv_t` 是既有生产/工资垫款路径的总工资缺口；`R^sched_t` 是现有企业正现金盈余扣除目标现金后按 15% 偿还本金的规则。它不是新增的到期日或期限假设。

投资率随利润率下降、资本存量收缩 ⇒ `B_t → 0`，而 `R_t` 仍在 ⇒ `L_t → 0`。债务归零后，利息收入消失、Minsky 分类失去意义、明斯基衰退的传导链断开。

### 11.2 三条公式

**（1）目标债务存量**

```
K^nom_t = K^real_{t−1} · P_{t−1}
L*_t = ν_K · K^nom_t + ν_Y · 12 · Y_nom_{t−1}
ν_Y = 0.75 − 0.05 · mean_{τ=1..200}((K^real_τ · P_τ) / (12 · Y_nom_τ))
```

- `K^nom_t`：用引擎 CPI `P_{t−1}` 将上期实际重置资本存量计成名义值；校准样本 `τ` 在每个 tick 完成后同一时点配对 `K^real_τ`、`P_τ` 与报告月名义 GDP `Y_nom_τ`，这些观测在下一 tick 作为滞后输入；
- `ν_K = 0.05`：固定债务/名义重置资本系数；
- `ν_Y`：债务/年名义 GDP 目标（名义锚；名义产出塌陷时目标随之下调，避免机械违约）；
- 校准约束：基线世界前 200 个完成 tick 的逐 tick 配对均值使 `mean(L*/(12·Y_nom)) = 0.75`；上式由此反解 `ν_Y`。原起点建议 `ν_Y = 0.40` 仅作为校准结果对照，不是指定默认值。若反解不满足实施任务给定的保护区间，则停止实现，不调 `0.75` 或 `ν_K`。

**（2）部分调整速度**（Flannery–Rangan 2006 的年调整速度，月度映射用 1/12 次幂）

```
α_m = 1 − (1 − α_yr)^(1/12),  α_yr = 0.30  →  α_m ≈ 0.0289
ΔL^d_t = α_m · (L*_t − L_{t−1})
```

**（3）需求下界 + 还本上限**

```
B_t = max( B^inv_t , ΔL^d_t )                       # 只加下界，不加需求上限
R_t = min( R^sched_t , max(0, L_{t−1} − L*_t) )     # 只有超出目标的部分允许净偿还
```

等价表述：**当 `L ≤ L*` 时，到期本金全额展期（rollover）**。这不是逼企业加杠杆，而是禁止债务存量被无约束清到零。

### 11.3 SFC 安全性

- 超出既有工资缺口的额外借款留在**企业存款**（`ΔD_f = max(0, B_t − B^inv_t)`），资产与负债同增，净值不变；
- 未融资投资仍走既有"投资不足"路径，不新增三角债；
- 有效利率不变（§7 的 `eff_policy` 克隆法），利息 = 有效利率 × 贷款余额，两侧同时记账；
- 每 tick 仍断言 `net_financial_assets_raw() == 0_i128`，锚不得成为残差来源。

### 11.4 与 `MonetaryAggregateRule` 的优先级（必须写死）

cap 是**供给侧**约束，anchor 是**需求侧**约束。两者同时启用时：

```
B_t = min( cap_t , max( B^inv_t , ΔL^d_t ) )
rationed_demand_t = max( B^inv_t , ΔL^d_t ) − B_t   # 必须在报告里显式暴露
```

若不定这条，紧货币规则会静默架空锚，长程死态照样出现，而且没人能在 CSV 里看见。

### 11.5 校准与验收

**本轮校准检查点（2026-11-28）**：按新定义使用 `keynesian_sfc`、seed 42、默认 policy/ablation，两个 anchor 轴保持 Off；fresh engine 的前 200 个完成 tick 每 tick 均断言 exact SFC=0。逐期同点数据见 [`analysis/credit_demand_anchor/calibration.csv`](../analysis/credit_demand_anchor/calibration.csv)，探针与复现命令见该目录 `README.md`。计算得到 `mean_τ(K^real_τ·P_τ/(12·Y_nom_τ)) = 0.35048547801253216`，`ν_Y = 0.75 − 0.05·mean = 0.73247572609937339`，`|ν_Y−0.40| = 0.33247572609937337`；虽然 `0 < ν_Y < 1`，但差值超过 0.15，**校准保护门失败**。因此本轮停止，不实现生产机制，也不运行 G1/G7/On 前后验收。CSV SHA-256：`7eb5bbc24e18118c533a637c253eb88a725f940ecc0e9c9817f63897b5237a56`。

### 11.5.1 生效设计第二版（2026-11-28）

第一版的公式、校准失败结论和数据保留为历史记录；从本小节起第二版取代其作为当前目标定义。第一版的 `0.75` 目标相对于观测资本率 `0.3505` 相当于约 `0.75/0.3505 = 2.14` 倍名义资本；tick 1 观测融资结构 `186.37/630.27 = 0.2957`，因此问题是**口径不符合基线融资结构**，不是通过调参来满足前版目标。

第二版存量目标为 `L*_t = g · K^nom_t`，其中 `K^nom_t = K^real_{t−1} · P_{t−1}`，`K^real` 是上个完成 tick 的 12 部门 `firm_capital_stock` 之和，`P` 是同一时点的引擎 CPI；货币金额与目标债务用既有 `Money(i128)` 账本单位对齐。有效开关 `CreditDemandAnchor` 已于 2026-11-28 翻为默认 `On`（`g = 0.30`，合法区间 `[0.20, 0.45]`，规定对照值 `0.20 / 0.30 / 0.45`）；六个既有 physics preset 的 `physics()` 全部继承该默认，故也变为 On。旧存档/缺省 JSON 通过 `serde(default)` 解析为 On；要复现 Off 路径须显式写 `credit_demand_anchor = "off"`（`SOCIO_ANCHOR_OFF=1` 可在基线生成器里做同样的事）。翻默认的动机、代价与不变量见 §4.2–§4.4。下文的 v1/v2 校准均在 Off 下完成，公式与校准结论不受影响。

更新速度仍按年度 30% 部门级部分调整，月率必须按精确式 `α_m = 1 − (1 − 0.30)^(1/12) = 0.029285530376777613` 计算，不能用 `0.0289` 近似值代替年度参数：

```
ΔL^d_t = α_m · (L*_t − L_{t−1})
B^inv_t = Σ_s max(0, wage_bill_{s,t} − firm_deposits_{s,t})
B_t = max(B^inv_t, ΔL^d_t)
R^sched_t = Σ_s max(0, 0.15 · (firm_deposits_{s,t} − 0.20 · K^real_{s,t}))
R_t = min(R^sched_t, max(0, L_{t−1} − L*_t))
L_t = L_{t−1} + B_t − R_t
```

`B^inv` 精确定义为现有工资垫款缺口，不是新增投资借款路径。既有工资借款仍按工资需求先融资；高于工资缺口的锚定借款留在企业存款，资金、负债与资产按现有 SFC 流程入账。`L_{t−1}` 和 `L*_t` 在本 tick 发放贷款/偿本之前读取；当 `L_{t−1} ≤ L*_t` 时 `R_t=0`，即全部到期偿本展期。`MonetaryAggregateRule` 若启用，仍按 §11.4 先形成 `B_t` 需求，再由旧数量 cap 削减，只有 cap 削减部分计入 `rationed_demand`。

校准先从 fresh tick 0 读取 `K^real_0`、`P_0` 和 `L_0`，算 `L*_1 = 0.30 · K^real_0 · P_0`；完成 tick 1 后与实际 `L_1` 比较，相对偏差 `abs(L*_1−L_1)/abs(L_1)`。`>5%` 时停止实现，不调 `g`；`<2%` 为目标，`2–5%` 则如实标为目标未达到并按规定继续。还要保存前 200 tick 同步资本/CPI/名义 GDP/债务数据，并逐 tick 断言 exact SFC 残差为零。新校准证据单独保存在 `analysis/credit_demand_anchor/v2/`，不覆盖第一版文件。

**第二版校准检查点（2026-11-28）**：fresh `keynesian_sfc`, seed 42, default policy/ablation, anchor Off。tick 0（设定 physics 后、任何 step 前）测得 `K0=626.00000000000011369`、`P0=1.0`、`L0=219.10`；故 `L*_1=.30·K0·P0=187.80000000000003979`。tick 1 实际 `L1=187.131707`，相对偏差 `0.00357124407570350`（0.3571244%），通过 `<2%` 目标且未触发 `>5%` 停止条件。逐期数据在 [`analysis/credit_demand_anchor/v2/calibration.csv`](../analysis/credit_demand_anchor/v2/calibration.csv)，200/200 tick exact SFC 残差均为 0，max abs raw=0；CSV SHA-256 `257dd785fda35a946efe28407ae48fa1e0f5eeeb1d1ce839d1f5aa8437268d22`，方法与命令见该目录 `README.md`。本次 tick 对齐观察的 `L1/(K0·P0)=0.29893243929712454`；与前文给出的参考比率 0.2957 略有差别，但都围绕 0.30，此处按直接 probe 的 lagged tick0 值作验收。

启用时 CSV/TickReport 增加以下诊断：`credit_target_stock`（Money 原值精确十进制字符串）、`credit_target_debt_gdp`（同 `private_debt_to_gdp_annual` 口径的年名义 GDP 分母）、`credit_target_gearing`（目标债务 / 滞后名义资本）、`credit_gap_to_target`（带符号的 `L_{t−1}−L*_t`，Money 原值精确字符串）和 `rationed_demand`（仅被旧总量 cap 削减的 Money，精确字符串）。Off 时不序列化新增报告字段；Off legacy-hash 比较仅排除已知旧三个诊断字段及这些明确新增字段，旧报告顺序/字节/残差后缀必须不变。报告/API 中金额不得转换成 JavaScript number。

第二版 tick 1 与 200 tick 校准结果、逐配置 On/Off 结果及文件哈希在该目录 `README.md` 记录。§11.5 原有长跑健康阈值和 Off 回归要求继续适用。

| 项 | 判据 |
|---|---|
| 存量水平（v2 口径） | 末 20% 均值 `L/K^nom` ∈ [0.9·g, 1.1·g]，且末 20% 均值 `private_debt_to_gdp_annual` > 0.02（不许归零）。原 v1 判据“债务/GDP ∈ [0.4,1.2]”是 0.75 GDP 口径目标的配对判据，随 v2 换口径作废，保留为历史记录，不再作为门 |
| 工资份额 | 末 20% 均值 > 0.25（现状 legacy 末值为 0） |
| 失业率 | 末 20% ≤ 0.25（现状 0.88） |
| 产出 | 有界；末 20% 与首 20% 均值偏差 ≤ 15% |
| 账本 | 逐 tick SFC 残差 = 0，共 ≥ 60,000 tick |
| 回归 | 关闭时（`Off`）与现基线逐位相同：2000 tick CSV 字节相等 + 33 格 `trajectory_fnv1a64` 相等 |

默认 `Off` 保持不变；若要设为新默认，必须重建基线（214,000 tick 审计 + refined2 全部重跑）并单独提交。

### 11.5.2 v3 基线：锚成为默认后的实测（2026-11-28）

默认翻转后，用 `crates/sim-core/examples/preset_suite_longrun.rs` 重跑 11 配置 × 3 seed × 20,000 tick（33 行，逐 tick exact SFC 残差 0，共 660,000 tick），产物 `analysis/preset_impl/v3/suite_20k_v3.csv`（provenance `credit_anchor_default_on_v3`）。下表为 3 seed 均值，On 列与 Off 对照（`analysis/preset_impl/suite_20k.csv`，默认翻转前）：

| 配置 | GDP 偏差% Off→On | 末 20% 均值 GDP Off→On | 末工资份额 Off→On | 末债务/GDP Off→On |
|---|---|---|---|---|
| keynesian_sfc | −0.53→−0.41 | 135.9→135.8 | 0.525→0.526 | 0.000→0.075 |
| social_democratic | −0.67→−0.67 | 145.7→145.5 | 0.478→0.479 | 0.000→0.074 |
| market_liberal | −0.26→−0.46 | 139.4→138.6 | 0.068→0.244 | 0.000→0.248 |
| dsge | −0.47→−0.63 | 145.4→144.7 | 0.048→0.075 | 0.000→0.263 |
| austrian | −1.16→−0.57 | 137.8→144.3 | 0.005→0.118 | 0.000→0.262 |
| legacy / sfc_baseline | −13.32→−15.57 | 120.2→108.4 | 0.000→0.000 | 0.000→0.164 |
| marxian | −17.73→−18.86 | 64.7→60.3 | 0.006→0.004 | 0.000→0.159 |
| ogas | −74.33→−64.77 | 13.5→13.5 | 0.159→0.159 | 0.000→0.167 |
| worker_cooperative | −84.80→−83.81 | 13.2→13.1 | 0.283→0.285 | 0.000→0.166 |
| **state_led_developmental** | **9.12→40.19** | 137.6→135.3 | 0.503→0.506 | **0.016→23.220** |

结论（只写数据支持的）：

1. **锚确实止住了“债务归零”**：九类配置末债务/GDP 从 0.000 升到 0.074–0.263，keynesian 0.075 与其 g=0.30 的目标量级一致。这是本机制唯一被证实的功效。
2. **它不是长程健康的解**：G3 在 On 下仍 0/33 通过；`legacy`/`sfc_baseline` 与 `marxian` 的工资份额仍为 0（0.000 / 0.004），失业率 0.894 / 0.941。债务归零不是工资崩塌的必要条件，锚只改了债务这一条。
3. **市场出清类配置的工资份额被抬高**（market_liberal 0.068→0.244、austrian 0.005→0.118、dsge 0.048→0.075）：债务存量带来利息支付与可贷资金需求，改变了工资谈判的参照。这是分布效应，需要在论文里作为“债务-分配耦合”单独陈述，不能当作校准成功。
4. **state_led_developmental 保留为已知债务比限制**：末债务/GDP 23.2（三个 seed 分别 23.46 / 23.13 / 23.07），末 GDP ≈135、工资份额 0.506、失业率 0.252；GDP 偏差和回撤见 §11.5.2 原始表。早期把它归因于 `StateQuotaPriority` 超过需求额度的解释已由 §11.5.3 的逐 tick 跟踪更正：未发现任何超出 B、sector allocation、reserved quota 或 ordinary pool 的授信。State-led 的 `not_claimed` 现显式标记其 default-On 债务比限制；不要将其作为债务健康的预设。

证据文件：`analysis/preset_impl/v3/suite_20k_v3.csv`（33 行）、`part_*.csv`（按配置分片）、`log_*.txt`；四 alpha 与 0.0770 60k 见 `analysis/phase_sweep/v3/`。**旧哈希不可比**：任何 `trajectory_fnv1a64` 都只在其所属 provenance 内有效。

### 11.5.3 P1 结案：StateQuotaPriority 的债务比限制（2026-11-28）

这次跟踪没有更改生产信贷或还本规则。新审计用 seed 42、1、2 各跑 `state_led_developmental` 20,000 tick；seed 42 逐轨迹哈希 `6187ef6e6525eb39`、seed 1 `8288540c32e421ce`、seed 2 `41c5ec99825bdeca` 均与 v3 对应行一致。每 seed 20,000/20,000 tick 的 exact SFC 检查通过，最大 raw 残差为 0。原 v3 CSV 保持不变。

#### 数量路径诊断

信用需求公式按 §11.2 执行。全程没有发现授信超过获批预算 `B=max(B_inv, ΔL^d)`、sector allocation、sector capacity、reserved quota 或 ordinary pool 的情况。逐 tick 记录的超额次数全部为 0；实际 extra credit 也从未超过 `ΔL^d`。问题出在还款现金分布和贷款主体不匹配：`R_sched` 是跨部门正现金盈余的总和，而当前实现先按各部门的 `R_sched_s` 分摊还款，再调用同一部门的 `repay_loan(s, amount)`。在 state-led 运行里，贷款集中到 PublicServices (sector 10)，其余有盈余的部门大多没有该部门的贷款；同部门还款会因此落空。

| seed | 20k 末债务/GDP | 末 L/L* | B 请求 raw 总额 | 实际发放 raw 总额 | 超 B tick | R_sched raw 总额 | R_alloc raw 总额 | 实际还本 raw 总额 | 分配到零贷款部门 raw | 未实现还本 tick | FNV |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|
| 42 | 23.455324 | 301.085× | 79,985,060,121 | 40,015,759,820 | 0 | 411,122,344,753 | 364,820,773,522 | 498,670,235 | 364,321,641,319 | 18,098 | `6187ef6e6525eb39` |
| 1 | 23.133091 | 296.453× | 79,110,151,966 | 39,585,441,163 | 0 | 444,475,590,816 | 396,368,576,676 | 402,363,466 | 395,965,714,619 | 18,643 | `8288540c32e421ce` |
| 2 | 23.070537 | 295.821× | 78,900,958,007 | 39,481,700,114 | 0 | 443,075,232,732 | 395,361,245,512 | 406,384,937 | 394,954,139,620 | 18,669 | `41c5ec99825bdeca` |

raw 金额是 Money(i128) 的 micro-money；除以 1,000,000 得模型货币单位。授信预算中，请求和实际 grant 是正额流量总和，不是末存量。

seed 42 tick 9,363 的对照行给出局部机制证据：开盘实际贷款 `L=13,038.328736`、目标 `L*=130.402260`；当期 `B_inv=5.026078`、`ΔL^d=0`，所以获批 `B=5.026078`，实际工资贷款为 `2.513039`。实际 grant 是 B 的 50%，没有超出 B。PublicServices 部门持有 13,040.841775 贷款，却没有预览盈余/可用于还本现金；其余部门贷款为 0，但汇总还本分配合计 22.499210。same-sector `repay_loan` 因这些收款部门没有贷款而全部返回 0。其他 3 个 seed 的首个 L/L* 超过 100× 分别出现在 tick 9,361 / 8,545 / 8,590；逐行 raw 证据见 [`state_led_trace_snapshots.txt`](../analysis/preset_impl/v4/state_led_trace_snapshots.txt)。

这不是 CPI 或目标分母膨胀。tick 20,000 seed 42：滞后实际资本 429.155231，CPI=1，目标本金 `L*=128.746569`；实际本金 38,761.233845，因此 `L/L*=301.085`。报告 real GDP=134.946682、nominal GDP=137.721559，目标债务/GDP=0.077903、实际债务/GDP=23.455324。高 debt/GDP 来自实际贷款存量远超目标，而不是名义锚的价格分母。

当前 §11 定义了汇总 `R_sched`，但现有 firm-local repayment 不能用其他部门盈余替单一 debtor 部门还款。未经设计明确授权，不能把其改成跨企业资金池；也不能加硬债务上限或改动 B 的需求公式来迎合健康带。因此本版本按明确的 preset-level 限制结案：`state_led_developmental` 在 CreditDemandAnchor default On、g=0.30 下不声称债务/GDP 健康；`PresetSuite::not_claimed` 已披露 seeds 42/1/2 的实测量级。此结论只限定该套件的该组默认参数，不推广为所有 StateQuotaPriority 组合的定理。

### 11.5.4 V5 劳动机制复核与有限启用（2026-11-29）

V5 按固定候选 `task_reinstatement_feedback=0.005`、`real_wage_norm_adjustment=0.02`（月度系数）复核了原 G3 行标准。三种 seed 的 `legacy` 与 `sfc_baseline` 共六行均通过；因此这两个等价配置启用该参数对。Marxian 的 `.005` task 候选仍未通过，其他九个 suite 配置维持零值。不得把试验数值解释为文献校准值；参见 `analysis/preset_impl/wage_task2/v5_candidates/README.md`。

#### 敏感性与水平

seed 42、20,000 tick 的五个不同参数点（各含 `legacy` 与等轨迹的 `sfc_baseline`）显示，末 20% 工资份额为 15.62%–48.35%。在 `task_reinstatement_feedback=.005` 时，`real_wage_norm_adjustment` 从 `.01`、`.02` 提高到 `.04`，份额从 15.618% 经 34.107% 升至 48.353%；提高该参数可把份额推向 48%，但仍低于 57%。任务反馈的关系非单调：在工资规范调整 `.02` 时，task 系数 `.0025/.005/.010` 对应份额 16.236%/34.107%/30.039%。GDP 稳定性也不随参数单调改善：同一任务反馈 `.005` 下，首末窗口 GDP 均值变化为 −6.167%（工资系数 `.01`）、+6.248%（`.02`）、+7.737%（`.04`）；任务反馈 `.010/.02` 与 `.0025/.02` 分别为 −22.211% 与 −14.968%，未过原行判据。**34.11% 不得作为结构常数或校准值引用；提高 `real_wage_norm_adjustment` 可把份额推向 48%，但仍在 57% 下方，且参数上调与 GDP 稳定性不单调。** 这些是单 seed、五个参数点的敏感性读数，不构成普适目标或区间外推。完整结果和复现方式见 [`sensitivity_v5/README.md`](../analysis/preset_impl/wage_task2/sensitivity_v5/README.md)。

口径参照：BEA 2023 劳动份额为 57%（雇员报酬 / GDI−业主收入）；BLS 2026Q2 非农企业口径为 52.8%。模型 `marxian.wage_share` 是名义工资账单（含行政工资）/模型名义 GDP，不含雇主福利或业主收入，分母覆盖模型全行业名义 GDP。因此两项美国比率只是量级参照，不是模型校准目标；具体定义与限制见 `sensitivity_v5/README.md`。

完整 shadow 审计为 11 配置 × 3 seeds × 20,000 tick，共 660,000 次逐 tick exact-SFC 检查，最大 raw 残差为 0。目标六行通过；另外 27 行的轨迹 hash 与 v4 逐 `(preset_id, seed)` 完全相同。全表不是全绿：原严格标准下 21/33 行通过，未通过项仍是 Marxian、Ogas、state-led developmental、worker cooperative 各三行；其失败没有通过放宽判据或重调参数隐藏。详见 `analysis/preset_impl/wage_task2/v5_shadow_suite/README.md`、`suite_20k_shadow.csv` 与 `hash_audit.csv`。

新 `SimulationEngine` 启动显式采用 Legacy 的 `.005/.02`，而 `WorldPhysics::legacy()` 与两个新字段的 serde 缺省仍为零，旧 JSON/存档不会自动继承新劳动机制。其余五个内置 PhysicsPreset 和其余 suite physics 都显式保持零。sfc_baseline 与 Legacy 的 physics/policy 相同。回归测试在 tick 1 前比较新启动与“中性旧构造状态后应用 Legacy preset”的完整状态，并逐报告比较 32 tick；没有在构造期间使用这两项参数。

兼容性核验：显式 credit-anchor Off 的旧 2,000×131 列基线仍为 SHA256 `024c7cc1dc52f8cb90844b7e534c35904aecf1bceca418c57415efd79848a734` / FNV `3e709264a4a3eaca`。新 Legacy 启动在 F1/F2 强制置零时仍逐字节产生旧 On 基线 SHA256 `8ee9c0034335fd607463a9013b9ecd7f6cacd42bfd108647e8bc1dd6eddcca25` / FNV `a4592aef49b922db`。启用后的新 2,000 tick 基线另存为 `analysis/preset_impl/wage_task2/v5_baselines/baseline_legacy_promoted.csv`，SHA256 `e176e07c406815eb890c1e189e200fa20c680b0cf97e5e637e0d81d60917c73e` / FNV `5c8405167eb5ba00`；它不覆盖历史 reference。

原始计数及复核命令见 [`analysis/preset_impl/v4/README.md`](../analysis/preset_impl/v4/README.md)，摘要见 [`state_led_credit_audit.csv`](../analysis/preset_impl/v4/state_led_credit_audit.csv)。v3 与 v4 文件互不覆盖；v4 的完整 33 行验证见同目录 `suite_20k_v4.csv`。

### 11.6 文献（每条公式对应一段）

- **部分调整形式与 α_yr≈0.30**：Flannery & Rangan (2006), "Partial Adjustment Toward Target Capital Structures", *JFE* 79(3), 469–506。
- **调整是间歇的、比 SOA 更慢（0.30 取上界）**：Leary & Roberts (2005), "Do Firms Rebalance Their Capital Structures?", *JF* 60(6), 2575–2619。
- **债务比率动态、`d→0` 是假设产物**：Keen (1995), "Finance and Economic Breakdown: Modeling Minsky's Financial Instability Hypothesis", *JPKE* 17(4), 607–635。
- **债务-通缩：名义债务收缩本身压低产出**：Fisher (1933), "The Debt-Deflation Theory of Great Depressions", *Econometrica* 1(4), 337–357。
- **去杠杆的产出代价**：Eggertsson & Krugman (2012), "Debt, Deleveraging, and the Liquidity Trap", *QJE* 127(3), 1469–1513。
- **信贷/GDP 缺口作为政策锚（且缺口不是稳态目标）**：Drehmann & Tsatsaronis (2014), "The credit-to-GDP gap and countercyclical capital buffers: questions and answers", *BIS Quarterly Review*, March 2014。
- **贷款创造存款、SFC 记账一致性**：Godley & Lavoie (2007), *Monetary Economics*。

### 11.7 不声称

- 不声称这是微观企业最优化；这是**部门级规范**（sector-level norm）。
- 不声称 `α_yr = 0.30` 是部门总量的结构估计——把企业层面的 SOA 搬到部门总量是类比，不是估计。
- 不声称 `ν` 是 Modigliani–Miller 权衡的结构估计；它是校准参数，来源是债务/GDP 与债务/资本的水平事实。
- 不声称本机制能消除明斯基衰退；它只保证 gearing 不归零，衰退仍在。

## 12. 迷雾上报机制四修（Step 1 实现与 D5 复核）

> 范围：只改 `crates/sim-pomdp/src/lib.rs` 的观测过滤与随机流。**不动** `sim-core`、**不改** `PublicObservation` 字段名（`web/API_CONTRACT.md` 不变）、**不改** `McpToolCall`。不变量：同一 seed + 同一策略序列 → 观测序列逐位可复现。

### 12.1 为什么要修

四修之前，瞒报已用外生公式建模，但噪声共线、短缺率直报、取证背离度精确公开以及遥测衰减不足，削弱了迷雾的统计性质。四项机制与 D5 的简报修复均由 [`PomdpEnvironment`](../crates/sim-pomdp/src/lib.rs) 实现。

### 12.2 四修

**P1 分离观测噪声**

旧实现让同一个 `noise` 抽样同时进入 GDP、失业率和通胀，三条观测误差完全正相关。
改法：三个独立 `ChaCha8Rng` 流，种子 `world_seed ^ {0x11, 0x22, 0x33}`，各保留原有缩放（1.0 / 0.2 / 0.1）。
验收：5,000 次抽样，三流两两 `|ρ| < 0.05`；各自标准差与现状同量级（GDP 流 ≈ 0.0173）。实现保留三条命名 ChaCha 流；短缺噪声从 GDP 流取不重叠的第二个样本，不新增第四条随机流。

**P2 短缺率低报**

旧实现将 `rep.shortage_ratio` 直接赋给 `reported_shortage_ratio`，并在弱信号简报中按真实短缺率触发和输出。
改法：

```
shortage_bias = −(0.18·ratchet_coefficient + 0.10·mean_rationing) · (1 − shield) · shortage_ratio
reported_shortage_ratio = (shortage_ratio · (1 + shortage_bias) + noise_s · 0.5).clamp(0.0, 1.0)
```

符号依据：成就压力下短缺被系统性低报（Kornai 软预算与棘轮），故系数为负。
弱信号简报在 `reported_shortage_ratio > 0.08` 时触发，文字显示其百分比。简报同时引用既有的 `black_market_premium` 市场信号。

**P3 分档并滞后公开取证缺口**

`physical_forensic_gap` 读取 `t−2` 的报告与遥测背离度，历史不足时返回 `0`。常态公报将其量化到 `{0, 0.05, 0.15, 0.30}` 四档。当前的 `mean(audit_deterrence) > 0.5` 时公开该滞后值的精确读数。

**P4 将遥测衰减归一化**

旧噪声公式在 `telemetry_investment` 的 `[0, 0.08]` 值域内将噪声从 3% 降至 1%。遥测投资也进入宏观的 `ogas_eff = 1/(1+18·t)` 和能源开销 `0.35·t`。
改法（**不改 clamp**，避免动宏观）：以默认值 `t0 = 0.005` 归一化——

```
noise_scale = 0.03 / (1 + 25 · ((telemetry_investment − 0.005) / (0.08 − 0.005)).clamp(0, 1))
```

默认 t=0.005 时仍为 3%（保持现状手感），t=0.08 时 ≈ 0.00115（26 倍衰减）。
验收：t=0.005 与 t=0.08 的噪声标准差之比 ∈ [24, 28]。

### 12.3 回归与交付

- [D5 验证记录](../analysis/fog/README.md)包含可复现命令和结果。测试覆盖双实例的 200 tick 确定性、fork 从第 38 至第 200 tick 的延续、5,000 个噪声样本、低报与简报、分档和滞后、遥测衰减。
- 原任务书另列了两组 200 tick 的前后 CSV、默认策略的 KS 检验，以及高棘轮和高配给下平均低报至少 3 个百分点的轨迹目标。这些证据仍待按原实验口径归档。

### 12.4 明确不做（留给 Step 2 / Step 3）

- 不做棘轮状态化（Weitzman 1980；Freixas–Laffont–Tirole 1985）——需要给 `PomdpEnvironment` 加跨期状态并改动 `PolicyPrimitives`，会动宏观。
- 不做审计预算最优化（Border–Sobel 1987；Baron–Besanko 1984）——需要新的审计成本参数与预算约束。
- 不把发送方换成 LLM（Crawford–Sobel 1982）——需要多次采样与类型分布，属 Step 3。

### 12.5 文献

- Crawford & Sobel (1982), "Strategic Information Transmission", *Econometrica* 50(6), 1431–1451。
- Weitzman (1980), "The 'Ratchet Principle' and Performance Incentives", *Bell Journal of Economics* 11(1), 302–308。
- Freixas, Laffont & Tirole (1985), "Planning under Incomplete Information and the Ratchet Effect", *REStud* 52(2), 173–191。
- Border & Sobel (1987), "Samurai Accountant: A Theory of Auditing and Plunder", *REStud* 54(4), 525–540。
- Baron & Besanko (1984), "Regulation, Asymmetric Information, and Auditing", *RAND Journal of Economics* 15(4), 447–470。
- Kornai (1986), "The Soft Budget Constraint", *Kyklos* 39(1), 3–30。
- Holmström (1982), "Moral Hazard in Teams", *Bell Journal of Economics* 13(2), 324–340。

## 9. 文献清单（按用途）

**SFC / 异质宏观闭合**
- Godley & Lavoie (2007), *Monetary Economics: An Integrated Approach to Credit, Money, Income, Production and Wealth*.
- Lavoie (2014), *Post-Keynesian Economics: New Foundations*.

**利率与信贷**
- Wicksell (1898), *Geldzins und Güterpreise*（自然利率 vs 市场利率）。
- Bernanke & Blinder (1988), "Credit, Money, and Aggregate Demand", *AER* 78(3).
- Woodford (2003), *Interest and Prices*.

**名义锚 / 货币政策规则**
- Friedman (1956), "The Quantity Theory of Money: A Restatement"; Friedman (1968), "The Role of Monetary Policy", *AER* 58(1).
- McCallum (1988), "Robustness Properties of a Rule for Monetary Policy", *Carnegie-Rochester Conference Series* 29.
- Taylor (1993), "Discretion versus Policy Rules in Practice", *Carnegie-Rochester Conference Series* 39.
- Svensson (1997), "Inflation Forecast Targeting", *JME* 39(3); Svensson (1999), "Price-Level Targeting versus Inflation Targeting", *JMCB*.

**劳动供给**
- Keane (2011), "Labor Supply and Taxes: A Survey", *JEL* 49(4), 961–1075.
- Chetty (2012), "Bounds on Elasticities with Optimization Frictions", *Econometrica* 80(3).
- Saez (2001), "Using Elasticities to Derive Optimal Income Tax Rates", *REStud* 68(1).

**投资函数不稳定性（对应 0.075 阈值）**
- Hein, Lavoie & van Treeck (2011), Metroeconomica.
- Skott (2012), "Theoretical and Empirical Shortcomings of the Kaleckian Investment Function", *Metroeconomica* 63(1).
- Nikiforos (2016), "On the 'Utilization Controversy': A Theoretical and Empirical Note", *JPKE*.

**数值判定**
- Kuznetsov (1998), *Elements of Applied Bifurcation Theory*.

> 引用核对状态：Keane 2011 的卷期（JEL 49(4):961）已由 AEA 页面确认；Hein/Lavoie/van Treeck 标题已确认，卷期待落地前再核；McCallum (1988) 规则形式以"基础货币增长按名义目标缺口调整"表述，落地时需按原文公式校准权重。


**v4 完整套件复核**：`analysis/preset_impl/v4/suite_20k_v4.csv` 由默认 On 的无插桩 runner 完成 11 配置×3 seeds 的 33 行、660,000 tick exact SFC 断言，最大 raw 残差 0；按 `(preset_id, seed)` 与 v3 的轨迹 FNV 逐行比较 33/33 一致。CSV SHA-256 `67f76e61e4af7126a1a9c82d6a0f604c3e28edbb1a05e4518753c0ff441f5f18`。未改变生产信贷/还本逻辑，因此 state-led 三行也复现旧轨迹。G3 原门槛结果：GDP 有限正值 33/33；末段非吸收 18/33；回归带 15/33；整体 15/33。state-led 三 seed 的末 debt/GDP 为 23.455324/23.133091/23.070537、工资份额 .507550/.505614/.505621、失业 .252066/.252139/.252146，且三者末段非吸收通过、回归带失败。完整复现命令与逐行结果见 [`analysis/preset_impl/v4/README.md`](../analysis/preset_impl/v4/README.md)。金额单位校正：364,321,641,319 raw micro-money = 364,321.641319 模型货币，即约 364.322 千；不是百万。

## 13. 政治经济学工资路径复核（wire id `marxian`，2026-11-29）

### 13.1 命名与语义

用户界面与学校映射的显示名为“政治经济学”；序列化和 API 标识继续使用 `marxian`。`real_wage_norm_adjustment` 的已测语义是 CPI 平减、只在 `PhillipsCurve` 分支启用的 Legacy 工资项，因此它对 `MarxianReserveArmy` 不生效。政治经济学价格分支为 `LaborValueAnchored`，本次诊断据此将实际家庭篮子 CPI 与同篮子劳动价值价格参考比较：`labor_value_price_index = Σ basket_weight[s] * nominal_wage * vertically_integrated_labor_value[s]`。实验参数 `marxian_value_price_wage_adjustment` 的工资增长项为 `coefficient * ln(CPI / labor_value_price_index)`，只在劳动价值锚定的后备军分支使用；默认值为 0，所有预设保持关闭。该信号与劳动价值价格基准相称，但不是文献校准结果。Goodwin (1967) 的工资—就业压力关系为后备军工资分支提供机制背景；Shaikh (1998) 是现有垂直整合劳动价值算法的来源。不能据此声称实现完整马克思主义模型。

### 13.2 基线和原始门槛

未加实验项的已提交 v5 审计（20,000 ticks、每 tick exact SFC）给出：

| Seed | 最后工资份额 | 末 1,000 tick 最低工资份额 | 早期→末期失业率 | 失业率变化 | GDP 均值变化 | 最大回撤 | G3 |
|---:|---:|---:|---:|---:|---:|---:|---|
| 42 | 0.358% | 0.353% | 74.04% → 94.15% | +20.11 pp | −18.87% | 66.30% | fail |
| 1 | 0.360% | 0.353% | 74.03% → 94.15% | +20.12 pp | −18.86% | 66.54% | fail |
| 2 | 0.361% | 0.354% | 74.03% → 94.15% | +20.11 pp | −18.86% | 66.27% | fail |

严格门槛维持原值：real GDP 全程有限且为正；末 1,000 tick 资本、工资份额（最低值 `>1%`）、就业率（最低值 `>5%`）和债务非吸收；早期与末期 20% 窗口的 GDP 均值变化绝对值 `≤10%`，失业率变化绝对值 `≤5 pp`；每 tick 精确 SFC raw residual 必须为 0。失业率 88–94% 是观察到的基线末端状态，不是验收目标；工资份额改善 0.4–2 pp 也不代替上述门槛。

### 13.3 机制试验与结果

廉价四格筛查采用 seed 42、20,000 ticks：`task_reinstatement_feedback={0.005, 0.010}` × `real_wage_norm_adjustment={0.02, 0.04}`。四次运行均为 20,000 次 exact-SFC 检查、最大 raw residual 0；均通过 GDP 有限正值和末段非吸收子门槛，但都因回归带失败而未通过 G3。`real_wage_norm_adjustment` 不进入 Marxian 工资律；本 runner 会为每次调用重建输出 CSV，故详细行只保留最后一格，其他三格仅留有终端门槛结果，未重跑补数。

运行谱系补充：seed 42 的默认政治经济学 wage-share probe 实际跑了两遍相同的 20,000 tick 配置（PhysicsPreset::Marxian、默认 policy、seed 42）；第二遍只增加了逐 tick 劳动价值价格参考列，用于核对 CPI 与劳动价值基准的分离，不是独立轨迹复现。初筛的四次调用实际只有两个不同的有效轨迹配置：task=.005 与 task=.010 各跑两次；每对只改变 `wage=` / `real_wage_norm_adjustment`（均为 MarxianReserveArmy 未读取的 Phillips 专属参数），故是重复的有效配置。另有一次 task=.005、wage=.02 的重复初筛被中断在约 8,000 tick，未完成且未作为证据。候选文件 `v6_marxian_value_gap_00001.csv`（task=.005、value_gap=.00001）与 `v6_marxian_value_gap_00001_task0.csv`（task=0、value_gap=.00001）不是相同有效配置；两次传入的 `wage=` 和 `real_wage_norm_adjustment` 值不同但不起作用，唯一有效配置差异是 task feedback。其余七个 value-gap CSV 均为 task=0、且系数互异，分别是独立 seed-42 试验点。

seed 42 的 wage-share probe 显示末端名义工资停在现有 0.2 下限，CPI 为 4.825，CPI 实际/ labor-value basket 参考约为 218.7；末 1,000 tick 平均工资份额 0.360%、失业率 94.15%。直接劳动总量已到每部门 0.05 的实现下限（总计 0.60），而 CPI 约 4.792，劳动价值价格参考约 0.02191。该证据说明工资名义下限与后备军负向工资变化、实际价格通胀和劳动价值参考之间存在强烈分离；它不证明任何结构性修复都不可能。

| seed 42 候选 | 任务系数 | 价值价格工资响应 | 末期窗口工资份额 | 末期窗口失业率 | GDP 均值变化 | 失业率变化 | G3 |
|---|---:|---:|---:|---:|---:|---:|---|
| 未启用价格差反馈 | 0 | 0 | 0.360% | 94.15% | −18.87% | +20.11 pp | fail |
| 极小响应 | 0 | 0.00001 | 0.360% | 94.15% | −18.87% | +20.11 pp | fail |
| 中间响应 | 0 | 0.10 | 33.73% | 88.98% | +4.56% | +28.79 pp | fail |
| 较强响应 | 0 | 0.20 | 47.55% | 84.27% | +9.08% | +39.37 pp | fail |
| 较强响应 | 0 | 0.22 | 49.05% | 83.53% | +11.92% | +39.44 pp | fail |
| 较强响应 | 0 | 0.25 | 50.97% | 82.63% | +11.42% | +41.67 pp | fail |
| 较强响应 | 0 | 0.26 | 51.51% | 82.33% | +12.02% | +41.87 pp | fail |
| 较强响应 | 0 | 0.30 | 53.73% | 80.48% | +16.02% | +42.65 pp | fail |

各候选均完成 20,000 次 exact-SFC 检查且最大 raw residual 为 0。低响应仍落在工资下限吸收态；0.10 及以上大幅抬高工资份额并改变失业轨迹，仍不能通过失业率 ±5 pp 回归带。以 0.4–2 pp 改善为目标的可接受系数尚未找到，因而本机制不设置为 `PhysicsPreset::Marxian` 默认值；seed 42 未过 G3，seed 1/2 复核按门槛规则跳过。保留实验系数的零默认实现便于后续比较，不作为已修复或已校准模型。该结论只覆盖这里测试的工资差反馈和参数点；更换劳动需求、价格、生产或就业闭合关系的结构性设计仍需单独研究。

## 13.6 劳动需求通道筛查 V7（2026-11-29）

为检验“工资份额过低是否仅由工资规范造成”，V7 不改工资系数，转而在生产计划、劳动请求、劳动留置、技术劳动系数下限和行政就业五个真实劳动需求位置做单通道筛查。这样能区分“每单位产出用工”“沿用上期生产的用工请求”和“有薪公共就业”；没有采用议价/工资份额冲击，因为那是收入分配反馈而不是劳动需求本身，且会改动工资或盈余分配解释。

五个固定点和选择规则在 [`analysis/preset_impl/wage_task2/v7/README.md`](../analysis/preset_impl/wage_task2/v7/README.md) 先行登记。所有通道只在 `WageRegime::MarxianReserveArmy` 生效，物理量配置默认 0、旧存档字段缺失也加载为 0；Legacy、其他预设和六个内置参数不变。H1 乘在需求/配额混合的 planned-output 请求、生产能力截断之前；H2 改变每个计划单位对应的劳动请求；H3 以真实的上一期部门产出形成劳动留置需求，仍进入公共劳动配给及工资账单；H4 在技术更新后提高下期可用的直接劳动系数下限；H5 增加现有行政就业份额，既计入 `employed_labor` 也由政府 `admin_wages` 现金流支付。所有工资仍走现有 `Money` 账本，逐 tick exact SFC。

### seed 42 单通道

运行：`$env:VSLANG='1033'; cargo run -p sim-core --example wage_task2_candidates -- analysis/preset_impl/wage_task2/v7/singles candidates=marxian_f2_off,marxian_h1_output_orders,marxian_h2_labor_intensity,marxian_h3_labor_retention,marxian_h4_direct_labor_floor,marxian_h5_public_jobs`。每行 20,000 次精确账本检查，raw 最大绝对残差 0。基线轨迹哈希 `e786a3252f904e15` 与已存 v4 Marxian seed 42 相同。

| 点 | GDP 首末20%均值变化 | 失业率变化 | 末20%工资份额 | 末1000最小工资份额 | 末1000最小就业率 | 债务正值 ticks | 严格 G3 |
|---|---:|---:|---:|---:|---:|---:|---|
| 无通道基线 | −18.866% | +20.112 pp | 0.3601% | 0.3534% | 5.456% | 1000 | 失败：GDP、失业、工资份额 |
| H1 orders (.10) | −18.868% | +20.113 pp | 0.3601% | 0.3534% | 5.456% | 1000 | 失败：GDP、失业、工资份额 |
| H2 labor intensity (.25) | −19.342% | +22.641 pp | 0.4176% | 0.4098% | 6.309% | 1000 | 失败：GDP、失业、工资份额 |
| H3 labor retention (.25) | −19.342% | +22.642 pp | 0.4176% | 0.4069% | 6.397% | 1000 | 失败：GDP、失业、工资份额 |
| H4 direct-labor floor (.15) | −18.278% | +11.790 pp | 0.9792% | 0.9588% | 14.735% | 1000 | 失败：GDP、失业、工资份额 |
| H5 public jobs (.05) | −19.841% | +19.638 pp | 0.6188% | 0.6083% | 9.682% | 1000 | 失败：GDP、失业、工资份额 |

固定排序规则中所有单通道均通过 2/5 门槛；按最差标准化边际，H4 与 H5 居前，因此仅将其组合一次，系数保持 H4=.15、H5=.05，不根据结果调值。组合 seed 42/1/2 的末20%工资份额均约 1.1827%，末1000最小工资份额分别 1.1671%/1.1674%/1.1689%，最小就业率 18.145%/18.181%/18.233%，每 seed 债务正值 1000/1000，故这三项通过。GDP 均值变化为 −19.337%/−19.317%/−19.324%，失业率变化为 +11.912/+11.912/+11.907 pp，仍分别超出 ±10% 与 ±5 pp 界限；组合严格 G3 三行均失败。组合 60,000 次逐 tick SFC 检查的最大 raw 残差为 0。相较对应 v4 Marxian 中性行的 GDP −18.866/−18.856/−18.859%、失业 +20.112/+20.116/+20.114 pp，组合改善了末段工资与就业，但没有稳定宏观回归指标，不能晋升为默认。

完整单点和组合结果及轨迹哈希见 [`singles/trial_20k.csv`](../analysis/preset_impl/wage_task2/v7/singles/trial_20k.csv) 与 [`combination/trial_20k.csv`](../analysis/preset_impl/wage_task2/v7/combination/trial_20k.csv)。兼容性锚由 `preset_impl_baseline` example 写到忽略的 `target/wage_task2_v7/`：显式 On、旧 Legacy 劳动两轴置零仍为 2,000×131 列 SHA `8ee9c0034335fd607463a9013b9ecd7f6cacd42bfd108647e8bc1dd6eddcca25` / FNV `a4592aef49b922db`；显式 CreditDemandAnchor Off 同样为 2,000×131、SHA `024c7cc1dc52f8cb90844b7e534c35904aecf1bceca418c57415efd79848a734` / FNV `3e709264a4a3eaca`；两项精确残差都为 0。`cargo test -p sim-core` 为 57 passed / 0 failed，新增回归 `marxian_employment_shortfall_channels_are_opt_in_exact_and_regime_scoped` 覆盖五通道触发、仅 Marxian、生效时 exact SFC。

新参数保持零值时，还重跑了默认 11 配置 × 3 seeds 的 20,000 tick 审计：33 行、660,000 次 exact-SFC 检查、raw 残差最大 0；逐 key FNV 与 v5 shadow 中 Legacy/sfc_baseline、v4 中其余九配置全部 33/33 相同。严格 G3 仍是 21/33，失败配置和门槛结果未改。总表和逐行哈希来源分别见 [`suite_20k_v7.csv`](../analysis/preset_impl/wage_task2/v7/suite_20k_v7.csv) 与 [`hash_audit_v7.csv`](../analysis/preset_impl/wage_task2/v7/hash_audit_v7.csv)。

结论限于所登记参数和 seed 42/组合 seeds 1、2：五个需求机制均未达到完整 G3。没有改动 `PhysicsPreset::Marxian` 或其他默认，五个新增系数继续为零；组合只是改变工资份额与末段就业的实验点，不是通过验收的修复或校准结果。

## 14. `reality_anchored` 正式套件

套件以 `PhysicsPreset::KeynesianSfc` 为物理基座，采用 `PolicyPrimitives::default()` 政策向量。第 15 轮的标定点用作长期参数。新世界按原套件的信贷上限和工资份额目标起步，再逐月过渡。

| 字段 | 值 |
|---|---:|
| `labor_dispute_labor_loss_scale` | 0.10 |
| `wage_share_target` | 0.58 |
| `wage_share_adjustment` | 0.20 |
| `firm_credit_to_gdp_limit` | 0.75（年化名义 GDP 的比例，作为资本缓冲参考） |
| `asset_based_payroll_credit` | `true`（旧档缺省 `false`） |
| `payroll_inventory_advance_rate` | 0.65（可设 0–0.65，缺省沿用 0.65） |
| `nominal_anchor` | `price_level_target` |
| `inflation_target` | 年化 0.02 |
| `inflation_expectation_weight` | 0.00 |
| `target_inflation_expectations` | `true` |
| `wage_inflation_indexation` | 1.00 |
| `replacement_cost_accounting` | `true`（仅 `reality_anchored`；字段默认 `false`） |
| `lagged_labor_market_denominator` | `true`（仅 `reality_anchored`；字段默认 `false`） |

`startup_credit_wage_transition` 依据世界已完成的月数确定过渡权重。以 `p = clamp(已完成月数 / 1200, 0, 1)` 计算 `3p² − 2p³`，用同一权重将企业信贷参考值从 `1.00` 插值到 `0.75`、工资份额目标从 `0.55` 插值到 `0.58`。第 1 月使用起始值，第 1201 月起使用精确的长期值。已有世界应用该配置时沿用当前月数。工资份额修正系数全程为 `0.20`。

正式套件 `reality_anchored_v14` 用期初实际贷款余额除以上期年化名义 GDP，再与信贷参考值比较。高出参考值 2 至 10 个百分点，银行的资本充足率要求随差额增加 0 至 2.5 个百分点。参考值设为零可关闭该缓冲。分段规则取自 Basel 的逆周期缓冲指引，模型用设定的企业贷款参考值代理其长期趋势。[BIS 信贷与 GDP 缺口指引](https://www.bis.org/publications/credit-to-gdp-gap-and-countercyclical-capital-buffers-questions-and-answers)

工资贷款发放以实际工资缺口为限。企业可融资基础取上月实收营业净现金与合格库存抵押值两者中较高的金额，再扣除未还循环贷款，避免同一批存货及其变现收入重复计入。营业现金已扣实际支付的工资、投入支出、利息及税费。可储存商品库存以期初价格估值并限制在上月产量以内，再乘以可调质押率。银行仍按资本充足率和流动性约束逐笔审核，只有实际入账的还本才恢复额度。营业现金优先实际偿还循环贷款，工资缺口随后通过实际付薪比例影响用工与产量。资本存量信贷目标继续提供诊断。质押率范围参考 OCC 指南，库存数量上限及用模型期初价格估值是仿真口径。[OCC 应收账款与库存融资手册](https://www.occ.gov/publications-and-resources/publications/comptrollers-handbook/files/accts-rec-inventory-financing/pub-ch-accts-rec-inventory-financing.pdf#page=24)

`reality_anchored_v13` 采用此前的贷款存量硬上限。先从已结算现金按原盈余规则偿还本金，再按扣除实付本金后的贷款余额计算总体额度。该版本可通过 `--anchored-v13` 回放。旧档与冻结配置按序列化的原模式运行。

`replacement_cost_accounting` 自 `reality_anchored_v12` 起在正式套件中启用：以期初 CPI 代理资本品价格，将物理折旧计入名义经营盈余，并以同一公式用于预估还本和企业税基；投资加速器的月度替换成本回报按盈余、期初 CPI 与实际资本计算。物理折旧、股本与账本分录方程保持原式；金额可能因税基口径改变。旧配置、旧存档及固定校准输入默认关闭，因此这些历史轨迹仍用旧回报口径。此口径改善名义与实际单位的一致性，不等同于 GPDI 的完全测量匹配。

`lagged_labor_market_denominator` 在当前正式套件显式开启：劳动参与率更新前保存上期总劳动力，以同一期的上期就业人数除以上期劳动力，供工资和政治模块的滞后就业信号使用。初始比率为 112 / 120（93.33%）；旧口径混用本月更新后的劳动力分母，约为 98%。工资就业反应及政治失业反应仍受原有截断约束；本修正不预示工资或长期实证指标必然改善。旧配置和存档默认关闭。

价格水平目标以年化 `0.02` 推进。`target_inflation_expectations` 开启且滞后实际通胀权重为零时，刚性工资使用 `0.02 / 12` 的月度通胀预期做全额指数化。工资变化进入单位成本，由现有成本加成规则调整部门报价，当月 CPI 由更新后的报价和家庭消费篮子计算。该模式下部门价格上界为报价更新前 CPI 的 20 倍，价格水平目标利率限制在 `[0, 0.25]`。末段 CPI 通胀按实算价格轨迹统计。

### 第 15 轮固定参数记录

固定使用 `0.75 / 0.58 / 0.20` 的第 15 轮显式覆盖实验中，seed 42、1、2 在最后 4,000 月的失业率为 6.990%–6.997%、工资份额为 58.182%–58.195%、私债/年化名义 GDP 为 75.73%–75.74%，CPI 年化为 0%。每个种子共 20,000 次精确会计检查，残差全部为零。[第 15 轮数据与实验口径](../analysis/calibration/gate_closure/v1/README.md)

旧固定参数套件的正常入口记录 `v9` 中，seed 42 的末段均值与该轮同种子的显式覆盖相同。逐月 SFC 最大绝对残差为零，实际 GDP 最大回撤为 20.339%，该轮显式实验的名义 GDP 最大回撤为 17.026%。首末 20% 的实际 GDP 均值变化 +5.274%，失业率变化 −5.269 个百分点，超出 §5 的 ±5 个百分点回归带。这两份记录均对应启动过渡和新价格传导接入前的轨迹。[旧固定参数正常入口记录](../analysis/preset_impl/v9_reality_anchored_seed42.csv)

### 外部校准边界

SMM4 是冻结的旧版 Legacy 校准，不是当前 `reality_anchored` 的外部验证。其 1990–2009 拟合仅 2/7 个矩通过 4 HAC-SE，2010–2019 留出为 0/7；留出失业率为 24.81%（数据 6.22%），投资/GDP 4.27%（数据 16.89%），私人信贷/GDP 65.79%（数据 153.81%），利用率 69.09%（数据 76.67%），工资增长—失业斜率符号相反。该失败说明当前模型仍未获这些长期矩的实证背书；不能把旧分数当成新套件已验证，也不能由本次投资口径修正推断留出会改善。另，冻结 GPDI/GDP 包含住宅与存货投资，当前企业投资流并不完全覆盖这些组成。口径与结果见 [../analysis/calibration/smm4/report.md](../analysis/calibration/smm4/report.md) 和 [../analysis/calibration/smm4/README.md](../analysis/calibration/smm4/README.md)。

### 当前套件入口

`cargo run --release --locked -p sim-core --example preset_suite_longrun -- --late-moments target/reality_anchored_seed42.csv reality_anchored 42`

同一行 CSV 给出 G3 各门值、SFC 最大绝对残差和末 4,000 月平均年化通胀。`--anchored-v9` 选择第 15 轮固定参数版本。`--anchored-v1` 选择 2026-11-29 的原始套件。历史制度、名义层、现金池、信贷标定和长程实验从冻结配置读取原始输入。[历史回放命令](../analysis/MANIFEST.md) · [冻结配置](../analysis/calibration/institutional_v1/config.json)

### 原始套件（2026-11-29）

第 9–10 轮诊断的结论是：罢工楔子在本模型里实际充当收入政策锚，按现实量级缩小后工资份额或企业债务失控；债务侧归因显示期末贷款本金 102.5% 来自工资缺口融资滚存。因此把三处已验证为承重的参数固化为第六个具名套件，物理基线取 `PhysicsPreset::KeynesianSfc`，政策向量取默认值，四个显式覆盖为：

| 字段 | 值 | 含义 |
|---|---:|---|
| `labor_dispute_labor_loss_scale` | 0.10 | 政治罢工指标乘 0.10 才作为实际每月工时损失 |
| `wage_share_target` | 0.55 | 工资份额锚的目标 |
| `wage_share_adjustment` | 0.20 | 工资增长中的滞后份额误差修正系数（单月限幅 ±0.05） |
| `firm_credit_to_gdp_limit` | 1.00 | 本期新增企业贷款上限 = 1.00 × 年化名义 GDP |

验收口径沿用第 10 轮标定：20,000 tick、end-of-history 最后 4,000 月窗口；门槛为失业 3.5–7.5%、工资份额 45–65%、债务/GDP 0.4–1.6、最大回撤 <40%、逐 tick exact SFC 残差 0。seed 42/1/2 的末 tick 分别为失业 6.796%/6.793%/6.801%、工资份额 55.650%/55.654%/55.652%、债务/GDP 1.0077/1.0054/1.0072、最大回撤 21.74%/22.29%/21.95%，各 20,000 次逐 tick exact-SFC 检查残差全 0，G3 四门（GDP、终态非吸收、回归带、综合）三 seed 全 pass。该套件不改变 `PhysicsPreset` 枚举、不改任何内置预设的默认值，默认路径仍逐位等于 v3 基线。

不声称：三个系数是单 seed、单窗口筛选得到的可行点，不是结构识别结果；没有做留出验证与 320k tick 长跑；债务比 1.0 不是健康区间；套件不代表任何单一学派。证据与复现见 [`analysis/calibration/debt_channel/README.md`](../analysis/calibration/debt_channel/README.md) 与 [`docs/debt-channel-investment-anchor.md`](./debt-channel-investment-anchor.md)。

### 名义层与工资传导的后续判别

- **D1 通胀。** 在历史 seed 42 对照中，冻结 T1 和第 15 轮基座末 4,000 月的 CPI 分别恒为 1.006917 和 1.108684，部门相对价格带及绝对边界均未命中。第 15 轮基座加上货币总量信贷规则后，末段 CPI 读数相同，名义 GDP 路径偏差诊断值仍为 16.6624。当前套件把目标通胀预期接入工资指数化，再经单位成本传至成本加成报价。使用上面的套件入口读取末段实际 CPI 通胀。[已有诊断](../target/nominal_diagnostic_seed42.csv) · [冻结名义实验复现](../analysis/calibration/nominal_dynamics/v1/README.md)
- **D3 工资。** 已有 seed 42 对照中，覆盖度置零未改变两种基座的末段指标。当前代码把覆盖度乘在实际工资规范项上，KeynesianSfc 基座的该项系数为零。待判别的问题是引入有效工资议价后，工资成本及价格是否按机制次序响应。固定 0.75 信贷存量上限，独立开关工资议价与价格传导，保留两项关闭的对照。记录工资与单位劳动成本、CPI、失业率、工资份额和私债，并保留原门槛和逐月精确 SFC 指标。[工资更新](../crates/sim-core/src/engine.rs) · [已有诊断](../target/nominal_diagnostic_seed42.csv)

## 15. 政策评估候选套件 `reality_policy_candidate`

通过 Web 的具名套件列表或 `POST /api/physics/suite` 选择 `reality_policy_candidate`。Rust 入口为 `PresetSuite::by_id("reality_policy_candidate")`。它在 `reality_settled` 的实际资本订单结算上启用企业组用工机制。月报的 `labor_market_flows.firm_employment` 提供实付工时、新发岗位、转单和企业组退出、复工。`closing_paid_jobs` 以人数计，生产、工资和生产率计算使用实际支付工时。[企业用工与复现](../analysis/calibration/labor_cycle_v1/README.md) · [政策评估结果](calibration-report.md#政策评估候选的验收)
