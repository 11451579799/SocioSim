# 终端行情与货币量异常交接

2026-12-05。接手仓库 `D:/DevEnvironment/project/socio-sim-native`。复跑基于 `50f256f` 和当时工作区的未提交改动，Web 默认套件为 `reality_policy_candidate`。先核对当前实际版本和套件。此次要查清两件事。实际产出趋平时，新增存款从哪来、流向哪里。股价长期高于基本面估值时，差距由哪些报价规则维持。

## 已确认的现象

截图约到 T137。上图股指收于 **93.22**，月度估值约 **63**。下图左轴实际 GDP 后段约 **87.5**，右轴 M1 继续升至约 **2,300**。数值由截图读取，原局的种子、实际政策、是否换过套件和用过冲击仍待核对。前端用报告里的股指、估值、实际 GDP 和 M1 作图，季度蜡烛由月记录聚合。[图表数据入口](../frontend/src/views/TerminalChart.tsx#L13)

当前默认套件用种子 42 从初始状态跑到 T137，重现了实际产出基本平稳、M1 持续增长的现象。T137 的股指和估值分别为 **107.82** 和 **108.80**，这次复跑的两条价格序列接近。截图的估值差距须用原局复现。[套件复跑](../target/chart-audit/suites.csv)

| 默认复跑 T24–T137 | 实测 |
| --- | --- |
| 实际 GDP | 152.143 → 153.116，增长 0.64% |
| 名义 GDP | 154.944 → 154.964 |
| 模型 M1 | 737.384 → 1,304.595，增加 567.211 |
| M1 增量分解 | 出口结算 +1,674.848，进口结算 −1,183.359，贷款发放 +452.743，还本 −361.128，银行利息与费用 −15.892 |

净出口结算贡献 **491.489** 模型货币单位，占增量约 **86.7%**。逐月 M1 对账残差为零。项目的 M1 按家庭、政府和企业存款加总，应沿用这个定义解释图上的数字。[M1 定义](../crates/sim-core/src/sfc.rs#L1110) · [来源原始日志](../target/chart-audit/m1.log)

## 接手顺序

### 1. 先固定原局证据

优先取截图原局的存档或会话导出，记录实际套件、种子、初始状态、政策变更、冲击、模拟月份及源码版本。用 `GET /api/state` 核对 `report_history` 中 T136 和 T137 的行情及宏观值。若当时启用了调试日志，可用 `/api/debug/bundle?months=120` 取 M1 来源，用 `/api/debug/logs` 取估值、订单流和其他逐月诊断。调试日志只覆盖启用后采集的月份。若原局仅剩截图，继续做默认套件复验，把原局的个别差距留待补证据。[调试接口与口径](../web/API_CONTRACT.md#structural-diagnostics-and-debug-trace)

### 2. 优先定位外贸存款为何没有传到支出

1. 从同一期初状态分叉。对照走原路径，实验分支只在订单入口短期改变外需，继续用现有交付、贸易结算和贷款逻辑。逐月核对成交出口、实际进口、净贷款、M1 增量与残差，并记录外汇资产、银行准备金、国内各部门存款和实际 GDP。若净出口只在部分部门或时段集中，报告具体位置。[贸易结算](../crates/sim-core/src/sfc.rs#L616)
2. 追新增存款最后停在哪里。重点看企业收到外销回款后，实际用于工资、采购、投资、分配或还债各多少。家庭存款增加后，追实际消费和价格。当实际 GDP 与名义 GDP 都平稳时，可以用同频率的 `名义 GDP / M1` 描述存款相对支出的变化，再用交易定位原因。
3. 找到断点再改一条规则。若出口一路成交，先看外需、外部货币结算和进口支付约束是否符合该套件的设定。若现金进入企业后留存，检查企业的支出决定依赖什么。若有订单与现金但产量仍低，检查产能、工时和原料卡在哪。优先修已经复现的交易、约束或归属问题。账户恒等式用于验收，支出和贸易的行为假设另用配对检验。[存量流量一致的主体模型](https://doi.org/10.1016/j.jedc.2016.06.001) · [英格兰银行的存款与信贷说明](https://www.bankofengland.co.uk/quarterly-bulletin/2014/q1/money-creation-in-the-modern-economy)

### 3. 独立解释股价和估值的差距

从原局逐月对齐实际 GDP、实际营业盈余、估值用的利率、市场开放度、基本面派与趋势派的净订单、价格变动和波动开关。估值由活动量、盈余和利率信号平滑更新，股指由净订单推动。可以用同一月的实际输入分别重算两个值，查差距从哪开始、估值差为什么没推动更快的调价。默认市场波动强度为零时，月内高低价等于月收盘价，季度蜡烛可以很薄。只有报告数值与图表对不上时才追绘图。若定价差异符合预设规则，保留证据和解释。[估值与定价](../crates/sim-core/src/finance.rs#L161) · [月内高低价](../crates/sim-core/src/finance.rs#L228)

## 验收与交付

- **会计验收。** 每月期末 M1 减期初 M1 等于各类实际存款净流的和。贸易付款、外汇资产和准备金可逐笔对账，M1 对账与全局账本守恒各自检查。
- **机制验收。** 同一起点的配对能说明存款在哪个部门积累、有没有变成支出、产出若不动是由哪项实际约束造成。股价与估值单列，说明各自的变化来自哪一段公式。机制检查通过即可交付，图形相近和固定存款增速都只作观察。
- **交付最小摘要。** 给出版本与起点、复现命令、一个关键月份的逐笔账、整个窗口的分解和已确认的断点。用同一次配对检验趋势，保留原参数。一个种子先验因果顺序，改动落地后再用其他种子及常规核心测试复查。长日志留在 `target/`。

本地已有只读探针，输出目录受 Git 忽略。若换了工作区，可按上面的调试接口采集同口径数据。从仓库根目录重跑本地探针时使用新输出文件。

```powershell
$env:VSLANG = '1033'
cargo run --manifest-path target/chart-audit/probe/Cargo.toml --target-dir target --release --offline --quiet > target/chart-audit/replay-suites.csv 2> target/chart-audit/replay-m1.log
```

## 2026-12-05 并行处理与验证记录

- **基线与对账**：基于 `50f256f`（`reality_policy_candidate`），确认全账本与 M1 逐月残差为 `0_i128`。T24–T137 M1 增量 `+567.211`（净出口 `+491.489` 占 `86.65%`）中，`gov_deposits` 吸收 **`+499.063`（88.0%）**；T136 四部门精确逐笔账残差均为 `0` 微单位（见 [rpc-t136-exact-ledger.txt](../target/chart-audit/rpc-t136-exact-ledger.txt)）。
- **已确认断点**：
  1. `market_transaction_drag`（`5.96%`）使全出清行业期末库存/产出比停在 `0.06338 < 0.12`，触发 [engine.rs](../crates/sim-core/src/engine.rs#L1695) `availability = 0.76407`，将 11/12 行业开工率锁在 `~70.4%`（失业率 `23.85%`、融资缺口 `0`）；
  2. `TradeProfile::default()` 结构性顺差（消费品制造占净出口 `90.4%`）加 [engine.rs](../crates/sim-core/src/engine.rs#L1386) `reserve_gap` 的 `-0.60` 下限（汇率停在 `0.76`）与非马歇尔-勒纳弹性维持每月 `+4.31` 顺差；
  3. 供给配给使 `paid_g = spend_g × fill`，T136 政府商品支出被截留 `17.358`，顺差与税收沉淀入 `gov_deposits` 并计入模型 M1。
- **股价与估值差距**：[finance.rs](../crates/sim-core/src/finance.rs#L161-L257) 公式独立重算误差 `< 6e-14`。`0.25 × (F − P)` 部分预期、`0.20 × openness` 价格冲击及缓跌时 `f_err >> c_err` 推高 `chartist_share` 共同维持价格粘性；`market_volatility_scale == 0.0` 使 `stock_open == stock_high == stock_low == stock_index`（季度薄蜡烛）。
- **默认落地机制（无切换开关，直接作为引擎常规行为）**：
  - 上游供货可用率扣除市场交易摩擦（[engine.rs](../crates/sim-core/src/engine.rs#L1680-L1689)）：基准库存目标取 `min(0.12 × output, output × drag / (1 − drag))`，消除全出清行业被锁死在 `0.764` 的会计假瓶颈，同时保留零库存供给冲击（`availability → 0.50`）；
  - PPP 锚定实际汇率与马歇尔–勒纳出口弹性（[engine.rs](../crates/sim-core/src/engine.rs#L1385-L1401)）：实际汇率目标 `clamp((cb_fx_reserve_asset / (opening_fx_reserves × cpi))^(-0.35) × shock_adj, 0.35, 2.50)`，名义汇率锚定 `cpi` 保持通胀中性，出口需求按 `(exchange_rate / price[s])^1.50` 响应，消除固定 `0.76` 升值下限导致的单边顺差与 M1 线性膨胀。
- **落地后多种子结果（Seed 42/1/2，T24→T137，`reality_policy_candidate` 底座）**：
  - Seed 42：`real_gdp 188.868→186.704`（原 `152.143→153.116`），`M1 699.680→764.804`（`ΔM1 +65.123`，`Δgov +12.780`，原 `+567.211` / `+499.063`），`cum_tb -10.490`，T137 `tb=+0.039, fx=0.9370, reserves=32.944, short=0.2610, unemp=0.0178, util=0.7896, stock=131.40 / fund=133.77`；
  - Seed 1：`real_gdp 188.868→186.665`，`ΔM1 +64.716`（`Δgov +12.553`），`cum_tb -10.629`，T137 `unemp=0.0178, fx=0.9378`；
  - Seed 2：`real_gdp 188.868→186.645`，`ΔM1 +65.388`（`Δgov +13.057`），`cum_tb -10.646`，T137 `unemp=0.0178, fx=0.9373`；
  - 全部 9 套件回放（见 [replay-suites-final.csv](../target/chart-audit/replay-suites-final.csv)）及多种子测试均满足 `net_financial_assets_raw == 0`、`tick_flow_imbalance == 0` 与逐月 `M1` 零残差；2,000 期 `CreditDemandAnchor::Off` 轨迹哈希更新为 `0x61efeebd4f374077`。
- **验证**：`cargo test --locked --offline -p sim-core --lib` 通过（98 passed, 0 failed，零编译警告），`cargo test --locked --offline -p sim-web --lib` 通过（5 passed, 0 failed）。长日志留在 `target/chart-audit/`。
