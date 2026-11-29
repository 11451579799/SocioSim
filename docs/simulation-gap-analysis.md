# Simulation Gap Analysis: 从机制实验室到经济模拟系统

> 状态：2026-11-29 起草；对应 HEAD 88b91c1 之后的工作树。
> 相关文档：`docs/preset-suite-design.md`（预设套件与闭合轴）、`docs/calibration-protocol.md`（矩匹配协议）、`docs/schools-mapping.md`（学派映射）。本文回答两个问题：**「政策冻结下的模拟结果是否合理」** 与 **「距离完整经济模拟系统还差什么」**。

## 0 结论先行

1. 当前默认跑法（headless 20 000 tick）等价于**「政策冻结 + 制度缺位」**：`PolicyPrimitives` 是常量结构体，没有货币政策规则、财政反应函数或自动稳定器；劳动市场制度（最低工资、失业保险、工会/谈判覆盖、公共就业默认通道）在代码中不存在。
2. 因此当前结果**作为机制比较实验是合理的**（严格 SFC、确定性可复现、内部自洽），**作为水平预测不合理**（终态是角点：工资份额 0、失业 88%、劳动系数触底 0.05、CPI 漂到 2.6 倍）。
3. 差距不在机制数量，而在四件事：**制度方程、名义锚、数据校准、历史验证**。补齐顺序与验收标准见 §3。

## 1 「政府不调整政策」的语义判定

### 1.1 代码事实

- `crates/sim-core/src/policy.rs` 的 `PolicyPrimitives` 是每 tick 由调用方传入的纯数据结构，引擎内部**没有任何反馈规则**（`taylor`、`reaction_function`、`stabilizer` 在 crates/ 下 0 命中；唯一出现的 `KeynesianStabilizer` 是 `crates/sim-ui/src/state.rs:180` 的显示标签，不驱动引擎）。
- 政府支出：`crates/sim-core/src/engine.rs:1527` 以 `physics.government_consumption_share`（默认 0.14）乘基准 GDP。
- 转移支付：`crates/sim-core/src/engine.rs:1518-1519` 的 `welfare_bill = prev_nom_gdp_est * policy.welfare_transfer_share`（默认 0.06），**按名义 GDP 指数化**；失业率上升时人均福利下降，不具备自动稳定器方向。
- 制度关键词全库 0 命中：`minimum_wage`、`wage_floor`、`unemployment_benefit`、`unemployment_insurance`、`union_density`、`bargaining_coverage`、`collective_bargain`、`job_guarantee`。

### 1.2 判定

| 读法 | 是否合理 | 理由 |
|---|---|---|
| 作为「政策冻结」的受控反事实（controlled counterfactual） | 合理 | 与 DSGE 的 no-policy-rule 基准同构；SFC 每 tick 归零、确定性种子、轨迹可复现 |
| 作为「现实中的被动政府」 | 不合理 | 现实被动政府仍有 UI、最低工资、累进税自动稳定器；模型里这些机制不存在，福利还是顺周期的 |
| 作为「水平预测」 | 不合理 | 终态由未锚定名义量与未标定技术系数决定，不是经济力量均衡 |
| 作为「机制归因实验」 | 合理 | 可以回答「失业里多少来自罢工楔子、多少来自计划用工、多少来自产能」这类排序问题 |

**结论句**：现在的模型是「内部一致、可复现、可做机制比较」的实验室，不是「能预测现实」的模拟系统。

### 1.3 一个具体的归因样例（已提交证据）

`analysis/calibration/steady_state/summary.csv` 的 legacy/baseline 行（seed 42，20 000 tick）：

- `strike_labor_loss = 0.1992` 直接乘在 `productive_labor_cap` 上（`crates/sim-core/src/engine.rs:1060-1062`），故失业率硬下界 ≈ 19.9% + 行政就业 1.5% ≈ 21.4%；观测 22.99%。
- 罢工上限来自 `crates/sim-core/src/politics.rs:156-160` 的 `0.28 * (1 - exp(-2.4 * net_rebellion))`，是常态扣减而非偶发事件；OECD/ILO 口径罢工损失通常是年工时 <1% 量级。
- 计划产出 282.63 / 生产产能 369.89 = 76.4%（正常利用率参数 0.82）；计划用工 75.03；劳动力 93.14。即使计划产出提到 0.82，劳动需求也只有 369.89×0.82×0.2792 ≈ 84.6 < 93.14，故仍有约 8% 结构失业。

=> 「约 20% 的失业是政治楔子常数，约 2–8% 是产能/劳动系数/劳动力三元失衡」，这两条都不是通过调参能收敛的，必须改模型结构。

## 2 缺口分层

| 层 | 现状（代码锚点） | 缺口 | 代价 |
|---|---|---|---|
| 政策反馈 | `PolicyPrimitives` 常量；无规则 | Taylor 规则、财政反应函数/债务可持续规则、UI 自动稳定器 | 小（T1） |
| 劳动制度 | 行为方程有（Phillips/预备军/工资规范），制度 0 | 最低工资/工资地板、替代率、谈判覆盖、公共就业默认通道 | 中（T1–T2） |
| 名义层 | 货币内生（`EndogenousDepositCreation`）；`base_money`/`money_multiplier`/`yield_curve`/`term_premium` 全 0 命中；`NominalAnchor` 有但默认关 | 基础货币→准备金→存款的货币层级、期限结构、通胀预期形成 | 中（T2） |
| 金融层 | SFC 银行资产负债表完整、CAR/LCR、LOLR、救助；同业仅 meso ABM 事件（`crates/sim-core/src/meso.rs:208`、`:243-246`）；`collateral` 0 命中 | 宏观同业市场、抵押品与折扣率、银行资本动态与 NPL 处置闭环、影子银行 | 中大（T2） |
| 预期 | 适应性为主；Brock–Hommes 只用于资产定价信念切换（`crates/sim-core/src/finance.rs:145`）；工资方程是上期通胀持久项（`crates/sim-core/src/physics.rs:114`）；`forward_guidance` 仅存在于 sim-pomdp/sim-web 的策略动作，不进宏观引擎 | 前瞻预期、学习、调查预期锚定 | 中（T2） |
| 开放经济 | 外生块：`crates/sim-core/src/engine.rs:807` 汇率 AR(1)、`:808` 进口价、`:810` 出口需求 | 双国模型、利率平价、资本流动、汇率传递 | 大（T2–T3） |
| 生产结构 | 12 部门、中间投入，但替代弹性默认 0（Leontief）；`io_table`/`input_output` 0 命中 | 用 BEA/OECD IO 表校准的部门矩阵 | 中（T2） |
| 微观异质性 | meso ABM 2 500 企业 / 7 500 家庭 / 15 银行，**单向耦合**（只回传产能乘子与 EFP 价差） | 双向耦合（宏观价格与信贷条件反馈进 ABM 行为） | 大（T3） |
| 数据校准 | FRED 12 序列、SMM3 259 点全跑满（155 400 次零 SFC 残差） | 拟合 4SE 2/7、留出 0/7 未通过；缺全参数联合估计与数据 vintage 管理 | 中大（T2） |
| 验证 | 单路径确定性；无 CI；无历史情景回测 | 1970s 滞胀 / 2008 / 2020 三次回测；危机频率与深度；Okun/Phillips 斜率统计检验 | 中大（T2–T3） |
| 工程 | 确定性与 SFC 极强；20 000 tick 单格 11–25 s | 参数不确定性蒙卡、集合跑、CI | 小（T1） |

## 3 路线与验收标准

### T1「学术可辩护」（2–3 轮）

改动：货币政策规则（Taylor 1993 形式，系数按原文）、财政反应函数、UI 替代率与最低工资、名义锚默认打开（`NominalAnchor::InflationTarget`）、罢工发生率量级校准（上限 1–2% 工时）、产能/劳动系数/劳动力三元标定。
验收（全部预注册，缺一不可）：

1. 失业率末 20% 均值 5.5% ± 2pp；
2. 劳动份额 57%–60%（BEA 口径量级）；
3. CPI 年化 2% ± 1；
4. 私人债务/GDP 60%–90%；
5. 主周期 3–8 年；
6. 预登记矩 4SE 拟合与留出均过；
7. 660 000 tick 逐 tick exact SFC 残差 0；
8. 关闭全部新机制时轨迹哈希逐位等于当前基线（opt-in 不变量）。

### T2「结构完整」（4–8 轮）

货币层级与期限结构、宏观同业市场与抵押品、银行资本—NPL 闭环、开放经济双国、IO 表校准、历史情景回测。验收：三次历史情景的方向与幅度至少「方向正确 + 量级在同一数量级」，并披露不匹配处。

### T3「研究级」（8 轮以上）

ABM 双向耦合、全参数联合估计（SMM/贝叶斯）、ensemble 不确定性带。验收：给出参数后验与预测区间，而不是单点轨迹。

## 4 明确不做（避免过度建设）

- 不做更精细的 3D 前端；
- 不为凑数增加学派预设（学派是轴组合的签名，见 `docs/schools-mapping.md`）；
- 不用 LLM 代理替代结构性行为方程（LLM 只允许在策略层动作与 proposal 层，见 `docs/preset-suite-design.md` §12 与记忆中的三档权限设计）。

## 5 不做这些会怎样

- 若只补机制、不补制度与名义锚：系统继续漂向角点，更多机制只会让角点更精致。
- 若只补校准、不补结构：SMM 会在不可比的矩之间反复「拟合失败—改口径」，永远到不了 4SE。
- 若补了结构但不做历史回测：无法区分「模型对了」与「模型被调对了」。

## 6 代码锚点索引

- 政策数据：`crates/sim-core/src/policy.rs`（`PolicyPrimitives` 定义、`policy_interest_rate`）
- 政府支出与转移：`crates/sim-core/src/engine.rs:1518-1519`、`:1527`
- 罢工楔子：`crates/sim-core/src/politics.rs:156-160`、`crates/sim-core/src/engine.rs:1060-1062`
- 产能利用率与投资：`crates/sim-core/src/engine.rs:1981-1996`
- 开放经济外生块：`crates/sim-core/src/engine.rs:807-810`
- 资产定价信念切换：`crates/sim-core/src/finance.rs:145`
- 工资指数化：`crates/sim-core/src/physics.rs:114`
