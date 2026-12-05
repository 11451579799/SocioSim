# 经济模拟实现缺陷修复的跨会话交接

2026-12-05。基准提交 `5ba2027`，机制提交 `5a44a5e`。复现时显式使用 `reality_policy_candidate`（`KeynesianSfc`）。[套件定义](../crates/sim-core/src/preset_suite.rs#L172) · [冻结配置](../analysis/calibration/labor_cycle_v1/candidate_config.json)

## 新会话从这里开始

仓库为 `D:/DevEnvironment/project/socio-sim-native`。本文件提供从零接手所需的基准、状态、代码入口和验收条件。在已有工作上续做时，先对照下方记录和 Git 当前状态，读取相关补丁与测试结果，再从尚未验证的一步开始。

1. 按新会话指定的编号开始。若只收到本文件且没有指定编号，默认接下一项。先读该项及[共同验证规则](#共同验证规则)，只看链接附近的函数和相关测试，证据不足时再展开调用链。
2. 每项先做最小复现，再改正常步进入口。以中档思考为默认，遇到实物转移或跨期结算顺序卡住时再升高档。复用现有交易和账本路径，避免额外兜底逻辑和无关重构。
3. 结束前更新下面的续接记录。明确哪些断言已通过、哪些步骤仍待做。大日志和逐月表留文件，短摘要给出路径和失败位置。

### 当前状态与下一项

- 基准为 `5ba2027`。会话 A 的 `7743403` 与会话 B 的 `dd4cde3` 已合并到独立分支 `codex/wage-goods-integration@50f256f`，工作树为 `target/session-integration`。
- 集成验收完成。未付利息的合同和税基规则，以及资本补清算后余货能否在同月分配给原料、家庭或政府，均待确定。2008 与 2020 回放继续作为回归。

### 续接记录

每轮替换这一段的最新记录。多会话并行时，各自交付一条，由合并者写入当前状态。未结束的补丁要标明工作树或补丁路径，已提交的改动记提交号。换工作树时，同样带上交接文件与需要复用的未跟踪证据。

```text
任务与状态＝编号 / 待做、进行中、已验收或待规则确认
代码位置＝工作树或分支 / 提交号或未提交补丁路径
已验证＝命令或测试名 / 结果 / 日志路径（如有）
下一步＝具体动作 / 尚未验证的点或待定规则
```

- 第 1 项已验收。`codex/wage-and-policy@7743403`，工作树 `target/session-a`。次月反馈使用上月实付企业工资与行政工资之和，并除以上月名义 GDP。旧存档首次步进沿用就业人数乘名义工资，月末写入实付值。相同工资率、人数和 GDP 的两支按工时产生不同反馈，覆盖全工时及旧存档。A 分支核心测试 83 项全部通过。 [单项日志](../target/session-a/target/implementation-a/after/wage.log) · [核心日志](../target/session-a/target/implementation-a/after/core.log)
- 第 6 项诊断通过。2008 年中心格、种子 7001、前六个月每月请求降 100 基点，基准政策利率由 3.5% 降至 2.5%。原价格锚下贷款利率触零下限，重设价格锚后首月贷款利率由 3.517734% 降至 2.517734%。沿用冻结价格锚规则及自然利率。 [基准试点](../target/session-a/target/implementation-a/before/policy-pilot/runs.jsonl) · [修复后试点](../target/session-a/target/implementation-a/after/policy-pilot/runs.jsonl)
- 第 4 项已复现，待规则确认。零付、部分付及足额付三组的银行收入都等于实付，税基都扣全额应计。盈利行业三组首月期末本金和次月应计利息相同，未付差额未结转。候选开启周转信贷，受限本金预估分支未启用。采用应计结转、现金结清还是豁免，须先明确合同和税基。 [亏损行业](../target/session-a/target/implementation-a/after/unpaid-interest.log) · [盈利行业](../target/session-a/target/implementation-a/after/unpaid-interest-profitable.log)
- 第 2、3、5 项已合并。国内原料按实付结算交货、扣库存和确认中间耗用。未成交的资本预留在同月对仍付得起的订单补清算一次。策略评分与政治反馈使用按冻结基期价值加权的物理短缺率，报告另保留旧物量口径和资金缺口。 [B 配对摘要](../target/session-b/target/implementation-fixes/pairing.md)
- 集成分支通过 87 项核心测试，复跑资本压力、就业评估、需求恢复、2008 与 2020 历史回放、种子 7001 的政策试点及完整政策矩阵。旧轨迹测试仍投影出 131 列，按修复后的实际结算结果验证 2,000 月指纹 `2dde96796aaa44f8`。 [集成测试](../target/session-integration/target/implementation-integration/after/core.log) · [集成配对](../target/session-integration/target/implementation-integration/luna-integration.md)
- 对共同基准新跑的政策矩阵配对后，事件级策略排序和守门结果一致。648 项格内方向分类中有一项变化：2008 年重设价格锚的第 5 参数格，单独降息相对单独转移的评分差由方向混合转为无实质差异。 [基准矩阵汇总](../target/session-integration/target/implementation-integration/before/policy-summary/results.md) · [集成矩阵汇总](../target/session-integration/target/implementation-integration/after/policy-summary/results.md)

## 单项的停止条件

- 第 3、4、6 项先做诊断。若行为符合现有规则，交付复现和依据即可。若现有资料无法确定规则，保留复现并写清待定的规则和影响，继续做其它已明确的项。
- 能在正常步进中证明缺陷，且补丁通过本项验收后，记录原因、改动位置和关键断言。长日志写入 `target/`，只在失败时读相关片段。

## 共同验证规则

1. **单项验收。** 修复前后固定套件、参数、种子、初始状态、政策和冲击；复用能覆盖缺口的测试。正常步进中逐笔核对涉及的钱、货、债和原始账本残差。只跑本项相关测试，同一版复跑应可复现。
2. **合并回归。** 统一跑核心测试，按改动影响选择下方例程。已有基准若能确认提交、配置、种子、输入和指标口径一致，直接复用。涉及历史传导或政策比较时，先跑一组受影响的配对查清输出来路，再由合并者集中跑对应的完整事件或多种子矩阵。保存提交、实际配置、冲击、指标单位和原始残差。口径改变时保留新旧结果，排序变化保留分歧和机制证据。
3. **防过拟合。** 冻结参数、政策剂量、冲击和判定门槛。1990–2009 年是拟合期，2010–2019 年和 2008 年已用于开发，旧版独立检验的 2020–2022 年结果也已看过。以上窗口用于复查。新版的样本外检验提前登记未使用过的事件或时期、指标、种子和参数范围，冻结后再跑。历史矩保留在现有档案，需要比对时查对应结果。[就业矩](../analysis/calibration/labor_cycle_v1/moments.csv) · [资本口径](../analysis/calibration/capital_cycle_v1/README.md) · [长跑](../analysis/calibration/labor_cycle_v1/longrun.csv) · [事件协议](../analysis/calibration/historical_transmission/README.md) · [政策协议](../analysis/calibration/policy_robustness/README.md)

## 实现任务与验收

### 1. 工资份额使用同月实付工资

当前按就业人数乘名义工资估算，缩班时会偏离实付。复用上月实付工资和同期 GDP，核对份额目标是否含行政工资。需要跨月保存时兼容旧存档首月。[份额反馈](../crates/sim-core/src/engine.rs#L1493) · [工资结算](../crates/sim-core/src/engine.rs#L2235) · [劳动报酬](../crates/sim-core/src/engine.rs#L3321)

**验收**。就业人数、工资率和 GDP 相同，只有工时不同，次月反馈应按实际工资变化。覆盖未缩班和旧状态首月。

### 2. 国内原料交货和买方付款对齐

现金不足会截断转账，扣库存和投入统计仍用分配量，账上没有对应欠款。现金交易按可结算数量更新交货、库存和耗用；既有赊销按合同核对等额应收应付。检查投产月份、同部门自用和旧路径的原料／替换投入混合账单。[分配和扣库存](../crates/sim-core/src/engine.rs#L2491) · [国内投入结算](../crates/sim-core/src/engine.rs#L2564)

**验收**。一个供应商、两个买方，覆盖零、部分和足额付款。逐笔核对库存、双方余额、名义投入费用和基价中间消耗。用两个月检查生产只消耗已交原料，每批最多使用一次，账本原始残差为零。

### 3. 验证拒贷后的资本订单是否占用库存

资本先预分库存，融资和支付在后。缺货时，拒贷可能让其他有效订单落空、货留在库存。先复现并核对预留规则。若要求当月释放，按现有优先级用一次补清算处理仍能付款的订单。[预分](../crates/sim-core/src/engine.rs#L2499) · [资本结算](../crates/sim-core/src/capital.rs#L128)

**验收**。相同库存和其他订单下覆盖全批、部分和拒贷。核对释放或保留量、成交、期末库存、资本入账、贷款和税，各笔只入账一次。

### 4. 现金不足时，明确未付利息的去向

按现金付息、按全额应计扣税，普通贷款的未付差额无后续记录。先核对合同与税基。若应计，记等额应收应付并核对后续清偿或核销；若现金结清或豁免，按规则处置差额和税基。还本预估与实际扣税用同一口径。[还本预估](../crates/sim-core/src/engine.rs#L2770) · [利息和税](../crates/sim-core/src/engine.rs#L2815)

**验收**。同笔贷款覆盖零、部分、足额付息，核对现金、银行收入、税基和次月债权余额。发生拖欠时检查随后清偿或核销，只入账一次。

### 5. 总短缺率需要统一计量口径

直接加总各行业物量会让指标随计量单位变化。保留分行业需求和缺口，按冻结基期价值加总，区分缺货和缺钱。`BASE_PRICES` 目前全为 `1.0`，换单位时价格必须相应换算。口径变化同步核对报告、政治反馈和策略评分。[短缺汇总](../crates/sim-core/src/engine.rs#L3314) · [政策评分](../crates/sim-core/examples/policy_robustness.rs#L261)

**验收**。同一行业物量乘十、单位价值除十，总短缺率应一致。覆盖无需求、全满足、全缺货，检查步进与评分各自读取的指标。

### 6. 核对降息有没有真正执行

基线 `native` 降息组贷款利率差为零，重设价格锚的 `rebased` 约为 −100 基点。优先用现有字段追踪降息请求、零下限约束和实际贷款定价。存在降息空间仍未传到定价时，再定位实现。[政策对照](../analysis/calibration/policy_robustness/results.md)

**验收**。零下限和有降息空间各跑一组配对，记录请求、实际执行、贷款利率和截断原因。更改价格锚或自然利率按模型假设另行评估。

## 复跑入口

从仓库根目录执行。单项先用 `cargo test --locked --offline -p sim-core --lib` 加相关测试名过滤，合并后去掉过滤。其余命令按影响选择。前后结果分别放 `before` 和 `after`，逐月明细留文件。

```powershell
New-Item -ItemType Directory -Force target/implementation-fixes/after | Out-Null
# 工资或原料修复影响就业时，核对岗位流量、缩班和恢复
cargo run --release --locked --offline -p sim-core --example labor_cycle_calibrate -- evaluate target/implementation-fixes/after/labor
cargo run --release --locked --offline -p sim-core --example labor_cycle_calibrate -- demand-recovery target/implementation-fixes/after/demand-recovery
# 资本或利息修复影响融资时，核对付款、贷款和存量
cargo run --release --locked --offline -p sim-core --example capital_calibrate -- stress reality_policy_candidate > target/implementation-fixes/after/capital-stress.csv
# 确认可能影响事件传导或政策排序后，合并回归使用
cargo run --release --locked --offline -p sim-core --example historical_transmission -- reality_policy_candidate target/implementation-fixes/after/events both
cargo run --release --locked --offline -p sim-core --example policy_robustness -- --out target/implementation-fixes/after/policies
```

## 思考等级与预计工时

| 工作 | 思考等级 | 估时 |
| --- | --- | --- |
| 工资份额和旧状态 | 中 | 30–60 分钟 |
| 国内原料实物与资金闭合 | 中，结算顺序卡住再升高 | 2–4 小时 |
| 资本预留的判定和修复 | 中，涉及补清算顺序再升高 | 1–2 小时 |
| 未付利息 | 中，涉及跨期记账再升高 | 45–90 分钟 |
| 短缺统计和降息执行诊断 | 中 | 45–90 分钟 |
| 配对回归和交付记录 | 低到中 | 45–90 分钟 |

熟悉引擎的一人约需 **6–12 小时，排 1–2 个工作日**，以现有规则和依赖齐备为前提。新增跨期应收应付及清偿规则再加半天到一天。新历史样本准备另计。
