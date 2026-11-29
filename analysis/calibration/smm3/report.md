# SMM3: 固定六百月的矩匹配搜索

## 预登记口径与运行

冻结输入为 `analysis/calibration/data/raw/fred_*.csv` 中已有的 FRED 文件，不重新下载或改变 vintage。估计使用 `PhysicsPreset::Legacy`、CreditDemandAnchor On、seed 42、default policy/ablation；每次评估先烧入 240 月，再采样 360 月。月度模拟观测按现有时间对齐聚成 120 个季度：样本模型季度 1–80 与 1990Q1–2009Q4 拟合期比较，模型季度 81–120 与 2010Q1–2019Q4 留出期比较。模型每 tick 检查 `net_financial_assets_raw() == 0_i128`。

预登记的 7 个加权矩为：`gross_capital_share_mean`, `investment_gdp_mean`, `private_credit_gdp_mean`, `capacity_utilization_mean`, `unemployment_mean`, `unemployment_sd`, `wage_growth_unemployment_slope`。目标来自现有 W209RC1、A041RC1、GDI、GPDI、GDP、QUSPAM770A、TCU、UNRATE、ECIALLCIV、CP 原始 CSV；窗口与矩的 SE 写在同目录 `targets.csv`。权重固定为各窗口 Bartlett/Newey–West HAC 标准误平方的倒数（滞后 4 季），即对角加权平方距离；没有用矩间协方差重加权。基线、随机搜索（seed 42，200 个 ChaCha8 均匀抽样）、三轮坐标搜索及 profile 扰动的所有已完成 scored draws 都参与全局最小值选择。Profile 本身不改变拟合目标或权重。每次评估都运行完整固定 240+360=600; 实际耗时仅作诊断，不会取消或截断评估。

**预登记通过规则**：拟合与留出窗口的每个加权矩均须满足 `|model − data| / HAC_SE ≤ 4`，且所有引擎账本检查为精确零；仅全部满足才称“矩匹配通过”。超出门槛只报告失败/方向性，不删矩、不调权重、不以诊断指标替代目标。

## 目标矩结果

| 窗口 | 矩 | 数据值 | HAC SE | N | 基线 | 基线 z | 候选 | 候选 z | 4SE |
|---|---|---:|---:|---:|---:|---:|---:|---:|---|
| 1990Q1-2009Q4 | `gross_capital_share_mean` | 0.402810713 | 0.002440523 | 80 | 0.689709241 | +117.556 | 0.402373956 | -0.179 | 通过 |
| 1990Q1-2009Q4 | `investment_gdp_mean` | 0.176493448 | 0.003849994 | 80 | 0.063236069 | -29.418 | 0.042581980 | -34.782 | 失败 |
| 1990Q1-2009Q4 | `private_credit_gdp_mean` | 1.388687500 | 0.044404445 | 80 | 0.119211557 | -28.589 | 0.235706754 | -25.965 | 失败 |
| 1990Q1-2009Q4 | `capacity_utilization_mean` | 0.799488492 | 0.008710318 | 80 | 0.538046463 | -30.015 | 0.635851395 | -18.787 | 失败 |
| 1990Q1-2009Q4 | `unemployment_mean` | 0.056520833 | 0.002816745 | 80 | 0.199906033 | +50.905 | 0.242082571 | +65.878 | 失败 |
| 1990Q1-2009Q4 | `unemployment_sd` | 0.012586792 | 0.002331712 | 80 | 0.003060253 | -4.086 | 0.008159793 | -1.899 | 通过 |
| 1990Q1-2009Q4 | `wage_growth_unemployment_slope` | -0.375320864 | 0.097975490 | 32 | -0.246513274 | +1.315 | -2.741111613 | -24.147 | 失败 |
| 1990Q1-2009Q4 | **窗口目标函数** |  |  |  | 19012.777783 |  | 7163.567848 |  |  |
| 2010Q1-2019Q4 | `gross_capital_share_mean` | 0.429193819 | 0.001160297 | 40 | 0.679728078 | +215.923 | 0.338930129 | -77.794 | 失败 |
| 2010Q1-2019Q4 | `investment_gdp_mean` | 0.168924237 | 0.004175425 | 40 | 0.082997464 | -20.579 | 0.042738814 | -30.221 | 失败 |
| 2010Q1-2019Q4 | `private_credit_gdp_mean` | 1.538050000 | 0.011852368 | 40 | 0.181850726 | -114.424 | 0.657931219 | -74.257 | 失败 |
| 2010Q1-2019Q4 | `capacity_utilization_mean` | 0.766691383 | 0.004918733 | 40 | 0.367064277 | -81.246 | 0.690939524 | -15.401 | 失败 |
| 2010Q1-2019Q4 | `unemployment_mean` | 0.062208333 | 0.006856806 | 40 | 0.209276207 | +21.448 | 0.248140882 | +27.116 | 失败 |
| 2010Q1-2019Q4 | `unemployment_sd` | 0.020502938 | 0.002649276 | 40 | 0.003759621 | -6.320 | 0.000709473 | -7.471 | 失败 |
| 2010Q1-2019Q4 | `wage_growth_unemployment_slope` | -0.134599328 | 0.028847197 | 40 | -4.684300149 | -157.717 | 2.026464366 | +74.914 | 失败 |
| 2010Q1-2019Q4 | **窗口目标函数** |  |  |  | 92114.568632 |  | 19119.659193 |  |  |

拟合窗口所有矩 4SE：**失败**；留出窗口所有矩 4SE：**失败**；全部 exact SFC tick residual：搜索成功评估均为 0（259 次成功评估，共 155400 次 tick 检查）。总评估 259，成功 259，失败 0；profile 周边评估 16；耗时 174.150s。结论：**未通过预登记矩匹配门槛；结果仅供方向/诊断解释**。


SMM3 evaluation integrity: 259/259 evaluations completed all 600 months; 155400 total completed monthly steps. `seconds` is diagnostic timing only; no elapsed-time cutoff or time-based censoring is used. Sum of measured evaluation durations: 174.129s. Failed rows, if any, record the actual failure tick and reason in `draws.csv`.

## 最小目标候选

| 评估 ID | 阶段 | 拟合目标 | 轨迹指纹 | 参数 |
|---:|---|---:|---|---|
| 248 | profile_minus | 7163.567848118225 | `2096513fa35df8b4` | `phillips_slope=0.00000000`, `target_employment=0.85000000`, `normal_capacity_utilization=0.91172843`, `investment_utilization_sensitivity=0.10250423`, `investment_profit_sensitivity=0.03347564`, `investment_q_sensitivity=0.02569016`, `investment_adjustment_speed=0.49990203`, `credit_target_gearing=0.34820017` |

最小候选是所有成功评估行中 `fit_objective` 的全局最小值，不以报告先前选择或局部 profile 标签优先。基线指纹 `bafe309331777fe3`；候选指纹 `2096513fa35df8b4`。

## 未加权诊断（不进入目标函数）

| 窗口 | 数据劳工份额（诊断） | 模型劳工份额（诊断） | 数据净企业利润/GDP（诊断） | 模型营业盈余/GDP（诊断） | 数据失业 AR(1)（诊断） | 模型失业 AR(1)（诊断） |
|---|---:|---:|---:|---:|---:|---:|
| 1990Q1-2009Q4 | 0.597189 | 0.597626 | 0.068589 | 0.353561 | 1.051260 | 0.933055 |
| 2010Q1-2019Q4 | 0.570806 | 0.661070 | 0.104096 | 0.291208 | 0.978046 | 1.049772 |

数据劳动份额定义为 `W209RC1/(GDI−A041RC1)`；被评分的 `gross_capital_share_mean` 在数据和模型两侧分别严格由 `1−labor_share` 与 `1−marxian.wage_share` 得到，两个互补份额不重复计分。`profit_gdp_mean` 不再参与目标函数：`CP/GDP` 是净企业利润口径，而引擎利润代理是总营业盈余，定义不一致，故仅列作诊断。失业 AR(1) 也仅诊断；本轮评分失业水平均值与样本标准差。

## 来源与边界

原始序列均沿用此前冻结的本地 CSV；时间/单位/口径说明见 `docs/calibration-report.md` 与 `analysis/MANIFEST.md`。矩间目标拟合不构成因果识别、结构参数置信区间或跨预设外推；profile 是局部诊断。单路径、有限窗口、参数边界命中和矩间替代都限制识别。

